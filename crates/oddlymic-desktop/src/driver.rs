//! OddlyMic private PCM ABI. Network packets never enter this interface.
mod feeder;
mod status;
use crate::playback::{AudioPipe, PlaybackReader};
use anyhow::{ensure, Context, Result};
pub use feeder::Snapshot as PumpSnapshot;
use oddlymic_core::FRAME_SAMPLES;
pub use status::Status;
use status::VERSION;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const QUERY: u32 = 0x0022_6000;
const START: u32 = 0x0022_a004;
const STOP: u32 = 0x0022_a008;
const RESET: u32 = 0x0022_a00c;

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        fs::{File, OpenOptions},
        io::Write,
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    };
    use windows_sys::Win32::{
        Media::{timeBeginPeriod, timeEndPeriod},
        System::IO::DeviceIoControl,
    };

    pub struct Device {
        file: File,
        writable: bool,
    }
    impl Device {
        pub fn open(writable: bool) -> Result<Self> {
            let file = OpenOptions::new().read(true).write(writable).share_mode(3)
                .open(r"\\.\OddlyMicPcm")
                .context("Cannot open OddlyMic driver. Install its signed/test-signed package on a configured test system; only one receiver can write at a time")?;
            let device = Self { file, writable };
            device.status()?;
            Ok(device)
        }
        pub fn status(&self) -> Result<Status> {
            let mut status = Status::default();
            let mut returned = 0;
            // Both buffers live until synchronous DeviceIoControl returns. QUERY is METHOD_BUFFERED.
            let ok = unsafe {
                DeviceIoControl(
                    self.file.as_raw_handle(),
                    QUERY,
                    std::ptr::null(),
                    0,
                    (&mut status as *mut Status).cast(),
                    std::mem::size_of::<Status>() as u32,
                    &mut returned,
                    std::ptr::null_mut(),
                )
            };
            ensure!(
                ok != 0,
                "Driver status query failed: {}",
                std::io::Error::last_os_error()
            );
            ensure!(
                returned as usize == std::mem::size_of::<Status>(),
                "Truncated driver status"
            );
            status.validate()
        }
        fn control(&self, code: u32) -> Result<()> {
            ensure!(
                self.writable,
                "A read-only driver handle cannot control the stream"
            );
            let request = [8u32, VERSION];
            let mut returned = 0;
            let ok = unsafe {
                DeviceIoControl(
                    self.file.as_raw_handle(),
                    code,
                    request.as_ptr().cast(),
                    8,
                    std::ptr::null_mut(),
                    0,
                    &mut returned,
                    std::ptr::null_mut(),
                )
            };
            ensure!(
                ok != 0,
                "Driver control failed: {}",
                std::io::Error::last_os_error()
            );
            ensure!(returned == 0, "Unexpected driver control response");
            Ok(())
        }
        pub fn start(&self) -> Result<()> {
            self.control(START)
        }
        pub fn reset(&self) -> Result<()> {
            self.control(RESET)
        }
        pub fn stop(&self) -> Result<()> {
            self.control(STOP)
        }
        pub fn write(&mut self, frame: &[i16]) -> Result<()> {
            ensure!(
                !frame.is_empty() && frame.len() <= FRAME_SAMPLES,
                "Invalid PCM write length"
            );
            let mut bytes = [0u8; FRAME_SAMPLES * 2];
            for (out, sample) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(frame) {
                out.copy_from_slice(&sample.to_le_bytes());
            }
            self.file
                .write_all(&bytes[..frame.len() * 2])
                .context("Writing PCM to OddlyMic driver")
        }
    }
    pub struct TimerResolution(bool);
    impl TimerResolution {
        pub fn new() -> Self {
            Self(unsafe { timeBeginPeriod(1) } == 0)
        }
    }
    impl Drop for TimerResolution {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    timeEndPeriod(1);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    pub struct Device;
    impl Device {
        pub fn open(_: bool) -> Result<Self> {
            anyhow::bail!("Native microphone driver requires Windows")
        }
        pub fn status(&self) -> Result<Status> {
            anyhow::bail!("Native driver requires Windows")
        }
        pub fn start(&self) -> Result<()> {
            anyhow::bail!("Native driver requires Windows")
        }
        pub fn reset(&self) -> Result<()> {
            anyhow::bail!("Native driver requires Windows")
        }
        pub fn stop(&self) -> Result<()> {
            anyhow::bail!("Native driver requires Windows")
        }
        pub fn write(&mut self, _: &[i16]) -> Result<()> {
            anyhow::bail!("Native driver requires Windows")
        }
    }
    pub struct TimerResolution;
    impl TimerResolution {
        pub fn new() -> Self {
            Self
        }
    }
}
pub use platform::Device;

impl feeder::Sink for Device {
    fn status(&self) -> Result<Status> {
        self.status()
    }
    fn reset(&self) -> Result<()> {
        self.reset()
    }
    fn write(&mut self, samples: &[i16]) -> Result<()> {
        self.write(samples)
    }
}

/// Explicit opt-in hardware test: synthetic audio, exact virtual input only.
pub fn self_test(
    seconds: u32,
    encrypted: bool,
    transport: oddlymic_core::datagram::Transport,
    diagnostic_wav: Option<&std::path::Path>,
) -> Result<()> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::SampleFormat;
    use std::time::Instant;
    ensure!(
        (4..=300).contains(&seconds),
        "Synthetic test duration must be 4..300 seconds"
    );
    let expected_frames = seconds as usize * 100;
    let capture_limit = 48_000 * (seconds as usize + 2);
    #[cfg(windows)]
    let _scheduling = oddlymic_core::scheduling::AudioThread::enter();
    let mut driver = Device::open(!encrypted)?;
    ensure!(
        driver.status()?.online(),
        "Native microphone device is offline"
    );
    let input = cpal::default_host()
        .input_devices()?
        .find(|d| {
            d.name()
                .is_ok_and(|name| name.contains("OddlyMic Microphone"))
        })
        .context("The OddlyMic Microphone capture endpoint was not enumerated")?;
    let config = input
        .supported_input_configs()?
        .find(|c| {
            c.min_sample_rate().0 <= 48_000
                && c.max_sample_rate().0 >= 48_000
                && matches!(c.sample_format(), SampleFormat::F32 | SampleFormat::I16)
        })
        .context("The native capture endpoint does not offer 48 kHz PCM")?
        .with_sample_rate(cpal::SampleRate(48_000));
    let channels = config.channels() as usize;
    let format = config.sample_format();
    let samples = Arc::new(Mutex::new(Vec::<f32>::with_capacity(capture_limit)));
    let data = samples.clone();
    let errors = Arc::new(Mutex::new(Vec::new()));
    let report = errors.clone();
    let on_error = move |e: cpal::StreamError| report.lock().unwrap().push(e.to_string());
    let stream = match format {
        SampleFormat::F32 => input.build_input_stream(
            &config.into(),
            move |pcm: &[f32], _| {
                let mut out = data.lock().unwrap();
                for frame in pcm.chunks(channels) {
                    if out.len() < capture_limit {
                        out.push(frame[0]);
                    }
                }
            },
            on_error,
            None,
        )?,
        SampleFormat::I16 => input.build_input_stream(
            &config.into(),
            move |pcm: &[i16], _| {
                let mut out = data.lock().unwrap();
                for frame in pcm.chunks(channels) {
                    if out.len() < capture_limit {
                        out.push(frame[0] as f32 / 32768.0);
                    }
                }
            },
            on_error,
            None,
        )?,
        _ => unreachable!(),
    };
    let mut network = if encrypted {
        Some(TestNetwork::start(transport)?)
    } else {
        None
    };
    if !encrypted {
        driver.start()?;
    }
    stream.play()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !driver.status()?.capturing() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    ensure!(
        driver.status()?.capturing(),
        "Capture stream never entered RUN"
    );
    let _timer = platform::TimerResolution::new();
    let before = driver.status()?;
    samples.lock().unwrap().clear();
    let start = Instant::now();
    for index in 0..expected_frames {
        let frame = std::array::from_fn(|i| {
            let phase =
                (index * FRAME_SAMPLES + i) as f64 * 440.0 * std::f64::consts::TAU / 48_000.0;
            (phase.sin() * 8000.0) as i16
        });
        if let Some(network) = network.as_ref() {
            network.sender.submit(frame);
            thread::sleep(
                (start + Duration::from_millis((index as u64 + 1) * 10))
                    .saturating_duration_since(Instant::now()),
            );
        } else {
            // Match the production queue budget and partial-write behavior,
            // preserving every synthetic source sample across split writes.
            let deadline = Instant::now() + Duration::from_secs(2);
            let mut offset = 0;
            while offset != frame.len() {
                ensure!(
                    Instant::now() < deadline,
                    "Native capture stopped consuming PCM"
                );
                let count =
                    feeder::deficit(driver.status()?.queued_samples).min(frame.len() - offset);
                if count == 0 {
                    thread::sleep(Duration::from_millis(1));
                    continue;
                }
                driver.write(&frame[offset..offset + count])?;
                offset += count;
            }
        }
    }
    let mut transport_error = None;
    if let Some(mut network) = network.take() {
        let deadline = Instant::now() + Duration::from_secs(2);
        while network.receiver.stats.lock().unwrap().frames < expected_frames as u64
            && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(5));
        }
        let sent = network.sender.status();
        let received = network.receiver.stats.lock().unwrap().frames;
        if sent.frames_sent != expected_frames as u64
            || sent.dropped_frames != 0
            || received != expected_frames as u64
        {
            transport_error = Some(format!(
                "Encrypted test transport lost frames: sent={}, dropped={}, received={received}",
                sent.frames_sent, sent.dropped_frames
            ));
        }
        let output_error = network.output.error.lock().unwrap().clone();
        ensure!(
            output_error.is_none(),
            "Native output failed: {output_error:?}"
        );
        let buffer = network.receiver.buffer.snapshot();
        let pump = *network.output.status.lock().unwrap();
        println!("Native pump: max_gap_us={}, gaps_over_10ms={}, observed_missing={}, observed_discarded={}.",
            pump.max_gap_us, pump.gaps_over_10ms, pump.missing_samples, pump.discarded_samples);
        println!(
            "Encrypted loopback: {} frames sent, {received} received; queue={}, underruns={}, dropped={}, silence_samples={}.",
            sent.frames_sent,
            buffer.queued_samples, buffer.underruns, buffer.dropped, buffer.silence_samples
        );
        if transport.is_udp() {
            let stats = network.receiver.stats.lock().unwrap();
            println!(
                "UDP: reordered={}, lost={}, late={}, rejected={}, resyncs={}.",
                stats.reordered, stats.lost, stats.late, stats.rejected, stats.resyncs
            );
        }
        network.sender.stop();
        network.receiver.stop()?;
        drop(network);
    } else {
        let deadline = Instant::now() + Duration::from_secs(2);
        while driver.status()?.queued_samples != 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        driver.stop()?;
    }
    thread::sleep(Duration::from_millis(500));
    let after = driver.status()?;
    drop(stream);
    ensure!(
        errors.lock().unwrap().is_empty(),
        "Capture errors: {:?}",
        *errors.lock().unwrap()
    );
    let data = samples.lock().unwrap();
    println!(
        "Native capture: {} samples; driver read={}, underrun={}, dropped={}, remaining={}.",
        data.len(),
        after.read_samples.saturating_sub(before.read_samples),
        after
            .underrun_samples
            .saturating_sub(before.underrun_samples),
        after.dropped_samples.saturating_sub(before.dropped_samples),
        after.queued_samples
    );
    if let Some(path) = diagnostic_wav {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .context("Refusing to overwrite an existing diagnostic WAV")?;
        let mut writer = hound::WavWriter::new(
            std::io::BufWriter::new(file),
            hound::WavSpec {
                channels: 1,
                sample_rate: 48_000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )?;
        for &sample in data.iter() {
            writer.write_sample(sample)?;
        }
        writer.finalize()?;
        println!("Synthetic capture saved to {}", path.display());
    }
    ensure!(
        transport_error.is_none(),
        "{}",
        transport_error.unwrap_or_default()
    );
    ensure!(
        data.len() >= 48_000 * seconds as usize,
        "Too little native capture audio: {} samples",
        data.len()
    );
    let steady = &data[48_000..48_000 * (seconds as usize - 1)];
    let rms = (steady.iter().map(|x| x * x).sum::<f32>() / steady.len() as f32).sqrt();
    let mut hz_min = usize::MAX;
    let mut hz_max = 0;
    for (index, window) in steady.as_chunks::<48_000>().0.iter().enumerate() {
        let window_rms =
            (window.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / window.len() as f64).sqrt();
        let hz = window
            .windows(2)
            .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
            .count();
        hz_min = hz_min.min(hz);
        hz_max = hz_max.max(hz);
        ensure!(
            (0.1..0.24).contains(&window_rms) && (425..455).contains(&hz),
            "Unexpected native waveform at second {}: rms={window_rms}, hz={hz}",
            index + 1
        );
    }
    let largest_step = steady
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0f32, f32::max);
    let tail = &data[data.len() - 4800..];
    println!("Steady capture: {} one-second windows, crossings={hz_min}..{hz_max}/s, max_step={largest_step:.6}.", seconds - 2);
    ensure!(
        largest_step < 0.08,
        "Native waveform has a discontinuity: max_step={largest_step}"
    );
    ensure!(
        tail.iter().all(|x| x.abs() < 0.0001),
        "Stopping the writer did not produce silence"
    );
    ensure!(
        after.read_samples.saturating_sub(before.read_samples) >= 48_000 * (seconds as u64 - 1),
        "Driver did not consume the PCM stream"
    );
    // Closing a writer must allow another connection without reinstalling the device.
    drop(driver);
    let reopened = Device::open(true)?;
    reopened.start()?;
    ensure!(
        reopened.status()?.queued_samples == 0,
        "Reopen retained old audio"
    );
    reopened.stop()?;
    let path = if encrypted {
        if transport == oddlymic_core::datagram::Transport::Opus {
            "authenticated Opus -> ordered decode/FEC/PLC -> adaptive buffer -> native PCM -> WASAPI capture"
        } else if transport == oddlymic_core::datagram::Transport::Udp {
            "authenticated UDP -> reorder -> adaptive buffer -> native PCM -> WASAPI capture"
        } else {
            "encrypted TCP -> adaptive buffer -> native PCM -> WASAPI capture"
        }
    } else {
        "native PCM -> WASAPI capture"
    };
    println!(
        "PASS: {path}, {hz_min}..{hz_max} crossings/s, RMS {rms:.4}; stop silence and writer reopen. Captured {} samples.",
        data.len()
    );
    Ok(())
}

struct TestNetwork {
    sender: oddlymic_core::sender::AudioSender,
    receiver: crate::receiver::Receiver,
    output: Output,
}

impl TestNetwork {
    fn start(transport: oddlymic_core::datagram::Transport) -> Result<Self> {
        use oddlymic_core::protocol::{generate_key, parse_key};
        let key = parse_key(&generate_key())?;
        let receiver = crate::receiver::Receiver::start_with_transport(
            "127.0.0.1:0".parse()?,
            key,
            None,
            transport,
        )?;
        let output = Output::start(receiver.buffer.clone())?;
        let sender = oddlymic_core::sender::AudioSender::start_with_transport(
            receiver.address,
            key,
            transport,
        )?;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !sender.status().connected && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        ensure!(
            sender.status().connected,
            "Encrypted loopback did not connect: {}",
            sender.status().message
        );
        Ok(Self {
            sender,
            receiver,
            output,
        })
    }
}

pub struct Output {
    pub error: Arc<Mutex<Option<String>>>,
    pub status: Arc<Mutex<PumpSnapshot>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Output {
    pub fn start(buffer: Arc<AudioPipe>) -> Result<Self> {
        let reader = buffer.reader()?;
        let device = Device::open(true)?;
        ensure!(
            device.status()?.online(),
            "OddlyMic audio device is stopped or suspended"
        );
        device.start()?;
        let status = Arc::new(Mutex::new(PumpSnapshot {
            device: device.status()?,
            ..Default::default()
        }));
        let error = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (stats, report, quit) = (status.clone(), error.clone(), stop.clone());
        let worker = thread::Builder::new()
            .name("oddlymic-driver".into())
            .spawn(move || {
                if let Err(e) = pump(device, reader, stats, quit) {
                    *report.lock().unwrap() = Some(format!("{e:#}"));
                }
            })?;
        Ok(Self {
            error,
            status,
            stop,
            worker: Some(worker),
        })
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn pump(
    mut device: Device,
    mut reader: PlaybackReader,
    status: Arc<Mutex<PumpSnapshot>>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    #[cfg(windows)]
    let _scheduling = oddlymic_core::scheduling::AudioThread::enter();
    let _timer = platform::TimerResolution::new();
    let mut feeder = feeder::Feeder::new(device.status()?, reader.generation());
    let mut previous = std::time::Instant::now();
    while !stop.load(Ordering::Acquire) {
        let now = std::time::Instant::now();
        let current = feeder.poll(&mut device, &mut reader, now.duration_since(previous))?;
        previous = now;
        // A UI/diagnostic reader must never hold up the audio feeder.
        if let Ok(mut published) = status.try_lock() {
            *published = current;
        }
        thread::sleep(Duration::from_millis(if current.device.capturing() {
            3
        } else {
            20
        }));
    }
    device.stop()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_incompatible_or_truncated_driver_capabilities() {
        assert_eq!(std::mem::size_of::<Status>(), 72);
        let good = Status {
            size: 72,
            version: 1,
            sample_rate: 48_000,
            channels: 1,
            bits_per_sample: 16,
            capacity_samples: 4800,
            ..Default::default()
        };
        assert!(good.validate().is_ok());
        assert!(Status { version: 2, ..good }.validate().is_err());
        assert!(Status { size: 64, ..good }.validate().is_err());
        assert!(Status {
            queued_samples: 4801,
            ..good
        }
        .validate()
        .is_err());
        assert!(Status {
            channels: 2,
            ..good
        }
        .validate()
        .is_err());
        // Check both languages' numeric ABI against the shared source of truth.
        let header = include_str!("../../../drivers/windows/Shared/oddlymic.h");
        for (name, value) in [
            ("QUERY", QUERY),
            ("START", START),
            ("STOP", STOP),
            ("RESET", RESET),
        ] {
            assert!(
                header.contains(&format!("0x{value:08x}u")),
                "{name} does not match C ABI"
            );
        }
    }
}
