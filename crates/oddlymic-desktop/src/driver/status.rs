//! Layout shared by the native handle and the platform-neutral queue feeder.
use anyhow::{ensure, Result};
use oddlymic_core::FRAME_SAMPLES;

pub(super) const VERSION: u32 = 1;
const ONLINE: u32 = 1;
const CAPTURING: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Status {
    pub size: u32,
    pub version: u32,
    pub sample_rate: u32,
    pub channels: u32,
    pub bits_per_sample: u32,
    pub capacity_samples: u32,
    pub queued_samples: u32,
    pub flags: u32,
    pub generation: u64,
    pub written_samples: u64,
    pub read_samples: u64,
    pub underrun_samples: u64,
    pub dropped_samples: u64,
}

impl Status {
    pub fn capturing(self) -> bool {
        self.flags & CAPTURING != 0
    }
    pub fn online(self) -> bool {
        self.flags & ONLINE != 0
    }
    pub(super) fn validate(self) -> Result<Self> {
        ensure!(
            self.size as usize == std::mem::size_of::<Self>() && self.version == VERSION,
            "Incompatible OddlyMic driver ABI (version {}, size {})",
            self.version,
            self.size
        );
        ensure!(
            self.sample_rate == 48_000 && self.channels == 1 && self.bits_per_sample == 16,
            "OddlyMic driver must support 48 kHz mono PCM16"
        );
        ensure!(
            self.capacity_samples >= 2 * FRAME_SAMPLES as u32
                && self.queued_samples <= self.capacity_samples,
            "Invalid OddlyMic driver queue limits"
        );
        Ok(self)
    }
}
