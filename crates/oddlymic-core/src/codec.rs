//! Fixed 20 ms mono Opus profile. Platform capture still submits 10 ms PCM blocks.
use crate::{datagram::MediaFrame, send_expired, PcmFrame, FRAME_SAMPLES, SAMPLE_RATE};
use anyhow::{ensure, Result};
use opus::{Application, Bitrate, Channels, Decoder, Encoder, Signal};
use std::time::{Duration, Instant};

pub const OPUS_SAMPLES: usize = FRAME_SAMPLES * 2;
pub const MAX_OPUS_BYTES: usize = 400;
pub type OpusPcm = [i16; OPUS_SAMPLES];
// Local encoder input continuity only; not an end-to-end latency bound.
const INPUT_GAP_TIMEOUT: Duration = Duration::from_millis(100);

#[derive(Clone, Debug)]
pub struct OpusFrame {
    /// Capture timestamp of the first block in this encoder generation.
    pub epoch: u64,
    pub capture_sample: u64,
    pub muted: bool,
    pub data: Vec<u8>,
}

impl OpusFrame {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.epoch.is_multiple_of(FRAME_SAMPLES as u64)
                && self.capture_sample >= self.epoch
                && (self.capture_sample - self.epoch).is_multiple_of(OPUS_SAMPLES as u64)
                && self.capture_sample <= u64::MAX - OPUS_SAMPLES as u64,
            "Invalid Opus capture timestamp or generation"
        );
        validate_packet(&self.data)
    }
}

pub fn validate_packet(data: &[u8]) -> Result<()> {
    ensure!(
        (1..=MAX_OPUS_BYTES).contains(&data.len()),
        "Invalid Opus length"
    );
    ensure!(
        opus::packet::get_nb_channels(data)? == Channels::Mono
            && opus::packet::get_nb_samples(data, SAMPLE_RATE)? == OPUS_SAMPLES
            && opus::packet::parse(data)?.frames.len() == 1,
        "Expected one 20 ms mono Opus frame"
    );
    Ok(())
}

pub fn has_fec(data: &[u8]) -> Result<bool> {
    validate_packet(data)?;
    // SAFETY: the live slice is bounded to 400 bytes, so its length fits opus_int32.
    // This read-only libopus API inspects the packet without modifying decoder state.
    let present = unsafe { opusic_sys::opus_packet_has_lbrr(data.as_ptr(), data.len() as i32) };
    ensure!(present >= 0, "Invalid Opus redundancy payload");
    Ok(present == 1)
}

pub fn encoder() -> Result<Encoder> {
    let mut encoder = Encoder::new(SAMPLE_RATE, Channels::Mono, Application::Voip)?;
    encoder.set_bitrate(Bitrate::Bits(32_000))?;
    encoder.set_vbr(true)?;
    encoder.set_vbr_constraint(true)?;
    encoder.set_complexity(5)?;
    encoder.set_signal(Signal::Voice)?;
    encoder.set_inband_fec(true)?;
    encoder.set_packet_loss_perc(10)?;
    encoder.set_dtx(false)?;
    Ok(encoder)
}

pub fn decoder() -> Result<Decoder> {
    Ok(Decoder::new(SAMPLE_RATE, Channels::Mono)?)
}

/// A queue gap, local input pause or mute revision starts fresh codec history.
/// Never join noncontiguous capture blocks or retain an expired half-packet.
pub struct PacketEncoder {
    encoder: Encoder,
    pending: Option<(u64, PcmFrame, Instant)>,
    expected: Option<u64>,
    revision: Option<u64>,
    muted: Option<bool>,
    last_input: Option<Instant>,
    epoch: u64,
    pub discarded: u64,
}

impl PacketEncoder {
    pub fn new() -> Result<Self> {
        Ok(Self {
            encoder: encoder()?,
            pending: None,
            expected: None,
            revision: None,
            muted: None,
            last_input: None,
            epoch: 0,
            discarded: 0,
        })
    }

    pub fn push(
        &mut self,
        frame: MediaFrame,
        revision: u64,
        muted: bool,
    ) -> Result<Option<OpusFrame>> {
        self.push_at(frame, revision, muted, Instant::now())
    }

    /// Like push, with a caller-provided monotonic clock for synthetic streams.
    pub fn push_at(
        &mut self,
        frame: MediaFrame,
        revision: u64,
        muted: bool,
        now: Instant,
    ) -> Result<Option<OpusFrame>> {
        Ok(self
            .push_submitted(frame, revision, muted, now, now)?
            .map(|(packet, _)| packet))
    }

    // After dropping an encoded packet, don't carry its audio into the next
    // packet's prediction/FEC. Preserve the capture clock's lower bound.
    pub(crate) fn invalidate_history(&mut self) {
        self.revision = None;
    }

    pub(crate) fn push_submitted(
        &mut self,
        mut frame: MediaFrame,
        revision: u64,
        muted: bool,
        submitted: Instant,
        now: Instant,
    ) -> Result<Option<(OpusFrame, Instant)>> {
        ensure!(
            frame.capture_sample.is_multiple_of(FRAME_SAMPLES as u64),
            "Unaligned input"
        );
        ensure!(
            self.expected
                .is_none_or(|next| frame.capture_sample >= next),
            "Capture clock moved backwards"
        );
        let next = frame
            .capture_sample
            .checked_add(FRAME_SAMPLES as u64)
            .ok_or_else(|| anyhow::anyhow!("Capture clock exhausted"))?;
        if self.expected != Some(frame.capture_sample)
            || self.revision != Some(revision)
            || self.muted != Some(muted)
            || self
                .pending
                .as_ref()
                .is_some_and(|(_, _, first)| send_expired(*first, now))
            || self
                .last_input
                .is_some_and(|last| now.saturating_duration_since(last) >= INPUT_GAP_TIMEOUT)
        {
            if self.pending.take().is_some() {
                self.discarded += 1;
            }
            self.encoder.reset_state()?;
            self.epoch = frame.capture_sample;
            self.revision = Some(revision);
            self.muted = Some(muted);
        }
        self.expected = Some(next);
        self.last_input = Some(now);
        if muted {
            frame.pcm.fill(0);
        }
        let Some((capture_sample, first, first_submitted)) = self.pending.take() else {
            self.pending = Some((frame.capture_sample, frame.pcm, submitted));
            return Ok(None);
        };
        let mut pcm = [0; OPUS_SAMPLES];
        pcm[..FRAME_SAMPLES].copy_from_slice(&first);
        pcm[FRAME_SAMPLES..].copy_from_slice(&frame.pcm);
        let mut data = vec![0; MAX_OPUS_BYTES];
        let size = self.encoder.encode(&pcm, &mut data)?;
        data.truncate(size);
        let packet = OpusFrame {
            epoch: self.epoch,
            capture_sample,
            muted,
            data,
        };
        packet.validate()?;
        Ok(Some((packet, first_submitted.min(submitted))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(index: u64) -> MediaFrame {
        MediaFrame {
            capture_sample: index * FRAME_SAMPLES as u64,
            pcm: std::array::from_fn(|i| ((i * 37 + index as usize * 53) % 18000) as i16),
        }
    }

    #[test]
    fn queue_time_and_pending_half_share_one_deadline() {
        for millis in [99, 100, 160] {
            let mut encoder = PacketEncoder::new().unwrap();
            let start = Instant::now();
            let first = start + Duration::from_millis(80);
            let next = start + Duration::from_millis(millis);
            assert!(encoder
                .push_submitted(input(0), 0, false, start, first)
                .unwrap()
                .is_none());
            // The encoder has only waited 19..80 ms since its last input.
            let packet = encoder
                .push_submitted(input(1), 0, false, next, next)
                .unwrap();
            if millis == 99 {
                let (packet, oldest) = packet.unwrap();
                assert_eq!(oldest, start);
                assert_eq!(packet.capture_sample, 0);
                assert_eq!(encoder.discarded, 0);
            } else {
                assert!(packet.is_none());
                let (fresh, oldest) = encoder
                    .push_submitted(input(2), 0, false, next, next)
                    .unwrap()
                    .unwrap();
                assert_eq!(oldest, next);
                assert_eq!(fresh.capture_sample, FRAME_SAMPLES as u64);
                assert_eq!(fresh.epoch, fresh.capture_sample);
                assert_eq!(encoder.discarded, 1);
            }
        }
    }

    #[test]
    fn input_pause_expires_at_100ms_but_not_99ms() {
        for millis in [0, 10, 99, 100, 160, 2000] {
            let mut encoder = PacketEncoder::new().unwrap();
            let now = Instant::now();
            assert!(encoder.push_at(input(0), 0, false, now).unwrap().is_none());
            let packet = encoder
                .push_at(input(1), 0, false, now + Duration::from_millis(millis))
                .unwrap();
            assert_eq!(packet.is_none(), millis >= 100, "gap={millis}");
            assert_eq!(encoder.discarded, u64::from(millis >= 100));
        }
    }

    #[test]
    fn pause_after_a_complete_packet_resets_history_without_counting_it_as_discarded() {
        let now = Instant::now();
        let mut encoder = PacketEncoder::new().unwrap();
        encoder.push_at(input(0), 0, false, now).unwrap();
        encoder.push_at(input(1), 0, false, now).unwrap().unwrap();
        let resume = now + INPUT_GAP_TIMEOUT;
        assert!(encoder
            .push_at(input(2), 0, false, resume)
            .unwrap()
            .is_none());
        let after = encoder
            .push_at(input(3), 0, false, resume)
            .unwrap()
            .unwrap();
        let pcm = |index| {
            let mut pcm = [0; OPUS_SAMPLES];
            pcm[..FRAME_SAMPLES].copy_from_slice(&input(index).pcm);
            pcm[FRAME_SAMPLES..].copy_from_slice(&input(index + 1).pcm);
            pcm
        };
        let mut reference = super::encoder().unwrap();
        reference.reset_state().unwrap();
        reference.encode_vec(&pcm(0), MAX_OPUS_BYTES).unwrap();
        reference.reset_state().unwrap();
        let expected = reference.encode_vec(&pcm(2), MAX_OPUS_BYTES).unwrap();
        assert_eq!(after.epoch, 2 * FRAME_SAMPLES as u64);
        assert_eq!(after.capture_sample, after.epoch);
        assert_eq!(after.data, expected);
        assert_eq!(encoder.discarded, 0);
    }

    #[test]
    fn invalid_input_cannot_extend_the_pending_half_packet_deadline() {
        let now = Instant::now();
        let mut encoder = PacketEncoder::new().unwrap();
        encoder.push_at(input(0), 0, false, now).unwrap();
        assert!(encoder
            .push_at(input(0), 0, false, now + Duration::from_millis(99))
            .is_err());
        assert!(encoder
            .push_at(input(1), 0, false, now + INPUT_GAP_TIMEOUT)
            .unwrap()
            .is_none());
        assert_eq!(encoder.discarded, 1);
    }

    #[test]
    fn repeated_pauses_and_mute_changes_discard_each_half_only_once() {
        let now = Instant::now();
        let mut encoder = PacketEncoder::new().unwrap();
        for index in 0..3 {
            assert!(encoder
                .push_at(
                    input(index),
                    index,
                    index == 1,
                    now + INPUT_GAP_TIMEOUT * index as u32
                )
                .unwrap()
                .is_none());
        }
        let after = encoder
            .push_at(input(3), 2, false, now + Duration::from_millis(210))
            .unwrap()
            .unwrap();
        assert_eq!(after.epoch, 2 * FRAME_SAMPLES as u64);
        assert!(!after.muted);
        assert_eq!(encoder.discarded, 2);
    }
}
