//! Bounded reordering shared by PCM and compressed packets, before playback or decoding.
use crate::{datagram::MediaFrame, PcmFrame, FRAME_SAMPLES};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

const REORDER_WAIT: Duration = Duration::from_millis(20);
// Time since local admission, independent of the sender's capture counter.
const MAX_PENDING_AGE: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Default)]
pub struct TimelineStats {
    pub reordered: u64,
    pub late: u64,
    pub lost: u64,
    pub resyncs: u64,
}

enum Phase {
    Empty,
    Prefill(Instant),
    Playing { gap_since: Option<Instant> },
}

pub(crate) enum Playout<T> {
    Packet(T),
    Missing,
}

pub(crate) struct Reorder<T, const LIMIT: u64> {
    pending: BTreeMap<u64, (Instant, T)>,
    pub(crate) next: u64,
    // Once positions have been abandoned, prefill must never reopen them.
    floor: u64,
    phase: Phase,
}

impl<T, const LIMIT: u64> Default for Reorder<T, LIMIT> {
    fn default() -> Self {
        Self {
            pending: BTreeMap::new(),
            next: 0,
            floor: 0,
            phase: Phase::Empty,
        }
    }
}

impl<T, const LIMIT: u64> Reorder<T, LIMIT> {
    // Arrival order can differ from capture order. Commit through the highest
    // expired position so neither silence nor codec recovery can recreate it.
    pub(crate) fn expire(&mut self, now: Instant) -> TimelineStats {
        let stale = |received| now.saturating_duration_since(received) >= MAX_PENDING_AGE;
        let Some((&last, _)) = self.pending.iter().rev().find(|(_, (at, _))| stale(*at)) else {
            return TimelineStats::default();
        };
        let mut late = 0;
        self.pending.retain(|&index, (at, _)| {
            if index <= last && !stale(*at) {
                late += 1;
            }
            index > last
        });
        let before = self.next;
        if let Some((&first, _)) = self.pending.first_key_value() {
            self.next = first;
            self.phase = Phase::Prefill(now);
        } else {
            self.next = last + 1;
            self.phase = Phase::Empty;
        }
        self.floor = self.next;
        TimelineStats {
            lost: self.next - before,
            late,
            resyncs: 1,
            reordered: 0,
        }
    }

    pub(crate) fn push(&mut self, index: u64, packet: T, now: Instant) -> TimelineStats {
        let mut change = self.expire(now);
        let highest = self.pending.last_key_value().map(|(&last, _)| last);
        if index < self.floor
            || (matches!(self.phase, Phase::Playing { .. }) && index < self.next)
            || highest.is_some_and(|last| last.saturating_sub(index) >= LIMIT)
            || self.pending.contains_key(&index)
        {
            change.late += 1;
            return change;
        }
        change.reordered = u64::from(highest.is_some_and(|last| index < last));
        match self.phase {
            Phase::Empty => {
                // After expiry, account for the rest of the gap only once a
                // new capture timestamp proves it. Initial startup can reorder.
                if self.floor != 0 {
                    change.lost += index - self.floor;
                    self.floor = index;
                }
                self.next = index;
                self.phase = Phase::Prefill(now);
            }
            Phase::Prefill(_) => self.next = self.next.min(index),
            Phase::Playing { .. } => {}
        }
        if index - self.next >= LIMIT {
            change.lost += index - self.next;
            change.resyncs = 1;
            self.pending.clear();
            self.next = index;
            self.floor = index;
            self.phase = Phase::Prefill(now);
        }
        self.pending.insert(index, (now, packet));
        change
    }

    pub(crate) fn pop(&mut self, now: Instant) -> Option<Playout<T>> {
        if let Phase::Prefill(start) = self.phase {
            if now.saturating_duration_since(start) < REORDER_WAIT {
                return None;
            }
            self.phase = Phase::Playing { gap_since: None };
        }
        let Phase::Playing { gap_since } = &mut self.phase else {
            return None;
        };
        let item = if let Some((_, packet)) = self.pending.remove(&self.next) {
            *gap_since = None;
            Playout::Packet(packet)
        } else if self.pending.is_empty() {
            *gap_since = None;
            return None;
        } else {
            if now.saturating_duration_since(*gap_since.get_or_insert(now)) < REORDER_WAIT {
                return None;
            }
            Playout::Missing
        };
        self.next += 1;
        Some(item)
    }

    pub(crate) fn peek(&self) -> Option<&T> {
        self.pending.get(&self.next).map(|(_, packet)| packet)
    }
}

#[derive(Default)]
pub struct Timeline {
    queue: Reorder<PcmFrame, 10>,
    pub stats: TimelineStats,
}

impl Timeline {
    fn account(&mut self, change: TimelineStats) {
        self.stats.late += change.late;
        self.stats.reordered += change.reordered;
        self.stats.lost = self.stats.lost.saturating_add(change.lost);
        self.stats.resyncs += change.resyncs;
    }

    pub fn push(&mut self, frame: MediaFrame, now: Instant) {
        let index = frame.capture_sample / FRAME_SAMPLES as u64;
        let change = self.queue.push(index, frame.pcm, now);
        self.account(change);
    }

    pub fn drain(&mut self, now: Instant, mut output: impl FnMut(PcmFrame)) {
        let change = self.queue.expire(now);
        self.account(change);
        // At most ten positions, including holes, fit in the capture window.
        while let Some(item) = self.queue.pop(now) {
            match item {
                Playout::Packet(pcm) => output(pcm),
                Playout::Missing => {
                    self.stats.lost += 1;
                    output([0; FRAME_SAMPLES]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(index: u64) -> MediaFrame {
        MediaFrame {
            capture_sample: index * 480,
            pcm: [index as i16 + 1; FRAME_SAMPLES],
        }
    }

    #[test]
    fn startup_and_midstream_reordering_preserve_capture_order() {
        let now = Instant::now();
        let mut timeline = Timeline::default();
        let mut audio = Vec::new();
        timeline.push(frame(1), now);
        timeline.push(frame(0), now + Duration::from_millis(5));
        timeline.drain(now + REORDER_WAIT, |pcm| audio.push(pcm[0]));
        timeline.push(frame(3), now + REORDER_WAIT);
        timeline.drain(now + REORDER_WAIT, |pcm| audio.push(pcm[0]));
        timeline.push(frame(2), now + Duration::from_millis(25));
        timeline.drain(now + Duration::from_millis(25), |pcm| audio.push(pcm[0]));
        assert_eq!(audio, [1, 2, 3, 4]);
        assert_eq!(timeline.stats.lost, 0);
        assert_eq!(timeline.stats.reordered, 2);
    }

    #[test]
    fn loss_has_bounded_wait_and_large_outage_never_replays_a_backlog() {
        let now = Instant::now();
        let mut timeline = Timeline::default();
        let mut audio = Vec::new();
        timeline.push(frame(0), now);
        timeline.drain(now + REORDER_WAIT, |pcm| audio.push(pcm[0]));
        timeline.push(frame(2), now + REORDER_WAIT);
        timeline.drain(now + REORDER_WAIT, |pcm| audio.push(pcm[0]));
        timeline.drain(now + REORDER_WAIT * 2, |pcm| audio.push(pcm[0]));
        assert_eq!(audio, [1, 0, 3]);
        timeline.push(frame(1), now + REORDER_WAIT * 2);
        assert_eq!(timeline.stats.late, 1);
        timeline.push(frame(100_000), now + REORDER_WAIT * 2);
        // A delayed packet from before resync must not move the starting point backwards.
        timeline.push(frame(4), now + REORDER_WAIT * 2);
        timeline.drain(now + REORDER_WAIT * 3, |pcm| audio.push(pcm[0]));
        assert_eq!(audio.len(), 4);
        assert_eq!(timeline.stats.resyncs, 1);
        assert_eq!(timeline.stats.late, 2);
        assert!(timeline.queue.pending.is_empty());
    }
}
