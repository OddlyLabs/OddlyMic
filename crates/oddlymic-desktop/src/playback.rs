//! Bounded, allocation-free handoff to a single audio consumer.
//! Only that consumer owns the jitter buffer and its resampling state.
use anyhow::{ensure, Result};
use crossbeam_queue::ArrayQueue;
use oddlymic_core::{buffer::PlaybackBuffer, PcmFrame, FRAME_SAMPLES};
use std::collections::VecDeque;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

const PENDING_FRAMES: usize = 10;
const MAX_LOCAL_AGE: Duration = Duration::from_millis(100);

struct Packet {
    generation: u64,
    received: Instant,
    pcm: PcmFrame,
}

struct AgeSpan {
    received: Instant,
    samples: usize,
}

#[derive(Default)]
pub struct Snapshot {
    pub queued_samples: usize,
    pub drift_ppm: f64,
    pub underruns: u64,
    pub dropped: u64,
    pub silence_samples: u64,
}

pub struct AudioPipe {
    pending: ArrayQueue<Packet>,
    generation: AtomicU64,
    consumer_active: AtomicBool,
    ingress_dropped: AtomicU64,
    queued_samples: AtomicUsize,
    drift_ppm: AtomicU64,
    underruns: AtomicU64,
    playback_dropped: AtomicU64,
    silence_samples: AtomicU64,
}

impl Default for AudioPipe {
    fn default() -> Self {
        Self {
            pending: ArrayQueue::new(PENDING_FRAMES),
            generation: AtomicU64::new(0),
            consumer_active: AtomicBool::new(false),
            ingress_dropped: AtomicU64::new(0),
            queued_samples: AtomicUsize::new(0),
            drift_ppm: AtomicU64::new(0),
            underruns: AtomicU64::new(0),
            playback_dropped: AtomicU64::new(0),
            silence_samples: AtomicU64::new(0),
        }
    }
}

impl AudioPipe {
    pub fn push(&self, frame: &PcmFrame) {
        self.push_at(frame, Instant::now());
    }

    fn push_at(&self, frame: &PcmFrame, received: Instant) {
        let packet = Packet {
            generation: self.generation.load(Ordering::Acquire),
            received,
            pcm: *frame,
        };
        if self.pending.force_push(packet).is_some() {
            self.ingress_dropped
                .fetch_add(FRAME_SAMPLES as u64, Ordering::Relaxed);
        }
    }

    /// Invalidates both pending packets and the consumer's private buffer.
    /// In-flight packets carry their old generation and cannot revive a session.
    pub fn clear(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    /// Approximate telemetry; readers never delay an audio callback.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            queued_samples: self.queued_samples.load(Ordering::Relaxed)
                + self.pending.len() * FRAME_SAMPLES,
            drift_ppm: f64::from_bits(self.drift_ppm.load(Ordering::Relaxed)),
            underruns: self.underruns.load(Ordering::Relaxed),
            dropped: self.playback_dropped.load(Ordering::Relaxed)
                + self.ingress_dropped.load(Ordering::Relaxed),
            silence_samples: self.silence_samples.load(Ordering::Relaxed),
        }
    }

    pub fn reader(self: &Arc<Self>) -> Result<PlaybackReader> {
        ensure!(
            self.consumer_active
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok(),
            "An audio output is already consuming this receiver"
        );
        // A replacement endpoint must start with fresh audio.
        self.clear();
        let mut buffer = PlaybackBuffer::default();
        buffer.dropped = self.playback_dropped.load(Ordering::Relaxed);
        buffer.underruns = self.underruns.load(Ordering::Relaxed);
        buffer.silence_samples = self.silence_samples.load(Ordering::Relaxed);
        Ok(PlaybackReader {
            pipe: self.clone(),
            buffer,
            session_generation: self.generation.load(Ordering::Acquire),
            ingress_dropped: self.ingress_dropped.load(Ordering::Relaxed),
            last_refresh: None,
            ages: VecDeque::with_capacity(PENDING_FRAMES + 1),
            output_epoch: 0,
        })
    }
}

pub struct PlaybackReader {
    pipe: Arc<AudioPipe>,
    buffer: PlaybackBuffer,
    session_generation: u64,
    ingress_dropped: u64,
    last_refresh: Option<Instant>,
    // At most ten full frames plus a partially consumed frame. Allocate once;
    // update by actual source samples removed, including clock correction.
    ages: VecDeque<AgeSpan>,
    output_epoch: u64,
}

impl PlaybackReader {
    pub fn generation(&self) -> u64 {
        // The native output also has to flush when this reader drops stale audio
        // or skips an ingress overflow, even if the network session is unchanged.
        self.output_epoch
    }

    pub fn clear(&mut self) {
        self.pipe.clear();
        self.refresh();
        self.publish();
    }

    pub fn refresh(&mut self) {
        self.refresh_at(Instant::now());
    }

    fn discard_buffer(&mut self) {
        self.buffer.dropped += self.buffer.queued_samples() as u64;
        self.reset_buffer();
    }

    fn reset_buffer(&mut self) {
        self.buffer.clear();
        self.ages.clear();
        self.output_epoch = self.output_epoch.wrapping_add(1);
    }

    fn remove_ages(&mut self, mut samples: usize) {
        while samples != 0 {
            let front = self.ages.front_mut().expect("PCM age accounting");
            let count = samples.min(front.samples);
            front.samples -= count;
            samples -= count;
            if front.samples == 0 {
                self.ages.pop_front();
            }
        }
    }

    fn refresh_at(&mut self, now: Instant) {
        self.check_generation();
        let stalled = self
            .last_refresh
            .is_some_and(|last| now.saturating_duration_since(last) >= MAX_LOCAL_AGE);
        self.last_refresh = Some(now);
        let dropped = self.pipe.ingress_dropped.load(Ordering::Relaxed);
        let expired = self
            .ages
            .front()
            .is_some_and(|span| now.saturating_duration_since(span.received) >= MAX_LOCAL_AGE);
        let mut discontinuity = stalled || expired || dropped != self.ingress_dropped;
        if discontinuity {
            // A long callback/pump pause invalidates the private buffer even
            // when too few packets arrived to overflow the ingress queue.
            self.discard_buffer();
            self.ingress_dropped = dropped;
        }
        // A continuously active producer cannot make a callback drain forever.
        for _ in 0..PENDING_FRAMES {
            let Some(packet) = self.pipe.pending.pop() else {
                break;
            };
            if packet.generation == self.session_generation {
                if now.saturating_duration_since(packet.received) >= MAX_LOCAL_AGE {
                    if !discontinuity {
                        self.discard_buffer();
                        discontinuity = true;
                    }
                    self.buffer.dropped += FRAME_SAMPLES as u64;
                } else {
                    let before = self.buffer.queued_samples();
                    self.buffer.push(&packet.pcm);
                    let removed = before + FRAME_SAMPLES - self.buffer.queued_samples();
                    if removed != 0 {
                        self.remove_ages(removed);
                        self.output_epoch = self.output_epoch.wrapping_add(1);
                    }
                    self.ages.push_back(AgeSpan {
                        received: packet.received,
                        samples: FRAME_SAMPLES,
                    });
                }
            }
        }
        self.check_generation();
    }

    pub fn fill<T: Copy>(&mut self, out: &mut [T], channels: usize, convert: impl Fn(i16) -> T) {
        self.fill_at(out, channels, convert, Instant::now());
    }

    fn fill_at<T: Copy>(
        &mut self,
        out: &mut [T],
        channels: usize,
        convert: impl Fn(i16) -> T,
        now: Instant,
    ) {
        self.refresh_at(now);
        let before = self.buffer.queued_samples();
        for frame in out.chunks_mut(channels) {
            frame.fill(convert(self.buffer.next_sample()));
        }
        self.remove_ages(before - self.buffer.queued_samples());
        // A disconnect during the callback invalidates the block we just made.
        if self.check_generation() {
            out.fill(convert(0));
        }
        self.publish();
    }

    fn check_generation(&mut self) -> bool {
        let generation = self.pipe.generation.load(Ordering::Acquire);
        if generation != self.session_generation {
            self.reset_buffer();
            self.session_generation = generation;
            true
        } else {
            false
        }
    }

    fn publish(&self) {
        self.pipe
            .queued_samples
            .store(self.buffer.queued_samples(), Ordering::Relaxed);
        self.pipe
            .drift_ppm
            .store(self.buffer.drift_ppm().to_bits(), Ordering::Relaxed);
        self.pipe
            .underruns
            .store(self.buffer.underruns, Ordering::Relaxed);
        self.pipe
            .playback_dropped
            .store(self.buffer.dropped, Ordering::Relaxed);
        self.pipe
            .silence_samples
            .store(self.buffer.silence_samples, Ordering::Relaxed);
    }
}

impl Drop for PlaybackReader {
    fn drop(&mut self) {
        self.buffer.clear();
        self.publish();
        self.pipe.consumer_active.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_flushes_pending_and_partly_played_audio() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut out = [0i16; FRAME_SAMPLES];
        for _ in 0..4 {
            pipe.push(&[1111; FRAME_SAMPLES]);
        }
        reader.fill(&mut out, 1, |s| s);
        assert!(out.iter().all(|&s| s == 1111));
        pipe.push(&[1111; FRAME_SAMPLES]);
        pipe.clear();
        reader.fill(&mut out, 1, |s| s);
        assert!(out.iter().all(|&s| s == 0));
        for _ in 0..3 {
            pipe.push(&[2222; FRAME_SAMPLES]);
        }
        reader.fill(&mut out, 1, |s| s);
        assert!(out.iter().all(|&s| s == 2222));
        assert_eq!(pipe.snapshot().dropped, 0);
    }

    #[test]
    fn disconnect_during_conversion_silences_the_entire_block() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        for _ in 0..3 {
            pipe.push(&[1234; FRAME_SAMPLES]);
        }
        let invalidated = AtomicBool::new(false);
        let mut out = [0i16; FRAME_SAMPLES];
        reader.fill(&mut out, 1, |s| {
            if !invalidated.swap(true, Ordering::Relaxed) {
                pipe.clear();
            }
            s
        });
        assert!(out.iter().all(|&s| s == 0));
        assert_eq!(pipe.snapshot().queued_samples, 0);
    }

    #[test]
    fn stalled_consumer_recovers_with_recent_audio_and_exclusive_ownership() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        assert!(pipe.reader().is_err());
        for _ in 0..3 {
            pipe.push(&[1; FRAME_SAMPLES]);
        }
        let mut out = [0i16; FRAME_SAMPLES];
        reader.fill(&mut out, 1, |s| s);
        for _ in 0..1000 {
            pipe.push(&[9999; FRAME_SAMPLES]);
        }
        reader.fill(&mut out, 1, |s| s);
        assert!(out.iter().all(|&s| s == 9999));
        assert!(pipe.snapshot().queued_samples <= 10 * FRAME_SAMPLES);
        assert_eq!(pipe.snapshot().dropped, (990 + 2) * FRAME_SAMPLES as u64);
        drop(reader);
        let mut replacement = pipe.reader().unwrap();
        replacement.fill(&mut out, 1, |s| s);
        assert!(out.iter().all(|&s| s == 0));
    }

    #[test]
    fn stalled_reader_expires_private_and_pending_audio_before_resuming() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut out = [0i16; FRAME_SAMPLES];
        for _ in 0..3 {
            pipe.push(&[1111; FRAME_SAMPLES]);
        }
        reader.fill(&mut out, 1, |s| s);
        assert!(out.iter().all(|&s| s == 1111));
        for _ in 0..2 {
            pipe.push(&[1111; FRAME_SAMPLES]);
        }
        let epoch = reader.generation();
        // Neither bounded queue overflows: there are two old private frames and
        // two pending frames. Both become stale while the output thread stalls.
        std::thread::sleep(std::time::Duration::from_millis(160));
        for _ in 0..3 {
            pipe.push(&[2222; FRAME_SAMPLES]);
        }
        reader.fill(&mut out, 1, |s| s);
        assert!(
            out.iter().all(|&s| s == 2222),
            "Output resumed with stale pre-stall samples: {}",
            out[0]
        );
        assert_ne!(
            reader.generation(),
            epoch,
            "Native queue was not invalidated"
        );
        assert_eq!(pipe.snapshot().dropped, 4 * FRAME_SAMPLES as u64);
    }

    #[test]
    fn ingress_overflow_invalidates_the_native_output_epoch() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        for _ in 0..3 {
            pipe.push(&[1111; FRAME_SAMPLES]);
        }
        reader.fill(&mut [0i16; FRAME_SAMPLES], 1, |s| s);
        let epoch = reader.generation();
        for _ in 0..11 {
            pipe.push(&[2222; FRAME_SAMPLES]);
        }
        reader.refresh();
        assert_ne!(
            reader.generation(),
            epoch,
            "Ingress skipped audio but native output still uses its old epoch"
        );
        let mut out = [0i16; FRAME_SAMPLES];
        reader.fill(&mut out, 1, |s| s);
        assert!(out.iter().all(|&s| s == 2222));
    }

    #[test]
    fn first_callback_expires_pending_packets_at_the_local_age_boundary() {
        for age in [Duration::from_millis(99), Duration::from_millis(100)] {
            let now = Instant::now();
            let pipe = Arc::new(AudioPipe::default());
            let mut reader = pipe.reader().unwrap();
            let epoch = reader.generation();
            for _ in 0..3 {
                pipe.push_at(&[1234; FRAME_SAMPLES], now);
            }
            let mut out = [0i16; FRAME_SAMPLES];
            reader.fill_at(&mut out, 1, |s| s, now + age);
            let expired = age == Duration::from_millis(100);
            assert!(out.iter().all(|&s| s == if expired { 0 } else { 1234 }));
            assert_eq!(reader.generation() != epoch, expired);
            assert_eq!(pipe.snapshot().dropped, if expired { 1440 } else { 0 });
            assert_eq!(pipe.snapshot().underruns, 0);
        }
    }

    #[test]
    fn expired_private_audio_is_silent_until_fresh_prefill_completes() {
        let now = Instant::now();
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        for _ in 0..3 {
            pipe.push_at(&[1111; FRAME_SAMPLES], now);
        }
        let mut out = [0i16; FRAME_SAMPLES];
        reader.fill_at(&mut out, 1, |s| s, now);
        let epoch = reader.generation();
        reader.fill_at(&mut out, 1, |s| s, now + Duration::from_millis(100));
        assert_eq!(out, [0; FRAME_SAMPLES]);
        assert_ne!(reader.generation(), epoch);
        assert_eq!(pipe.snapshot().dropped, 2 * FRAME_SAMPLES as u64);
        let resumed_epoch = reader.generation();
        for count in 1..=3 {
            let arrived = now + Duration::from_millis(100 + count * 10);
            pipe.push_at(&[2222; FRAME_SAMPLES], arrived);
            reader.fill_at(&mut out, 1, |s| s, arrived);
            assert_eq!(out, [if count == 3 { 2222 } else { 0 }; FRAME_SAMPLES]);
            assert_eq!(reader.generation(), resumed_epoch);
        }
        assert_eq!(pipe.snapshot().drift_ppm, 0.0);
    }

    #[test]
    fn polling_without_consumption_does_not_renew_private_audio() {
        let now = Instant::now();
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        for _ in 0..3 {
            pipe.push_at(&[1111; FRAME_SAMPLES], now);
        }
        reader.refresh_at(now);
        let epoch = reader.generation();
        for ms in (10..100).step_by(10) {
            reader.refresh_at(now + Duration::from_millis(ms));
            assert_eq!(reader.generation(), epoch);
        }
        let resumed = now + Duration::from_millis(100);
        for _ in 0..3 {
            pipe.push_at(&[2222; FRAME_SAMPLES], resumed);
        }
        let mut out = [0; FRAME_SAMPLES];
        reader.fill_at(&mut out, 1, |s| s, resumed);
        assert_eq!(out, [2222; FRAME_SAMPLES]);
        assert_ne!(reader.generation(), epoch);
        assert_eq!(pipe.snapshot().dropped, 3 * FRAME_SAMPLES as u64);
    }

    #[test]
    fn partial_consumption_advances_age_to_the_remaining_source_samples() {
        let now = Instant::now();
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        pipe.push_at(&[1111; FRAME_SAMPLES], now);
        for _ in 0..2 {
            pipe.push_at(&[2222; FRAME_SAMPLES], now + Duration::from_millis(50));
        }
        let mut first = [0; FRAME_SAMPLES + 17];
        reader.fill_at(&mut first, 1, |s| s, now + Duration::from_millis(50));
        assert_eq!(&first[..FRAME_SAMPLES], &[1111; FRAME_SAMPLES]);
        assert_eq!(&first[FRAME_SAMPLES..], &[2222; 17]);
        let epoch = reader.generation();
        let mut next = [0; 23];
        reader.fill_at(&mut next, 1, |s| s, now + Duration::from_millis(100));
        assert_eq!(next, [2222; 23]);
        assert_eq!(reader.generation(), epoch);
        reader.fill_at(&mut next, 1, |s| s, now + Duration::from_millis(150));
        assert_eq!(next, [0; 23]);
        assert_ne!(reader.generation(), epoch);
        assert_eq!(pipe.snapshot().dropped, (2 * FRAME_SAMPLES - 40) as u64);
    }

    #[test]
    fn private_buffer_overflow_also_invalidates_native_output_and_tracks_age() {
        let now = Instant::now();
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        for _ in 0..3 {
            pipe.push_at(&[1111; FRAME_SAMPLES], now);
        }
        reader.fill_at(&mut [0; 1], 1, |s| s, now);
        let epoch = reader.generation();
        for _ in 0..8 {
            pipe.push_at(&[2222; FRAME_SAMPLES], now + Duration::from_millis(50));
        }
        // Eight pending frames fit; the private buffer overflows when drained.
        reader.refresh_at(now + Duration::from_millis(50));
        assert_ne!(reader.generation(), epoch);
        let epoch = reader.generation();
        let mut out = [0; FRAME_SAMPLES];
        reader.fill_at(&mut out, 1, |s| s, now + Duration::from_millis(100));
        assert_eq!(out, [2222; FRAME_SAMPLES]);
        assert_eq!(reader.generation(), epoch);
        assert_eq!(pipe.snapshot().dropped, (8 * FRAME_SAMPLES - 1) as u64);
        reader.fill_at(&mut out, 1, |s| s, now + Duration::from_millis(150));
        assert_eq!(out, [0; FRAME_SAMPLES]);
        assert_ne!(reader.generation(), epoch);
    }

    #[test]
    fn callback_batches_track_clock_drift_with_packet_jitter() {
        for ppm in [-1000.0, 1000.0] {
            let pipe = Arc::new(AudioPipe::default());
            let mut reader = pipe.reader().unwrap();
            let interval = FRAME_SAMPLES as f64 / (1.0 + ppm / 1_000_000.0);
            let mut packet = 0u64;
            let mut next_arrival = 0.0;
            let mut drift_sum = 0.0;
            let mut drift_observations = 0u64;
            let mut out = [0i16; FRAME_SAMPLES * 2];
            let base = Instant::now();
            let age_capacity = reader.ages.capacity();
            for tick in (0..48_000 * 180).step_by(FRAME_SAMPLES) {
                let now = base + Duration::from_millis(tick / 48);
                while tick as f64 >= next_arrival {
                    pipe.push_at(&[1234; FRAME_SAMPLES], now);
                    packet += 1;
                    next_arrival = packet as f64 * interval + ((packet * 73) % 145) as f64;
                }
                reader.fill_at(&mut out, 2, |s| s, now);
                assert_eq!(reader.ages.capacity(), age_capacity);
                if tick > 4800 {
                    assert!(
                        out.iter().all(|&s| s == 1234),
                        "gap at {ppm} ppm, tick {tick}"
                    );
                }
                if tick >= 48_000 * 120 {
                    // Packet delivery is quantized to callback boundaries. The
                    // controller follows that sawtooth; measure its steady mean
                    // across the final minute instead of a single phase of it.
                    let snapshot = pipe.snapshot();
                    drift_sum += snapshot.drift_ppm;
                    drift_observations += 1;
                    assert!((FRAME_SAMPLES..=3 * FRAME_SAMPLES).contains(&snapshot.queued_samples));
                }
            }
            let snapshot = pipe.snapshot();
            assert_eq!(snapshot.underruns, 0);
            assert_eq!(snapshot.dropped, 0);
            let mean_drift = drift_sum / drift_observations as f64;
            assert!(
                (mean_drift - ppm).abs() < 120.0,
                "ppm={ppm}, mean correction={mean_drift}"
            );
        }
    }

    #[test]
    fn concurrent_production_and_statistics_preserve_sample_order() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let source = pipe.clone();
        let monitor = pipe.clone();
        let done = Arc::new(AtomicBool::new(false));
        let finished = done.clone();
        let observer = std::thread::spawn(move || {
            while !finished.load(Ordering::Acquire) {
                let snapshot = monitor.snapshot();
                assert!(snapshot.drift_ppm.is_finite());
                std::thread::yield_now();
            }
        });
        let producer = std::thread::spawn(move || {
            for value in 1..=1000 {
                source.push(&[value; FRAME_SAMPLES]);
                std::thread::yield_now();
            }
        });
        let mut previous = 0;
        let mut out = [0i16; FRAME_SAMPLES];
        for _ in 0..2000 {
            reader.fill(&mut out, 1, |s| s);
            for &sample in &out {
                if sample != 0 {
                    assert!(sample >= previous, "stale audio replayed");
                    previous = sample;
                }
            }
            std::thread::yield_now();
        }
        producer.join().unwrap();
        done.store(true, Ordering::Release);
        observer.join().unwrap();
        assert!(previous > 0);
        assert!(pipe.pending.len() <= PENDING_FRAMES);
    }
}
