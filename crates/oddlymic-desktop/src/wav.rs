//! Optional recording runs independently of the live playback path.
use anyhow::{Context, Result};
use oddlymic_core::PcmFrame;
use std::{
    io::{Seek, Write},
    path::Path,
    sync::{
        mpsc::{sync_channel, SyncSender, TrySendError},
        Arc, OnceLock,
    },
    thread::{self, JoinHandle},
};

// At most one second of raw audio, independent of the playback buffer.
const MAX_FRAMES: usize = 100;
pub(super) type Failure = Arc<OnceLock<String>>;

pub(super) struct Recording {
    input: Option<SyncSender<PcmFrame>>,
    worker: Option<JoinHandle<()>>,
    failure: Failure,
}

impl Recording {
    pub(super) fn create(path: &Path, failure: Failure) -> Result<Self> {
        let file = std::fs::File::create(path).context("Cannot create WAV file")?;
        Self::start(std::io::BufWriter::new(file), failure)
    }

    fn start<W: Write + Seek + Send + 'static>(sink: W, failure: Failure) -> Result<Self> {
        let mut wav = hound::WavWriter::new(
            sink,
            hound::WavSpec {
                channels: 1,
                sample_rate: oddlymic_core::SAMPLE_RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .context("Cannot write WAV header")?;
        let (tx, rx) = sync_channel::<PcmFrame>(MAX_FRAMES);
        let error = failure.clone();
        let worker = thread::Builder::new()
            .name("oddlymic-wav".into())
            .spawn(move || {
                for frame in rx {
                    if let Err(e) = frame
                        .into_iter()
                        .try_for_each(|sample| wav.write_sample(sample))
                    {
                        let _ = error.set(format!("WAV write failed: {e}"));
                        break;
                    }
                }
                if let Err(e) = wav.finalize() {
                    let _ = error.set(format!("WAV finalize failed: {e}"));
                }
            })?;
        Ok(Self {
            input: Some(tx),
            worker: Some(worker),
            failure,
        })
    }

    pub(super) fn push(&mut self, frame: &PcmFrame) {
        let Some(input) = self.input.as_ref() else {
            return;
        };
        if let Err(e) = input.try_send(*frame) {
            let message = match e {
                TrySendError::Full(_) => "WAV recording stopped: disk queue full",
                TrySendError::Disconnected(_) => "WAV recording worker stopped",
            };
            let _ = self.failure.set(message.into());
            // Preserve a contiguous prefix. Never silently skip samples or reconnect.
            self.input = None;
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.input.take();
        if let Some(worker) = self.worker.take() {
            if worker.join().is_err() {
                let _ = self.failure.set("WAV recording worker panicked".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Cursor, SeekFrom};
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(Default)]
    struct FaultyDisk {
        data: Cursor<Vec<u8>>,
        fail_write: Arc<AtomicBool>,
        fail_seek: bool,
    }
    impl Write for FaultyDisk {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.fail_write.load(Ordering::Acquire) {
                return Err(io::Error::other("disk full"));
            }
            self.data.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Seek for FaultyDisk {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            if self.fail_seek {
                return Err(io::Error::other("seek failed"));
            }
            self.data.seek(pos)
        }
    }

    #[test]
    fn recording_preserves_write_and_finalize_errors() {
        for finalize in [false, true] {
            let failure = Failure::default();
            let disk = FaultyDisk {
                fail_seek: finalize,
                ..Default::default()
            };
            let fail = disk.fail_write.clone();
            let mut recording = Recording::start(disk, failure.clone()).unwrap();
            fail.store(!finalize, Ordering::Release);
            recording.push(&[1; oddlymic_core::FRAME_SAMPLES]);
            drop(recording);
            let message = failure.get().unwrap();
            assert!(
                message.contains(if finalize { "finalize" } else { "write" }),
                "{message}"
            );
        }
    }

    #[test]
    fn full_queue_disables_only_the_recorder_and_keeps_a_contiguous_prefix() {
        let (tx, rx) = sync_channel(1);
        let mut recording = Recording {
            input: Some(tx),
            worker: None,
            failure: Failure::default(),
        };
        let frame = [1; oddlymic_core::FRAME_SAMPLES];
        recording.push(&frame);
        recording.push(&frame);
        assert_eq!(rx.recv().unwrap(), frame);
        recording.push(&frame);
        assert!(rx.try_recv().is_err());
        assert!(recording.failure.get().unwrap().contains("queue full"));
    }
}
