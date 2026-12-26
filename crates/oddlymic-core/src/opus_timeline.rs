//! Order authenticated packets before stateful decoding. Never decode arrival order.
use crate::{
    codec::{self, OpusFrame, OpusPcm, OPUS_SAMPLES},
    timeline::{Playout, Reorder, TimelineStats},
    PcmFrame, FRAME_SAMPLES,
};
use anyhow::{ensure, Result};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default)]
pub struct OpusStats {
    pub reordered: u64,
    pub late: u64,
    pub lost: u64,
    pub resyncs: u64,
    pub fec: u64,
    pub plc: u64,
    pub decode_errors: u64,
}

pub struct OpusTimeline {
    decoder: opus::Decoder,
    queue: Reorder<OpusFrame, 5>,
    epoch: Option<u64>,
    muted: bool,
    // Neither played nor abandoned samples may return via a new epoch.
    committed_until: u64,
    pub stats: OpusStats,
}

impl OpusTimeline {
    pub fn new() -> Result<Self> {
        Ok(Self {
            decoder: codec::decoder()?,
            queue: Reorder::default(),
            epoch: None,
            muted: false,
            committed_until: 0,
            stats: OpusStats::default(),
        })
    }

    pub fn push(&mut self, frame: OpusFrame, now: Instant) -> Result<()> {
        frame.validate()?;
        if self.epoch != Some(frame.epoch) {
            // Ingress can run before the next drain. Commit expired positions
            // in the old epoch before deciding whether the new one overlaps.
            let change = self.queue.expire(now);
            self.account(change)?;
            if frame.epoch < self.committed_until || self.epoch.is_some_and(|e| frame.epoch < e) {
                self.stats.late += 1;
                return Ok(());
            }
            if self.epoch.is_some() {
                self.stats.resyncs += 1;
            }
            self.decoder.reset_state()?;
            self.queue = Reorder::default();
            self.epoch = Some(frame.epoch);
            self.muted = frame.muted;
        }
        ensure!(
            self.muted == frame.muted,
            "Mute changed without a new codec generation"
        );
        let index = (frame.capture_sample - frame.epoch) / OPUS_SAMPLES as u64;
        let change = self.queue.push(index, frame, now);
        self.account(change)
    }

    fn account(&mut self, change: TimelineStats) -> Result<()> {
        self.stats.late += change.late;
        self.stats.reordered += change.reordered;
        self.stats.lost = self.stats.lost.saturating_add(change.lost);
        self.stats.resyncs += change.resyncs;
        if change.resyncs != 0 {
            self.decoder.reset_state()?;
        }
        if change.lost != 0 {
            self.commit_position();
        }
        Ok(())
    }

    fn commit_position(&mut self) {
        self.committed_until =
            self.epoch.expect("active generation") + self.queue.next * OPUS_SAMPLES as u64;
    }

    fn decode(&mut self, data: &[u8], fec: bool) -> Result<OpusPcm> {
        let mut pcm = [0; OPUS_SAMPLES];
        match self.decoder.decode(data, &mut pcm, fec) {
            Ok(OPUS_SAMPLES) => {}
            // A malformed authenticated codec packet must not poison later decode state.
            _ => {
                self.stats.decode_errors += 1;
                self.decoder.reset_state()?;
                pcm.fill(0);
            }
        }
        if self.muted {
            pcm.fill(0);
        }
        Ok(pcm)
    }

    pub fn drain(&mut self, now: Instant, mut output: impl FnMut(PcmFrame)) -> Result<()> {
        let change = self.queue.expire(now);
        self.account(change)?;
        while let Some(item) = self.queue.pop(now) {
            let pcm = match item {
                Playout::Packet(frame) => self.decode(&frame.data, false)?,
                Playout::Missing => {
                    self.stats.lost += 1;
                    // Only the immediate successor can carry the missing packet's audio.
                    let fec = self
                        .queue
                        .peek()
                        .filter(|frame| codec::has_fec(&frame.data).unwrap_or(false))
                        .map(|frame| frame.data.clone());
                    let errors = self.stats.decode_errors;
                    let pcm = self.decode(fec.as_deref().unwrap_or_default(), fec.is_some())?;
                    if self.stats.decode_errors == errors {
                        if fec.is_some() {
                            self.stats.fec += 1;
                        } else {
                            self.stats.plc += 1;
                        }
                    }
                    pcm
                }
            };
            output(pcm[..FRAME_SAMPLES].try_into().expect("first 10 ms"));
            output(pcm[FRAME_SAMPLES..].try_into().expect("second 10 ms"));
            self.commit_position();
        }
        Ok(())
    }
}
