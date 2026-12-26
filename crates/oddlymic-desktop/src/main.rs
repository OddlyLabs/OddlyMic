mod audio;
mod controls;
mod driver;
mod gui;
mod output;
mod playback;
mod receiver;
mod settings_file;
mod usb;

use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
use oddlymic_core::{
    datagram::Transport,
    discovery::{self, DiscoveryServer},
    pairing::Invitation,
    protocol::{generate_key, parse_key},
    sender::AudioSender,
    FRAME_SAMPLES, SAMPLE_RATE,
};
use std::{
    net::SocketAddr,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Parser)]
#[command(version, about = "OddlyMic: encrypted Android microphone for Windows")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Launch the desktop window (also the default).
    Gui {
        #[arg(long)]
        auto_start: bool,
    },
    /// Create a 256-bit pairing secret. Protect the output file.
    Keygen {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// List Windows playback endpoints, including virtual cable inputs.
    Devices,
    /// Export a pairing invitation. This output contains the secret; transfer it privately.
    PairingCode {
        #[arg(long)]
        key_file: PathBuf,
        #[arg(long)]
        host: Option<std::net::IpAddr>,
        #[arg(long, default_value_t = 48763)]
        port: u16,
        #[arg(long)]
        udp: bool,
        /// Use protocol v3 Opus voice audio with loss recovery. Both ends must select it.
        #[arg(long, conflicts_with = "udp")]
        opus: bool,
    },
    /// Find a paired IPv4 receiver without opening any microphone.
    Discover {
        #[arg(long)]
        key_file: PathBuf,
        #[arg(long)]
        udp: bool,
        /// Use protocol v3 Opus voice audio with loss recovery. Both ends must select it.
        #[arg(long, conflicts_with = "udp")]
        opus: bool,
    },
    /// Read native driver capabilities and queue counters without taking the writer slot.
    DriverStatus,
    /// Send a local synthetic tone and verify the native microphone capture and stop silence.
    DriverSelfTest {
        /// Duration of synthetic audio; checks each interior second, up to five minutes.
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(4..=300))]
        seconds: u32,
        /// Exercise the production encrypted sender, receiver and playback buffer over loopback.
        #[arg(long)]
        encrypted: bool,
        /// Use authenticated UDP media with the encrypted loopback test.
        #[arg(long, requires = "encrypted")]
        udp: bool,
        /// Use protocol v3 Opus voice audio with loss recovery. Both ends must select it.
        #[arg(long, conflicts_with = "udp", requires = "encrypted")]
        opus: bool,
        /// Optionally save only this test's synthetic capture to a WAV for diagnosis.
        #[arg(long)]
        diagnostic_wav: Option<PathBuf>,
    },
    /// Receive audio. Choose a virtual cable input to expose it as a microphone.
    Receive {
        #[arg(long, default_value = "0.0.0.0:48763")]
        bind: SocketAddr,
        #[arg(long)]
        key_file: PathBuf,
        #[arg(long)]
        device: Option<String>,
        #[arg(long, conflicts_with = "device")]
        native_driver: bool,
        /// Use protocol v2: authenticated UDP audio plus TCP control on the same port.
        #[arg(long)]
        udp: bool,
        /// Use protocol v3 Opus voice audio with loss recovery. Both ends must select it.
        #[arg(long, conflicts_with = "udp")]
        opus: bool,
        /// Answer authenticated LAN discovery on UDP port 48764 while receiving.
        #[arg(long)]
        discoverable: bool,
        /// Receiver gain affects both microphone output and an explicit WAV recording.
        #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u16).range(0..=300))]
        gain: u16,
        /// Start with silent output, including any WAV recording.
        #[arg(long)]
        muted: bool,
        /// Maintain ADB reverse for this specific phone while receiving TCP audio.
        #[arg(long, conflicts_with_all = ["udp", "opus", "discoverable"])]
        usb_serial: Option<String>,
        /// Path to adb.exe (otherwise use Android SDK configuration or PATH).
        #[arg(long, requires = "usb_serial")]
        adb: Option<PathBuf>,
        #[arg(long)]
        wav: Option<PathBuf>,
        #[arg(long, default_value_t = 0)]
        seconds: u64,
    },
    /// Send a 440 Hz test tone through the same encrypted transport as Android.
    TestTone {
        #[arg(long)]
        udp: bool,
        /// Use protocol v3 Opus voice audio with loss recovery. Both ends must select it.
        #[arg(long, conflicts_with = "udp")]
        opus: bool,
        #[arg(long, default_value = "127.0.0.1:48763")]
        host: SocketAddr,
        #[arg(long)]
        key_file: PathBuf,
        #[arg(long, default_value_t = 5)]
        seconds: u64,
    },
}

fn main() -> Result<()> {
    match Cli::parse()
        .command
        .unwrap_or(Command::Gui { auto_start: false })
    {
        Command::Gui { auto_start } => gui::run(auto_start),
        Command::Keygen { out } => {
            let key = generate_key();
            if let Some(path) = out {
                use std::io::Write;
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .context("Refusing to replace an existing key file")?;
                writeln!(file, "{key}")?;
                println!("Created {}", path.display());
            } else {
                println!("{key}");
            }
            Ok(())
        }
        Command::Devices => {
            if let Ok(device) = driver::Device::open(false) {
                println!("OddlyMic native driver: {:?}", device.status()?);
            }
            for device in audio::devices()? {
                println!("{device}");
            }
            Ok(())
        }
        Command::PairingCode {
            key_file,
            host,
            port,
            udp,
            opus,
        } => {
            ensure!(port != 0, "Port must be 1..65535");
            if let Some(ip) = host {
                oddlymic_core::pairing::validate_host(ip)?;
            }
            println!(
                "{}",
                Invitation {
                    host,
                    port,
                    transport: Transport::from_flags(udp, opus),
                    key: read_key(key_file)?
                }
                .encode()
            );
            Ok(())
        }
        Command::Discover {
            key_file,
            udp,
            opus,
        } => {
            let result = discovery::discover(
                discovery::broadcast_target(),
                &read_key(key_file)?,
                Transport::from_flags(udp, opus),
                Duration::from_secs(3),
                &AtomicBool::new(false),
            )?;
            let address = result.context(
                "Paired PC not found; check transport, receiver and UDP discovery firewall rule",
            )?;
            println!("Paired receiver: {address}");
            Ok(())
        }
        Command::DriverStatus => {
            println!("{:#?}", driver::Device::open(false)?.status()?);
            Ok(())
        }
        Command::DriverSelfTest {
            seconds,
            encrypted,
            udp,
            opus,
            diagnostic_wav,
        } => driver::self_test(
            seconds,
            encrypted,
            Transport::from_flags(udp, opus),
            diagnostic_wav.as_deref(),
        ),
        Command::Receive {
            bind,
            key_file,
            device,
            native_driver,
            udp,
            opus,
            discoverable,
            gain,
            muted,
            usb_serial,
            adb,
            wav,
            seconds,
        } => {
            ensure!(
                device.is_some() || wav.is_some() || native_driver,
                "Choose --device, --native-driver, or --wav"
            );
            let key = read_key(key_file)?;
            if let Some(serial) = &usb_serial {
                ensure!(!serial.is_empty(), "Choose a nonempty USB serial");
                ensure!(
                    bind.is_ipv4() && (bind.ip().is_loopback() || bind.ip().is_unspecified()),
                    "USB requires an IPv4 loopback or wildcard listen address"
                );
            }
            let mut receiver = receiver::Receiver::start_controlled(
                bind,
                key,
                wav.as_deref(),
                Transport::from_flags(udp, opus),
                gain,
                muted,
            )?;
            let _usb = usb_serial
                .map(|serial| {
                    usb::Manager::start(
                        adb.unwrap_or_else(|| usb::adb_path("")),
                        serial,
                        receiver.address.port(),
                    )
                })
                .transpose()?;
            let _discovery = if discoverable {
                Some(DiscoveryServer::start(
                    std::net::SocketAddr::new(bind.ip(), discovery::PORT),
                    receiver.address.port(),
                    Transport::from_flags(udp, opus),
                    key,
                )?)
            } else {
                None
            };
            let output_config = if native_driver {
                Some((output::Backend::NativeDriver, String::new()))
            } else {
                device.map(|name| (output::Backend::VirtualCable, name))
            };
            let mut output = None;
            let mut last_audio_retry = Instant::now() - Duration::from_secs(2);
            let mut recording_failure_reported = false;
            let stop = Arc::new(AtomicBool::new(false));
            let signal = stop.clone();
            ctrlc::set_handler(move || signal.store(true, Ordering::Release))?;
            println!("Listening on {}. Gain={gain}% muted={muted}. Ctrl+C stops and finalizes the WAV file.", receiver.address);
            let start = Instant::now();
            while !stop.load(Ordering::Acquire)
                && (seconds == 0 || start.elapsed().as_secs() < seconds)
            {
                if let Some((backend, name)) = &output_config {
                    if last_audio_retry.elapsed() >= Duration::from_secs(2) {
                        last_audio_retry = Instant::now();
                        match output::recover(&mut output, *backend, name, receiver.buffer.clone()) {
                            Ok(true) => println!("Audio output connected"),
                            Ok(false) => {},
                            Err(error) => eprintln!("Audio device unavailable; receiving continues, retrying: {error:#}"),
                        }
                    }
                }
                thread::sleep(Duration::from_secs(1));
                if receiver.finished() {
                    break;
                }
                if let Some(error) = receiver.recording_error() {
                    if output_config.is_none() {
                        break;
                    }
                    if !recording_failure_reported {
                        eprintln!("{error}. Live playback continues without recording.");
                        recording_failure_reported = true;
                    }
                }
                let status = receiver.stats.lock().unwrap().clone();
                let buffer = receiver.buffer.snapshot();
                println!(
                    "{} | frames={} peak={:.2} output_peak={:.2} clipped_samples={} queue_ms={:.1} drift_ppm={:.1} underruns={} dropped_samples={} silence_samples={}",
                    status.message, status.frames, status.peak, status.output_peak, status.clipped_samples, buffer.queued_samples as f64 / 48.0,
                    buffer.drift_ppm, buffer.underruns, buffer.dropped, buffer.silence_samples
                );
                if let Some(usb) = &_usb {
                    println!("{}", usb.status.lock().unwrap().message);
                }
                if udp || opus {
                    println!(
                        "UDP packets: reordered={} late={} lost={} rejected={} resyncs={} fec={} plc={} decode_errors={}",
                        status.reordered, status.late, status.lost, status.rejected, status.resyncs, status.fec, status.plc, status.decode_errors
                    );
                }
            }
            receiver.stop()
        }
        Command::TestTone {
            udp,
            opus,
            host,
            key_file,
            seconds,
        } => {
            let mut sender = AudioSender::start_with_transport(
                host,
                read_key(key_file)?,
                Transport::from_flags(udp, opus),
            )?;
            let deadline = Instant::now() + Duration::from_secs(8);
            while !sender.status().connected && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
            ensure!(sender.status().connected, "{}", sender.status().message);
            let start = Instant::now();
            for index in 0..seconds * 100 {
                sender.submit(std::array::from_fn(|i| {
                    let phase =
                        (index as usize * FRAME_SAMPLES + i) as f32 * 440.0 * std::f32::consts::TAU
                            / SAMPLE_RATE as f32;
                    (phase.sin() * 8000.0) as i16
                }));
                let next = start + Duration::from_millis((index + 1) * 10);
                if next > Instant::now() {
                    thread::sleep(next - Instant::now());
                }
            }
            thread::sleep(Duration::from_millis(100));
            println!("Sent {} frames", sender.status().frames_sent);
            sender.stop();
            Ok(())
        }
    }
}

fn read_key(path: PathBuf) -> Result<[u8; 32]> {
    parse_key(&std::fs::read_to_string(path)?)
}
