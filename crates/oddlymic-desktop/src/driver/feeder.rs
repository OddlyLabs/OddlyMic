//! Driver queue refill and diagnostics, independent of the Windows handle.
use super::Status;
use crate::playback::PlaybackReader;
use anyhow::{ensure, Result};
use oddlymic_core::FRAME_SAMPLES;
use std::time::Duration;

const TARGET_SAMPLES: usize = 2 * FRAME_SAMPLES;
const MAX_CAPTURE_IDLE: Duration = Duration::from_millis(100);

pub(super) fn deficit(queued_samples: u32) -> usize {
    TARGET_SAMPLES.saturating_sub(queued_samples as usize)
}

pub(super) trait Sink {
    fn status(&self) -> Result<Status>;
    fn reset(&self) -> Result<()>;
    fn write(&mut self, samples: &[i16]) -> Result<()>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Snapshot {
    pub device: Status,
    /// Largest interval between pump observations during the same capture run.
    pub max_gap_us: u64,
    pub gaps_over_10ms: u64,
    /// Counter deltas observed during active runs, excluding old device history.
    pub missing_samples: u64,
    pub discarded_samples: u64,
    /// Recoveries after no capture-counter progress while still in RUN.
    pub capture_stalls: u64,
}

pub(super) struct Feeder {
    generation: u64,
    epoch: u64,
    previous: Option<Status>,
    capture_idle: Duration,
    snapshot: Snapshot,
}

impl Feeder {
    pub(super) fn new(device: Status, epoch: u64) -> Self {
        Self {
            generation: device.generation,
            epoch,
            previous: None,
            capture_idle: Duration::ZERO,
            snapshot: Snapshot {
                device,
                ..Default::default()
            },
        }
    }

    pub(super) fn poll(
        &mut self,
        device: &mut impl Sink,
        reader: &mut PlaybackReader,
        elapsed: Duration,
    ) -> Result<Snapshot> {
        self.refill(device, reader, elapsed)
    }

    fn refill(
        &mut self,
        device: &mut impl Sink,
        reader: &mut PlaybackReader,
        elapsed: Duration,
    ) -> Result<Snapshot> {
        let mut current = device.status()?;
        ensure!(current.online(), "OddlyMic device stopped or suspended");
        let mut capture_idle = Duration::ZERO;
        if let Some(previous) = self.previous {
            if previous.capturing()
                && current.capturing()
                && previous.generation == current.generation
            {
                let gap = elapsed.as_micros().min(u64::MAX as u128) as u64;
                self.snapshot.max_gap_us = self.snapshot.max_gap_us.max(gap);
                self.snapshot.gaps_over_10ms += u64::from(gap > 10_000);
                self.snapshot.missing_samples += current
                    .underrun_samples
                    .saturating_sub(previous.underrun_samples);
                self.snapshot.discarded_samples += current
                    .dropped_samples
                    .saturating_sub(previous.dropped_samples);
                // Polling alone is not capture progress. Include silent pulls
                // and catch-up skips: neither increments the successful reads.
                if current.read_samples == previous.read_samples
                    && current.underrun_samples == previous.underrun_samples
                    && current.dropped_samples == previous.dropped_samples
                {
                    capture_idle = self.capture_idle.saturating_add(elapsed);
                }
            }
        }
        self.capture_idle = capture_idle;
        self.previous = Some(current);
        reader.refresh();
        if current.generation != self.generation {
            // No audio accumulated while idle may enter a new capture run.
            reader.clear();
            self.epoch = reader.generation();
            self.generation = current.generation;
        } else if reader.generation() != self.epoch {
            // Local expiry/overflow already selected fresh audio. Preserve it
            // while resetting the native queue instead of clearing it twice.
            self.epoch = reader.generation();
            device.reset()?;
            current = device.status()?;
            self.generation = current.generation;
            self.capture_idle = Duration::ZERO;
        } else if self.capture_idle >= MAX_CAPTURE_IDLE {
            // The private reader may be empty while old audio is stuck in the
            // device queue. Expire both stages before allowing another refill.
            reader.clear();
            device.reset()?;
            current = device.status()?;
            self.epoch = reader.generation();
            self.generation = current.generation;
            self.capture_idle = Duration::ZERO;
            self.snapshot.capture_stalls += 1;
        }
        if !current.capturing() {
            reader.clear();
            self.epoch = reader.generation();
        } else {
            // Refill the actual deficit. Whole 10 ms writes leave the nominal
            // 20 ms queue as low as 10 ms, so a 15 ms wake can otherwise starve it.
            // Bound the work to the initially observed deficit: no busy loop
            // chasing a capture clock that advances while the writes execute.
            let mut missing = deficit(current.queued_samples);
            while missing != 0 {
                let count = missing.min(FRAME_SAMPLES);
                let mut frame = [0i16; FRAME_SAMPLES];
                reader.fill(&mut frame[..count], 1, |s| s);
                if reader.generation() != self.epoch {
                    device.reset()?;
                    self.epoch = reader.generation();
                    current = device.status()?;
                    self.generation = current.generation;
                    break;
                }
                device.write(&frame[..count])?;
                current.queued_samples += count as u32;
                missing -= count;
            }
        }
        self.snapshot.device = current;
        Ok(self.snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::AudioPipe;
    use std::{cell::RefCell, collections::VecDeque, sync::Arc};

    struct SimulatedDevice {
        state: RefCell<(Status, VecDeque<i16>)>,
        captured: Vec<i16>,
        largest_queue: usize,
    }
    impl SimulatedDevice {
        fn new() -> Self {
            Self {
                state: RefCell::new((
                    Status {
                        flags: 5,
                        capacity_samples: 4800,
                        ..Default::default()
                    },
                    VecDeque::new(),
                )),
                captured: Vec::new(),
                largest_queue: 0,
            }
        }
        fn capture(&mut self, count: usize) {
            let (status, queue) = self.state.get_mut();
            for _ in 0..count {
                let sample = if let Some(value) = queue.pop_front() {
                    status.read_samples += 1;
                    value
                } else {
                    status.underrun_samples += 1;
                    0
                };
                self.captured.push(sample);
            }
            status.queued_samples = queue.len() as u32;
        }
        fn capturing(&mut self, value: bool) {
            self.reset().unwrap();
            self.state.get_mut().0.flags = if value { 5 } else { 1 };
        }
    }
    impl Sink for SimulatedDevice {
        fn status(&self) -> Result<Status> {
            Ok(self.state.borrow().0)
        }
        fn reset(&self) -> Result<()> {
            let mut state = self.state.borrow_mut();
            state.0.generation += 1;
            state.0.queued_samples = 0;
            state.1.clear();
            Ok(())
        }
        fn write(&mut self, samples: &[i16]) -> Result<()> {
            assert!(!samples.is_empty() && samples.len() <= FRAME_SAMPLES);
            let (status, queue) = self.state.get_mut();
            assert!(status.capturing());
            queue.extend(samples);
            status.written_samples += samples.len() as u64;
            status.queued_samples = queue.len() as u32;
            self.largest_queue = self.largest_queue.max(queue.len());
            Ok(())
        }
    }
    fn push(pipe: &AudioPipe, value: i16, frames: usize) {
        for _ in 0..frames {
            pipe.push(&[value; FRAME_SAMPLES]);
        }
    }

    #[test]
    fn refill_survives_delayed_wakes_without_increasing_queue_budget() {
        // A healthy 48 kHz capture clock; only the user-mode pump is delayed.
        // 3/3/3/15/3/3 ms wakes expose block-size quantization in the old pump.
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = SimulatedDevice::new();
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        push(&pipe, 1234, 3);
        feeder
            .refill(&mut device, &mut reader, Duration::ZERO)
            .unwrap();
        let mut previous_wake = 0;
        for ms in 1..=2000 {
            device.capture(48);
            if ms % 10 == 0 {
                push(&pipe, 1234, 1);
            }
            if [0, 3, 6, 9, 24, 27].contains(&(ms % 30)) {
                feeder
                    .refill(
                        &mut device,
                        &mut reader,
                        Duration::from_millis(ms - previous_wake),
                    )
                    .unwrap();
                previous_wake = ms;
            }
        }
        assert_eq!(
            device.status().unwrap().underrun_samples,
            0,
            "Driver queue ran dry despite a 20 ms budget and at most 15 ms between wakes"
        );
        assert!(
            device.captured.iter().all(|&sample| sample == 1234),
            "Audio became discontinuous"
        );
        assert!(
            device.largest_queue <= TARGET_SAMPLES,
            "Refill exceeded the 20 ms queue budget"
        );
        assert_eq!(pipe.snapshot().underruns, 0);
        assert_eq!(pipe.snapshot().dropped, 0);
        assert_eq!(feeder.snapshot.max_gap_us, 15_000);
        assert!(feeder.snapshot.gaps_over_10ms > 0);
    }

    #[test]
    fn reconnect_and_capture_restart_cannot_replay_old_samples() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = SimulatedDevice::new();
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        push(&pipe, 1111, 3);
        feeder
            .refill(&mut device, &mut reader, Duration::ZERO)
            .unwrap();
        device.capture(144);
        pipe.clear();
        push(&pipe, 2222, 3);
        feeder
            .refill(&mut device, &mut reader, Duration::from_millis(3))
            .unwrap();
        assert!(device.state.borrow().1.iter().all(|&s| s == 2222));
        device.capturing(false);
        push(&pipe, 3333, 4);
        feeder
            .refill(&mut device, &mut reader, Duration::from_secs(60))
            .unwrap();
        assert!(device.state.borrow().1.is_empty());
        device.capturing(true);
        feeder
            .refill(&mut device, &mut reader, Duration::from_secs(60))
            .unwrap();
        assert!(device.state.borrow().1.iter().all(|&s| s == 0));
        assert!(
            feeder.snapshot.max_gap_us < 60_000_000,
            "Idle time was counted as an audio stall"
        );
    }

    #[test]
    fn ingress_discontinuity_flushes_samples_already_queued_in_the_device() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = SimulatedDevice::new();
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        push(&pipe, 1111, 3);
        feeder
            .refill(&mut device, &mut reader, Duration::ZERO)
            .unwrap();
        assert_eq!(device.state.borrow().1.len(), TARGET_SAMPLES);
        let old_generation = device.status().unwrap().generation;
        // The device queue remains full while the user-mode consumer falls behind.
        // Recovery must reset it before calculating a fresh refill deficit.
        push(&pipe, 2222, 11);
        feeder
            .refill(&mut device, &mut reader, Duration::from_millis(3))
            .unwrap();
        assert_ne!(device.status().unwrap().generation, old_generation);
        assert_eq!(device.state.borrow().1.len(), TARGET_SAMPLES);
        assert!(device.state.borrow().1.iter().all(|&sample| sample == 2222));
        device.capture(TARGET_SAMPLES);
        assert!(device.captured.iter().all(|&sample| sample == 2222));
    }

    #[test]
    fn stalled_pump_flushes_device_and_private_audio_before_refilling() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = SimulatedDevice::new();
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        push(&pipe, 1111, 3);
        feeder
            .poll(&mut device, &mut reader, Duration::ZERO)
            .unwrap();
        let epoch = device.status().unwrap().generation;
        assert!(device.state.borrow().1.iter().all(|&sample| sample == 1111));
        std::thread::sleep(Duration::from_millis(160));
        push(&pipe, 2222, 3);
        feeder
            .poll(&mut device, &mut reader, Duration::from_millis(160))
            .unwrap();
        assert_ne!(device.status().unwrap().generation, epoch);
        assert_eq!(device.state.borrow().1.len(), TARGET_SAMPLES);
        device.capture(TARGET_SAMPLES);
        assert!(device.captured.iter().all(|&sample| sample == 2222));
        assert_eq!(pipe.snapshot().dropped, FRAME_SAMPLES as u64);
    }

    #[test]
    fn continuous_polling_expires_a_device_queue_whose_capture_clock_stopped() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = SimulatedDevice::new();
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        push(&pipe, 1111, 3);
        feeder
            .poll(&mut device, &mut reader, Duration::ZERO)
            .unwrap();
        device.capture(FRAME_SAMPLES);
        feeder
            .poll(&mut device, &mut reader, Duration::from_millis(10))
            .unwrap();
        assert_eq!(pipe.snapshot().queued_samples, 0);
        assert_eq!(device.state.borrow().1.len(), TARGET_SAMPLES);
        let epoch = device.status().unwrap().generation;
        // The pump keeps waking, but the device consumes nothing. All audio is
        // already in the native queue, outside the reader's local-age tracking.
        for _ in 0..9 {
            feeder
                .poll(&mut device, &mut reader, Duration::from_millis(10))
                .unwrap();
            assert_eq!(device.status().unwrap().generation, epoch);
        }
        feeder
            .poll(&mut device, &mut reader, Duration::from_millis(10))
            .unwrap();
        assert_ne!(
            device.status().unwrap().generation,
            epoch,
            "Native capture made no progress for 100 ms but retained its old queue"
        );
        assert_eq!(device.state.borrow().1.len(), TARGET_SAMPLES);
        assert!(device.state.borrow().1.iter().all(|&sample| sample == 0));
        device.captured.clear();
        device.capture(TARGET_SAMPLES);
        assert!(device.captured.iter().all(|&sample| sample == 0));
        push(&pipe, 2222, 3);
        feeder
            .poll(&mut device, &mut reader, Duration::from_millis(20))
            .unwrap();
        assert!(device.state.borrow().1.iter().all(|&sample| sample == 2222));
        assert_eq!(feeder.snapshot.capture_stalls, 1);
    }

    #[test]
    fn capture_progress_restarts_the_stall_deadline_and_idle_is_excluded() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = SimulatedDevice::new();
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        push(&pipe, 1234, 3);
        feeder
            .poll(&mut device, &mut reader, Duration::ZERO)
            .unwrap();
        let epoch = device.status().unwrap().generation;
        for _ in 0..4 {
            feeder
                .poll(&mut device, &mut reader, Duration::from_millis(99))
                .unwrap();
            assert_eq!(device.status().unwrap().generation, epoch);
            device.capture(FRAME_SAMPLES);
            push(&pipe, 1234, 1);
            feeder
                .poll(&mut device, &mut reader, Duration::from_millis(1))
                .unwrap();
            assert_eq!(feeder.snapshot.capture_stalls, 0);
        }
        device.capturing(false);
        for _ in 0..3 {
            feeder
                .poll(&mut device, &mut reader, Duration::from_secs(60))
                .unwrap();
        }
        assert_eq!(feeder.snapshot.capture_stalls, 0);
        assert!(device.state.borrow().1.is_empty());
        device.capturing(true);
        feeder
            .poll(&mut device, &mut reader, Duration::from_secs(60))
            .unwrap();
        assert_eq!(feeder.snapshot.capture_stalls, 0);
        assert_eq!(feeder.capture_idle, Duration::ZERO);
    }

    #[test]
    fn silent_capture_progress_does_not_count_as_a_stalled_clock() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = SimulatedDevice::new();
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        // The first observation is an empty ring. The capture clock can pull
        // silence before the writer has filled it: only underruns advance.
        feeder.previous = Some(device.status().unwrap());
        feeder.capture_idle = Duration::from_millis(99);
        device.capture(FRAME_SAMPLES);
        assert_eq!(device.status().unwrap().read_samples, 0);
        feeder
            .poll(&mut device, &mut reader, Duration::from_millis(10))
            .unwrap();
        assert_eq!(feeder.snapshot.capture_stalls, 0);
        assert_eq!(feeder.capture_idle, Duration::ZERO);
        assert_eq!(feeder.snapshot.missing_samples, FRAME_SAMPLES as u64);
        assert_eq!(device.status().unwrap().generation, 0);
    }

    #[test]
    fn failed_stall_reset_is_reported_without_refilling_old_audio() {
        struct RejectReset(SimulatedDevice);
        impl Sink for RejectReset {
            fn status(&self) -> Result<Status> {
                self.0.status()
            }
            fn reset(&self) -> Result<()> {
                anyhow::bail!("simulated RESET failure")
            }
            fn write(&mut self, samples: &[i16]) -> Result<()> {
                self.0.write(samples)
            }
        }
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = RejectReset(SimulatedDevice::new());
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        push(&pipe, 1111, 3);
        feeder
            .poll(&mut device, &mut reader, Duration::ZERO)
            .unwrap();
        let written = device.status().unwrap().written_samples;
        let error = feeder
            .poll(&mut device, &mut reader, Duration::from_millis(100))
            .unwrap_err();
        assert!(error.to_string().contains("RESET failure"));
        assert_eq!(device.status().unwrap().written_samples, written);
        assert_eq!(feeder.snapshot.capture_stalls, 0);
        assert_eq!(pipe.snapshot().queued_samples, 0);
    }

    #[test]
    fn driver_catch_up_skips_are_capture_progress() {
        let pipe = Arc::new(AudioPipe::default());
        let mut reader = pipe.reader().unwrap();
        let mut device = SimulatedDevice::new();
        let mut feeder = Feeder::new(device.status().unwrap(), reader.generation());
        push(&pipe, 1234, 3);
        feeder
            .poll(&mut device, &mut reader, Duration::ZERO)
            .unwrap();
        feeder
            .poll(&mut device, &mut reader, Duration::from_millis(99))
            .unwrap();
        // OddlyMicSkip consumes queued samples into DroppedSamples, not
        // ReadSamples. Model a partial catch-up with no silent underrun.
        {
            let (status, queue) = device.state.get_mut();
            queue.drain(..FRAME_SAMPLES);
            status.queued_samples = queue.len() as u32;
            status.dropped_samples += FRAME_SAMPLES as u64;
        }
        feeder
            .poll(&mut device, &mut reader, Duration::from_millis(10))
            .unwrap();
        assert_eq!(device.status().unwrap().generation, 0);
        assert_eq!(feeder.snapshot.capture_stalls, 0);
        assert_eq!(feeder.capture_idle, Duration::ZERO);
        assert_eq!(feeder.snapshot.discarded_samples, FRAME_SAMPLES as u64);
        assert_eq!(device.state.borrow().1.len(), TARGET_SAMPLES);
        assert!(device.state.borrow().1.iter().all(|&sample| sample == 1234));
    }
}
