//! Receiver-side controls affect virtual-microphone output and explicit WAV recording.
use anyhow::{ensure, Result};
use oddlymic_core::PcmFrame;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};

pub struct Controls {
    gain: AtomicU16,
    muted: AtomicBool,
    revision: AtomicU64,
}
impl Default for Controls {
    fn default() -> Self {
        Self::new(100, false).unwrap()
    }
}
impl Controls {
    pub fn new(gain_percent: u16, muted: bool) -> Result<Self> {
        ensure!(gain_percent <= 300, "Gain must be 0..300 percent");
        Ok(Self {
            gain: AtomicU16::new(gain_percent),
            muted: AtomicBool::new(muted),
            revision: AtomicU64::new(0),
        })
    }
    pub fn set_gain(&self, percent: u16) -> Result<()> {
        ensure!(percent <= 300, "Gain must be 0..300 percent");
        let old = self.gain.swap(percent, Ordering::AcqRel);
        if (old == 0) != (percent == 0) {
            self.revision.fetch_add(1, Ordering::AcqRel);
        }
        Ok(())
    }
    pub fn set_muted(&self, muted: bool) -> bool {
        let changed = self.muted.swap(muted, Ordering::AcqRel) != muted;
        if changed {
            self.revision.fetch_add(1, Ordering::AcqRel);
        }
        changed
    }
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
    fn target(&self) -> f32 {
        if self.muted.load(Ordering::Acquire) {
            0.0
        } else {
            self.gain.load(Ordering::Acquire) as f32 / 100.0
        }
    }
}

pub struct Processor {
    gain: f32,
}
pub struct Levels {
    pub input: f32,
    pub output: f32,
    pub clipped: u64,
}
impl Processor {
    pub fn new(controls: &Controls) -> Self {
        Self {
            gain: controls.target(),
        }
    }
    pub fn process(&mut self, samples: &mut PcmFrame, controls: &Controls) -> Levels {
        let revision = controls.revision();
        let target = controls.target();
        let mut result = Levels {
            input: 0.0,
            output: 0.0,
            clipped: 0,
        };
        // Smooth level changes over one 10 ms frame; muting emits silence immediately.
        let step = (target - self.gain) / samples.len() as f32;
        if target == 0.0 {
            self.gain = 0.0;
        }
        for sample in samples.iter_mut() {
            result.input = result.input.max((*sample as f32 / 32768.0).abs());
            if target != 0.0 {
                self.gain += step;
            }
            let value = (*sample as f32 * self.gain).round();
            if value > i16::MAX as f32 || value < i16::MIN as f32 {
                result.clipped += 1;
            }
            *sample = value.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            result.output = result.output.max((*sample as f32 / 32768.0).abs());
        }
        self.gain = target;
        if controls.revision() != revision || controls.target() == 0.0 {
            samples.fill(0);
            result.output = 0.0;
            result.clipped = 0;
            self.gain = 0.0;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oddlymic_core::FRAME_SAMPLES;
    #[test]
    fn gain_is_exact_at_unity_and_saturates_without_integer_wrap() {
        let controls = Controls::default();
        let mut processor = Processor::new(&controls);
        let original = std::array::from_fn(|i| (i as i16 - 240) * 100);
        let mut samples = original;
        processor.process(&mut samples, &controls);
        assert_eq!(samples, original);
        controls.set_gain(300).unwrap();
        processor.process(&mut [1000; FRAME_SAMPLES], &controls);
        let mut samples = std::array::from_fn(|i| if i % 2 == 0 { 20000 } else { -20000 });
        let levels = processor.process(&mut samples, &controls);
        assert_eq!(levels.clipped, FRAME_SAMPLES as u64);
        assert!(samples
            .iter()
            .enumerate()
            .all(|(i, &s)| s == if i % 2 == 0 { i16::MAX } else { i16::MIN }));
        assert!(controls.set_gain(301).is_err());
    }
    #[test]
    fn mute_and_zero_gain_emit_exact_silence_and_unmute_fades_up() {
        let controls = Controls::new(200, true).unwrap();
        let mut processor = Processor::new(&controls);
        let mut samples = [1234; FRAME_SAMPLES];
        let levels = processor.process(&mut samples, &controls);
        assert!(levels.input > 0.0);
        assert_eq!(samples, [0; FRAME_SAMPLES]);
        controls.set_muted(false);
        let mut samples = [1234; FRAME_SAMPLES];
        processor.process(&mut samples, &controls);
        assert!(samples.windows(2).all(|s| s[0] <= s[1]));
        assert_eq!(samples[FRAME_SAMPLES - 1], 2468);
        controls.set_gain(0).unwrap();
        let mut samples = [i16::MAX; FRAME_SAMPLES];
        processor.process(&mut samples, &controls);
        assert_eq!(samples, [0; FRAME_SAMPLES]);
    }
}
