use crate::{PcmFrame, FRAME_SAMPLES};
use std::collections::VecDeque;

/// Bounded latency queue. Overrun discards old samples; underrun re-primes.
pub struct PlaybackBuffer {
    samples: VecDeque<i16>,
    capacity: usize,
    prefill: usize,
    playing: bool,
    generation: u64,
    phase: f64,
    rate_ppm: f64,
    integral_ppm: f64,
    window_sum: u64,
    window_count: u32,
    pub dropped: u64,
    pub underruns: u64,
    pub silence_samples: u64,
}

impl Default for PlaybackBuffer {
    fn default() -> Self {
        Self::new(3, 10)
    }
}

impl PlaybackBuffer {
    pub fn new(prefill_frames: usize, capacity_frames: usize) -> Self {
        assert!(prefill_frames > 0 && capacity_frames >= prefill_frames);
        let capacity = capacity_frames * FRAME_SAMPLES;
        Self {
            samples: VecDeque::with_capacity(capacity),
            capacity,
            prefill: prefill_frames * FRAME_SAMPLES,
            playing: false,
            generation: 0,
            phase: 0.0,
            rate_ppm: 0.0,
            integral_ppm: 0.0,
            window_sum: 0,
            window_count: 0,
            dropped: 0,
            underruns: 0,
            silence_samples: 0,
        }
    }

    pub fn push(&mut self, frame: &PcmFrame) {
        if self.samples.len() + frame.len() > self.capacity {
            let discard = self
                .samples
                .len()
                .saturating_sub(self.prefill - FRAME_SAMPLES);
            self.samples.drain(..discard);
            self.dropped += discard as u64;
            self.phase = 0.0;
            self.window_sum = 0;
            self.window_count = 0;
        }
        self.samples.extend(frame);
    }

    pub fn next_sample(&mut self) -> i16 {
        if !self.playing {
            if self.samples.len() < self.prefill {
                self.silence_samples += 1;
                return 0;
            }
            self.playing = true;
        }
        let Some(&first) = self.samples.front() else {
            self.playing = false;
            self.underruns += 1;
            self.silence_samples += 1;
            self.reset_clock();
            return 0;
        };
        // Slowly track the *mean* queue level, not individual packet arrivals.
        // Linear interpolation is a small clock correction, not general-rate SRC.
        self.window_sum += self.samples.len() as u64;
        self.window_count += 1;
        if self.window_count == 4800 {
            let mean = self.window_sum as f64 / self.window_count as f64;
            let target = (self.prefill - FRAME_SAMPLES / 2) as f64;
            let error = mean - target;
            self.integral_ppm = (self.integral_ppm + error * 0.02).clamp(-1500.0, 1500.0);
            let desired = (error * 2.0 + self.integral_ppm).clamp(-2000.0, 2000.0);
            self.rate_ppm += (desired - self.rate_ppm).clamp(-25.0, 25.0);
            self.window_sum = 0;
            self.window_count = 0;
        }
        let second = self.samples.get(1).copied().unwrap_or(first);
        let sample = (first as f64 + (second as f64 - first as f64) * self.phase).round() as i16;
        self.phase += 1.0 + self.rate_ppm / 1_000_000.0;
        let advance = self.phase.floor() as usize;
        self.phase -= advance as f64;
        for _ in 0..advance {
            self.samples.pop_front();
        }
        sample
    }

    pub fn queued_samples(&self) -> usize {
        self.samples.len()
    }
    pub fn clear(&mut self) {
        self.samples.clear();
        self.playing = false;
        self.generation = self.generation.wrapping_add(1);
        self.reset_clock();
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn drift_ppm(&self) -> f64 {
        self.rate_ppm
    }
    fn reset_clock(&mut self) {
        self.phase = 0.0;
        self.rate_ppm = 0.0;
        self.integral_ppm = 0.0;
        self.window_sum = 0;
        self.window_count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primes_and_recovers_after_underrun() {
        let mut b = PlaybackBuffer::new(2, 4);
        b.push(&[10; FRAME_SAMPLES]);
        assert_eq!(b.next_sample(), 0);
        b.push(&[20; FRAME_SAMPLES]);
        for _ in 0..FRAME_SAMPLES {
            assert_eq!(b.next_sample(), 10);
        }
        for _ in 0..FRAME_SAMPLES {
            assert_eq!(b.next_sample(), 20);
        }
        assert_eq!(b.next_sample(), 0);
        assert_eq!(b.underruns, 1);
        b.push(&[30; FRAME_SAMPLES]);
        assert_eq!(b.next_sample(), 0);
    }
    #[test]
    fn backlog_is_bounded_and_old_audio_is_discarded() {
        let mut b = PlaybackBuffer::new(2, 4);
        for i in 0..100 {
            b.push(&[i; FRAME_SAMPLES]);
        }
        assert!(b.queued_samples() <= 4 * FRAME_SAMPLES);
        assert!(b.next_sample() >= 96);
        assert!(b.dropped > 0);
        b.clear();
        assert_eq!(b.queued_samples(), 0);
        assert_eq!(b.next_sample(), 0);
    }

    #[test]
    fn follows_independent_clocks_with_packet_jitter_without_discontinuities() {
        // Three virtual minutes per clock: no sleeping and no audio hardware.
        for ppm in [-1000.0, 1000.0] {
            let mut queue = PlaybackBuffer::default();
            let interval = FRAME_SAMPLES as f64 / (1.0 + ppm / 1_000_000.0);
            let mut packet = 0u64;
            let mut next_arrival = 0.0;
            for tick in 0..(48_000 * 180) {
                if tick as f64 >= next_arrival {
                    queue.push(&[1234; FRAME_SAMPLES]);
                    packet += 1;
                    // A deterministic 0..3 ms jitter pattern, without reordering.
                    let jitter = ((packet * 73) % 145) as f64;
                    next_arrival = packet as f64 * interval + jitter;
                }
                let sample = queue.next_sample();
                if tick > 4800 {
                    assert_eq!(sample, 1234, "gap at ppm={ppm}, tick={tick}");
                }
            }
            assert_eq!(queue.dropped, 0, "clock drift caused a hard discard");
            assert_eq!(queue.underruns, 0, "clock drift caused re-priming");
            assert!(
                (queue.drift_ppm() - ppm).abs() < 120.0,
                "ppm={ppm}, estimated={}",
                queue.drift_ppm()
            );
        }
    }

    #[test]
    fn disconnect_discards_history_and_changes_backend_epoch() {
        let mut queue = PlaybackBuffer::default();
        for _ in 0..4 {
            queue.push(&[1234; FRAME_SAMPLES]);
        }
        let old = queue.generation();
        queue.clear();
        assert_ne!(old, queue.generation());
        assert_eq!(queue.drift_ppm(), 0.0);
        for _ in 0..FRAME_SAMPLES {
            assert_eq!(queue.next_sample(), 0);
        }
    }
}
