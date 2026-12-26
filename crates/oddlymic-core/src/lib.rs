//! Shared encrypted PCM transport. No platform audio APIs live here.
pub mod buffer;
pub mod codec;
pub mod datagram;
pub mod discovery;
pub mod opus_timeline;
pub mod pairing;
pub mod pairing_qr;
pub mod protocol;
#[cfg(windows)]
pub mod scheduling;
pub mod sender;
pub mod tcp;
pub mod timeline;

pub const SAMPLE_RATE: u32 = 48_000;
pub const FRAME_SAMPLES: usize = 480;
pub type PcmFrame = [i16; FRAME_SAMPLES];

// Local age since AudioSender::submit, including time spent in the Opus assembler.
pub(crate) fn send_expired(submitted: std::time::Instant, now: std::time::Instant) -> bool {
    now.saturating_duration_since(submitted) >= std::time::Duration::from_millis(100)
}
