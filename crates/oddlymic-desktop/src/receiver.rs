use crate::controls::{Controls, Processor};
#[path = "wav.rs"]
mod wav;
use crate::playback::AudioPipe;
use anyhow::{Context, Result};
use oddlymic_core::{
    datagram::{DatagramSession, Transport, DATAGRAM_BYTES, HEARTBEAT_TIMEOUT},
    opus_timeline::OpusTimeline,
    protocol::Session,
    tcp::{DeadlineIo, TcpCancellation, OPERATION_TIMEOUT},
    timeline::Timeline,
    PcmFrame,
};
use std::{
    net::{SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub struct Stats {
    pub connected: bool,
    pub peer: String,
    pub frames: u64,
    pub peak: f32,
    pub output_peak: f32,
    pub clipped_samples: u64,
    pub message: String,
    pub reordered: u64,
    pub lost: u64,
    pub late: u64,
    pub rejected: u64,
    pub resyncs: u64,
    pub fec: u64,
    pub plc: u64,
    pub decode_errors: u64,
}

pub struct Receiver {
    pub address: SocketAddr,
    pub buffer: Arc<AudioPipe>,
    pub stats: Arc<Mutex<Stats>>,
    controls: Arc<Controls>,
    stop: Arc<AtomicBool>,
    tcp: Arc<TcpCancellation>,
    worker: Option<JoinHandle<Result<()>>>,
    recording_error: wav::Failure,
}

impl Receiver {
    pub fn start_with_transport(
        address: SocketAddr,
        key: [u8; 32],
        wav: Option<&Path>,
        transport: Transport,
    ) -> Result<Self> {
        Self::start_controlled(address, key, wav, transport, 100, false)
    }

    pub fn start_controlled(
        address: SocketAddr,
        key: [u8; 32],
        wav: Option<&Path>,
        transport: Transport,
        gain: u16,
        muted: bool,
    ) -> Result<Self> {
        let controls = Arc::new(Controls::new(gain, muted)?);
        let listener = TcpListener::bind(address).context("Cannot listen on this address/port")?;
        let address = listener.local_addr()?;
        let udp = if transport.is_udp() {
            let socket = UdpSocket::bind(address).context("Cannot bind UDP audio port")?;
            socket.set_nonblocking(true)?;
            Some(socket)
        } else {
            None
        };
        listener.set_nonblocking(true)?;
        let recording_error = wav::Failure::default();
        let writer = wav
            .map(|path| wav::Recording::create(path, recording_error.clone()))
            .transpose()?;
        let buffer = Arc::new(AudioPipe::default());
        let stats = Arc::new(Mutex::new(Stats {
            message: format!("Listening on {}", listener.local_addr()?),
            ..Stats::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let tcp = Arc::new(TcpCancellation::default());
        let cancel = tcp.clone();
        let (b, s, quit) = (buffer.clone(), stats.clone(), stop.clone());
        let levels = controls.clone();
        let worker = thread::Builder::new()
            .name("oddlymic-receiver".into())
            .spawn(move || {
                #[cfg(windows)]
                let _scheduling = oddlymic_core::scheduling::AudioThread::enter();
                let mut writer = writer;
                while !quit.load(Ordering::Acquire) {
                    let (mut socket, peer) = match listener.accept() {
                        Ok(connection) => connection,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(25));
                            continue;
                        }
                        Err(error) => {
                            s.lock().unwrap().message = error.to_string();
                            return Err(error).context("Receiver stopped accepting connections");
                        }
                    };
                    let result = (|| -> Result<()> {
                        if let Some(udp) = udp.as_ref() {
                            return receive_udp(
                                socket,
                                udp,
                                &key,
                                &b,
                                &s,
                                &quit,
                                &mut writer,
                                &levels,
                                &cancel,
                                transport,
                            );
                        }
                        let mut io = DeadlineIo::new(&mut socket, &cancel, OPERATION_TIMEOUT)?;
                        let mut session = Session::handshake(&mut io, &key, false)?;
                        let mut processor = Processor::new(&levels);
                        b.clear();
                        {
                            let mut status = s.lock().unwrap();
                            status.connected = true;
                            status.peer = peer.to_string();
                            status.message = "Receiving encrypted audio".into();
                        }
                        while !quit.load(Ordering::Acquire) {
                            io.begin()?;
                            let mut frame = session.receive(&mut io)?;
                            let revision = levels.revision();
                            let meters = processor.process(&mut frame, &levels);
                            if let Some(file) = writer.as_mut() {
                                file.push(&frame);
                            }
                            b.push(&frame);
                            if levels.revision() != revision {
                                b.clear();
                            }
                            let mut status = s.lock().unwrap();
                            status.frames += 1;
                            status.peak = meters.input;
                            status.output_peak = meters.output;
                            status.clipped_samples += meters.clipped;
                        }
                        Ok(())
                    })();
                    b.clear();
                    let mut status = s.lock().unwrap();
                    status.connected = false;
                    status.peak = 0.0;
                    status.output_peak = 0.0;
                    status.message = match result {
                        Ok(()) => "Stopped".into(),
                        Err(error) => format!("Waiting for reconnect ({error})"),
                    };
                }
                drop(writer);
                Ok(())
            })?;
        Ok(Self {
            address,
            buffer,
            stats,
            controls,
            stop,
            tcp,
            worker: Some(worker),
            recording_error,
        })
    }

    pub fn set_gain(&self, percent: u16) -> Result<()> {
        let revision = self.controls.revision();
        self.controls.set_gain(percent)?;
        if self.controls.revision() != revision {
            self.buffer.clear();
        }
        Ok(())
    }

    pub fn set_muted(&self, muted: bool) {
        if self.controls.set_muted(muted) {
            self.buffer.clear();
        }
    }

    pub fn recording_error(&self) -> Option<&str> {
        self.recording_error.get().map(String::as_str)
    }

    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub fn stop(&mut self) -> Result<()> {
        self.stop.store(true, Ordering::Release);
        self.tcp.cancel();
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("Receiver thread panicked"))??;
        }
        if let Some(error) = self.recording_error() {
            anyhow::bail!("{error}");
        }
        Ok(())
    }
}

fn drain_udp(
    timeline: &mut Timeline,
    mut opus: Option<&mut OpusTimeline>,
    now: Instant,
    buffer: &AudioPipe,
    seen_resyncs: &mut u64,
    output: impl FnMut(PcmFrame),
) -> Result<()> {
    let mut flush = |resyncs| {
        if *seen_resyncs != resyncs {
            buffer.clear();
            *seen_resyncs = resyncs;
        }
    };
    // Ingress may have already crossed a cutover. Flush before publishing any
    // new audio. A drain-time expiry starts prefill and emits nothing, so its
    // reset must also reach the backend even if no more datagrams arrive.
    flush(
        opus.as_ref()
            .map_or(timeline.stats.resyncs, |o| o.stats.resyncs),
    );
    if let Some(o) = opus.as_mut() {
        o.drain(now, output)?;
    } else {
        timeline.drain(now, output);
    }
    flush(
        opus.as_ref()
            .map_or(timeline.stats.resyncs, |o| o.stats.resyncs),
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn receive_udp(
    socket: TcpStream,
    udp: &UdpSocket,
    key: &[u8; 32],
    buffer: &AudioPipe,
    stats: &Mutex<Stats>,
    stop: &AtomicBool,
    writer: &mut Option<wav::Recording>,
    controls: &Controls,
    cancellation: &TcpCancellation,
    transport: Transport,
) -> Result<()> {
    let mut session = DatagramSession::handshake_mode(
        socket,
        udp.local_addr()?.port(),
        key,
        false,
        transport,
        cancellation,
    )?;
    buffer.clear();
    {
        let mut status = stats.lock().unwrap();
        status.connected = true;
        status.peer = session.peer().to_string();
        status.message = "Authenticated; waiting for UDP audio".into();
    }
    let mut timeline = Timeline::default();
    let mut opus = (transport == Transport::Opus)
        .then(OpusTimeline::new)
        .transpose()?;
    let mut last_media = Instant::now();
    let mut wire = [0; DATAGRAM_BYTES + 1];
    let base = stats.lock().unwrap().clone();
    let mut seen_resyncs = 0;
    let mut processor = Processor::new(controls);
    while !stop.load(Ordering::Acquire) {
        session.poll()?;
        // Cap ingress work so shutdown, heartbeats and playout cannot be starved.
        for _ in 0..32 {
            let (n, peer) = match udp.recv_from(&mut wire) {
                Ok(value) => value,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                // Windows may report an oversized UDP packet as WSAEMSGSIZE.
                Err(e) if e.raw_os_error() == Some(10040) => {
                    stats.lock().unwrap().rejected += 1;
                    continue;
                }
                Err(e) => return Err(e).context("UDP receive failed"),
            };
            if peer != session.peer() {
                stats.lock().unwrap().rejected += 1;
                continue;
            }
            let accepted = if let Some(opus) = opus.as_mut() {
                session
                    .decode_opus(&wire[..n])
                    .and_then(|frame| opus.push(frame, Instant::now()))
            } else {
                session
                    .decode(&wire[..n])
                    .map(|frame| timeline.push(frame, Instant::now()))
            };
            match accepted {
                Ok(()) => {
                    last_media = Instant::now();
                    let mut status = stats.lock().unwrap();
                    status.frames += if transport == Transport::Opus { 2 } else { 1 };
                    status.message = format!("Receiving authenticated {} audio", transport.code());
                }
                Err(_) => stats.lock().unwrap().rejected += 1,
            }
        }
        let output = |mut frame| {
            let revision = controls.revision();
            let meters = processor.process(&mut frame, controls);
            if let Some(file) = writer.as_mut() {
                file.push(&frame);
            }
            buffer.push(&frame);
            if controls.revision() != revision {
                buffer.clear();
            }
            let mut state = stats.lock().unwrap();
            state.peak = meters.input;
            state.output_peak = meters.output;
            state.clipped_samples += meters.clipped;
        };
        drain_udp(
            &mut timeline,
            opus.as_mut(),
            Instant::now(),
            buffer,
            &mut seen_resyncs,
            output,
        )?;
        {
            let mut status = stats.lock().unwrap();
            if let Some(opus) = opus.as_ref() {
                status.reordered = base.reordered + opus.stats.reordered;
                status.late = base.late + opus.stats.late;
                status.lost = base.lost + opus.stats.lost;
                status.resyncs = base.resyncs + opus.stats.resyncs;
                status.fec = base.fec + opus.stats.fec;
                status.plc = base.plc + opus.stats.plc;
                status.decode_errors = base.decode_errors + opus.stats.decode_errors;
            } else {
                status.reordered = base.reordered + timeline.stats.reordered;
                status.late = base.late + timeline.stats.late;
                status.lost = base.lost + timeline.stats.lost;
                status.resyncs = base.resyncs + timeline.stats.resyncs;
            }
        }
        anyhow::ensure!(
            last_media.elapsed() < HEARTBEAT_TIMEOUT,
            "UDP audio timed out; check firewall and sender"
        );
        thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

impl Drop for Receiver {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oddlymic_core::{sender::AudioSender, FRAME_SAMPLES};

    fn wait_for(mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(Instant::now() < deadline, "receiver did not make progress");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn idle_udp_expiry_invalidates_private_playback_once_without_more_datagrams() {
        use oddlymic_core::{codec::PacketEncoder, datagram::MediaFrame};
        for compressed in [false, true] {
            let pipe = Arc::new(AudioPipe::default());
            let mut reader = pipe.reader().unwrap();
            for _ in 0..3 {
                pipe.push(&[1111; FRAME_SAMPLES]);
            }
            let mut block = [0; FRAME_SAMPLES];
            reader.fill(&mut block, 1, |s| s);
            assert_eq!(block, [1111; FRAME_SAMPLES]);
            let generation = reader.generation();
            let mut raw = Timeline::default();
            let mut opus = compressed.then(|| OpusTimeline::new().unwrap());
            let now = Instant::now();
            let frame = |capture_sample| MediaFrame {
                capture_sample,
                pcm: [1234; FRAME_SAMPLES],
            };
            if let Some(timeline) = opus.as_mut() {
                let mut encoder = PacketEncoder::new().unwrap();
                encoder.push(frame(0), 0, false).unwrap();
                let packet = encoder
                    .push(frame(FRAME_SAMPLES as u64), 0, false)
                    .unwrap()
                    .unwrap();
                timeline.push(packet, now).unwrap();
            } else {
                raw.push(frame(0), now);
            }
            let mut seen = 0;
            for delay in [100, 200] {
                drain_udp(
                    &mut raw,
                    opus.as_mut(),
                    now + Duration::from_millis(delay),
                    &pipe,
                    &mut seen,
                    |_| panic!("expired media reached playback or WAV"),
                )
                .unwrap();
                reader.fill(&mut block, 1, |s| s);
                assert_eq!(block, [0; FRAME_SAMPLES]);
                assert_eq!(reader.generation(), generation + 1);
                assert_eq!(seen, 1);
            }
            for _ in 0..3 {
                pipe.push(&[2222; FRAME_SAMPLES]);
            }
            reader.fill(&mut block, 1, |s| s);
            assert_eq!(block, [2222; FRAME_SAMPLES]);
        }
    }

    #[test]
    fn discovery_follows_a_changed_audio_port_and_preserves_sender_mute() {
        use oddlymic_core::{discovery::DiscoveryServer, sender::SenderConfig};
        for transport in [Transport::Tcp, Transport::Udp, Transport::Opus] {
            let key = [81; 32];
            let mut first = Receiver::start_with_transport(
                "127.0.0.1:0".parse().unwrap(),
                key,
                None,
                transport,
            )
            .unwrap();
            let mut first_reader = first.buffer.reader().unwrap();
            let discovery = DiscoveryServer::start(
                "127.0.0.1:0".parse().unwrap(),
                first.address.port(),
                transport,
                key,
            )
            .unwrap();
            let discovery_address = discovery.address();
            let mut sender = AudioSender::start_config(
                SenderConfig {
                    address: Some(first.address),
                    transport,
                    discovery: Some(discovery_address),
                    muted: true,
                },
                key,
            )
            .unwrap();
            let mut output = [0i16; FRAME_SAMPLES];
            wait_for(|| {
                sender.submit([1234; FRAME_SAMPLES]);
                first_reader.fill(&mut output, 1, |s| s);
                assert!(output.iter().all(|&s| s == 0));
                first.stats.lock().unwrap().frames >= 12
            });

            // A receiver restart may get a different port. Discovery must refresh
            // the explicit/previous fallback instead of retrying it forever.
            let mut second = Receiver::start_with_transport(
                "127.0.0.1:0".parse().unwrap(),
                key,
                None,
                transport,
            )
            .unwrap();
            assert_ne!(first.address.port(), second.address.port());
            let mut second_reader = second.buffer.reader().unwrap();
            first.stop().unwrap();
            drop(discovery);
            let _discovery =
                DiscoveryServer::start(discovery_address, second.address.port(), transport, key)
                    .unwrap();
            wait_for(|| {
                sender.submit([1234; FRAME_SAMPLES]);
                first_reader.fill(&mut output, 1, |s| s);
                assert!(
                    output.iter().all(|&s| s == 0),
                    "Old receiver retained audio"
                );
                second_reader.fill(&mut output, 1, |s| s);
                assert!(
                    output.iter().all(|&s| s == 0),
                    "Mute lost on discovered reconnect"
                );
                second.stats.lock().unwrap().frames >= 12
            });
            assert!(sender.status().muted && sender.status().reconnects >= 1);
            let mut heard = false;
            sender.set_muted(false);
            wait_for(|| {
                sender.submit([4321; FRAME_SAMPLES]);
                second_reader.fill(&mut output, 1, |s| s);
                heard |= output.iter().any(|&s| s != 0);
                heard
            });
            sender.stop();
            second.stop().unwrap();
            second_reader.fill(&mut output, 1, |s| s);
            assert!(output.iter().all(|&s| s == 0));
            assert_eq!(second.stats.lock().unwrap().decode_errors, 0);
        }
    }

    #[test]
    fn stop_interrupts_an_authenticated_peer_with_an_incomplete_audio_record() {
        use std::io::Write;
        let key = [73; 32];
        let mut receiver = Receiver::start_with_transport(
            "127.0.0.1:0".parse().unwrap(),
            key,
            None,
            Transport::Tcp,
        )
        .unwrap();
        let mut socket = TcpStream::connect(receiver.address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let _session = Session::handshake(&mut socket, &key, true).unwrap();
        wait_for(|| receiver.stats.lock().unwrap().connected);
        // Only the first length byte arrives. The receiver cannot finish read_exact.
        socket.write_all(&[3]).unwrap();
        thread::sleep(Duration::from_millis(50));
        let started = Instant::now();
        receiver.stop().unwrap();
        assert!(
            started.elapsed() < Duration::from_millis(750),
            "Receiver stop waited for a read timeout"
        );
        assert!(!receiver.stats.lock().unwrap().connected);
    }

    fn roundtrip(transport: Transport) {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "oddlymic-{transport:?}-{}-{unique}.wav",
            std::process::id()
        ));
        let key = [57; 32];
        let mut receiver = Receiver::start_with_transport(
            "127.0.0.1:0".parse().unwrap(),
            key,
            Some(&path),
            transport,
        )
        .unwrap();
        let mut reader = receiver.buffer.reader().unwrap();
        let mut sender =
            AudioSender::start_with_transport(receiver.address, key, transport).unwrap();
        wait_for(|| sender.status().connected);
        let mut expected = Vec::new();
        let mut actual = Vec::new();
        for batch in 0..2 {
            // Stay within the sender's three-frame queue and consume each prefill
            // promptly: collecting all six before reading can expire live audio.
            for index in batch * 3..(batch + 1) * 3 {
                let frame: PcmFrame =
                    std::array::from_fn(|i| (index * FRAME_SAMPLES + i + 1) as i16);
                expected.extend(frame);
                sender.submit(frame);
            }
            wait_for(|| receiver.buffer.snapshot().queued_samples == 3 * FRAME_SAMPLES);
            let mut block = [0; 3 * FRAME_SAMPLES];
            reader.fill(&mut block, 1, |s| s);
            actual.extend(block);
        }
        assert_eq!(actual, expected, "audio handoff changed PCM");
        assert_eq!(sender.status().frames_sent, 6);
        assert_eq!(sender.status().dropped_frames, 0);
        let status = receiver.stats.lock().unwrap().clone();
        assert_eq!(
            (status.lost, status.late, status.rejected, status.resyncs),
            (0, 0, 0, 0)
        );
        sender.stop();
        receiver.stop().unwrap();
        let mut wav = hound::WavReader::open(&path).unwrap();
        assert_eq!(wav.spec().sample_rate, 48_000);
        assert_eq!(wav.spec().channels, 1);
        assert_eq!(wav.spec().bits_per_sample, 16);
        assert_eq!(
            wav.samples::<i16>()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap(),
            expected,
            "saved PCM differs from captured frames"
        );
        drop(wav);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn tcp_sender_reaches_playback_and_wav_without_audio_hardware() {
        roundtrip(Transport::Tcp);
    }

    #[test]
    fn udp_sender_reaches_playback_and_wav_without_audio_hardware() {
        roundtrip(Transport::Udp);
    }

    #[test]
    fn opus_reordering_reaches_playback_and_wav_and_controls_apply_after_decode() {
        use oddlymic_core::codec::{self, PacketEncoder, OPUS_SAMPLES};
        use oddlymic_core::datagram::MediaFrame;
        let path = std::env::temp_dir().join(format!("oddlymic-opus-{}.wav", std::process::id()));
        let key = [62; 32];
        let mut receiver = Receiver::start_with_transport(
            "127.0.0.1:0".parse().unwrap(),
            key,
            Some(&path),
            Transport::Opus,
        )
        .unwrap();
        let mut reader = receiver.buffer.reader().unwrap();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut session = DatagramSession::handshake_mode(
            TcpStream::connect(receiver.address).unwrap(),
            udp.local_addr().unwrap().port(),
            &key,
            true,
            Transport::Opus,
            &TcpCancellation::default(),
        )
        .unwrap();
        udp.connect(session.peer()).unwrap();
        let mut encoder = PacketEncoder::new().unwrap();
        let mut decoder = codec::decoder().unwrap();
        let mut expected = Vec::new();
        let mut wires = Vec::new();
        for index in 0..8 {
            let frame = MediaFrame {
                capture_sample: index * FRAME_SAMPLES as u64,
                pcm: std::array::from_fn(|i| {
                    (((index as usize * FRAME_SAMPLES + i) as f32 * 440.0 * std::f32::consts::TAU
                        / 48_000.0)
                        .sin()
                        * 8000.0) as i16
                }),
            };
            if let Some(packet) = encoder.push(frame, 0, false).unwrap() {
                let mut pcm = [0; OPUS_SAMPLES];
                decoder.decode(&packet.data, &mut pcm, false).unwrap();
                expected.extend(pcm);
                wires.push(session.encode_opus(&packet).unwrap());
            }
        }
        let mut forged = wires[0].clone();
        *forged.last_mut().unwrap() ^= 1;
        udp.send(&forged).unwrap();
        for index in [1, 0, 3, 2] {
            udp.send(&wires[index]).unwrap();
        }
        udp.send(&wires[0]).unwrap();
        wait_for(|| receiver.buffer.snapshot().queued_samples == expected.len());
        let mut actual = vec![0; expected.len()];
        reader.fill(&mut actual, 1, |s| s);
        assert_eq!(
            actual, expected,
            "ordered Opus PCM must reach the real playback handoff"
        );
        let status = receiver.stats.lock().unwrap().clone();
        assert_eq!(
            (
                status.frames,
                status.reordered,
                status.lost,
                status.rejected,
                status.decode_errors
            ),
            (8, 2, 0, 2, 0)
        );
        receiver.set_gain(200).unwrap();
        receiver.set_muted(true);
        for index in 8..12 {
            if let Some(packet) = encoder
                .push(
                    MediaFrame {
                        capture_sample: index * FRAME_SAMPLES as u64,
                        pcm: [1000; FRAME_SAMPLES],
                    },
                    0,
                    false,
                )
                .unwrap()
            {
                udp.send(&session.encode_opus(&packet).unwrap()).unwrap();
            }
        }
        wait_for(|| receiver.buffer.snapshot().queued_samples == 4 * FRAME_SAMPLES);
        let mut muted = [1; 4 * FRAME_SAMPLES];
        reader.fill(&mut muted, 1, |s| s);
        assert!(muted.iter().all(|s| *s == 0));
        expected.extend(muted);
        receiver.stop().unwrap();
        let mut wav = hound::WavReader::open(&path).unwrap();
        assert_eq!(
            wav.samples::<i16>()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap(),
            expected
        );
        drop(wav);
        std::fs::remove_file(path).unwrap();
    }

    fn udp_resync_roundtrip(transport: Transport) {
        use oddlymic_core::codec::{self, PacketEncoder, OPUS_SAMPLES};
        use oddlymic_core::datagram::MediaFrame;
        const ANCHOR: usize = 16;
        let blocks = if transport == Transport::Opus { 2 } else { 1 };
        let samples = blocks * FRAME_SAMPLES;
        let path = std::env::temp_dir().join(format!(
            "oddlymic-resync-{transport:?}-{}.wav",
            std::process::id()
        ));
        let key = [94; 32];
        let mut receiver = Receiver::start_with_transport(
            "127.0.0.1:0".parse().unwrap(),
            key,
            Some(&path),
            transport,
        )
        .unwrap();
        let mut reader = receiver.buffer.reader().unwrap();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut session = DatagramSession::handshake_mode(
            TcpStream::connect(receiver.address).unwrap(),
            udp.local_addr().unwrap().port(),
            &key,
            true,
            transport,
            &TcpCancellation::default(),
        )
        .unwrap();
        udp.connect(session.peer()).unwrap();
        let mut encoder = PacketEncoder::new().unwrap();
        let mut decoder = codec::decoder().unwrap();
        let mut wires = Vec::new();
        let mut before = Vec::new();
        let mut after = Vec::new();
        for index in 0..(ANCHOR + 3) * blocks {
            let frame = MediaFrame {
                capture_sample: (index * FRAME_SAMPLES) as u64,
                pcm: std::array::from_fn(|i| {
                    let t = (index * FRAME_SAMPLES + i) as f64 / 48_000.0;
                    ((t * 170.0 * std::f64::consts::TAU).sin() * 9000.0) as i16
                }),
            };
            let (wire, decoded) = if transport == Transport::Opus {
                let Some(packet) = encoder.push(frame, 0, false).unwrap() else {
                    continue;
                };
                if wires.len() == ANCHOR {
                    decoder.reset_state().unwrap();
                }
                let mut pcm = [0; OPUS_SAMPLES];
                decoder.decode(&packet.data, &mut pcm, false).unwrap();
                (session.encode_opus(&packet).unwrap(), pcm.to_vec())
            } else {
                (
                    session
                        .encode(frame.capture_sample, &frame.pcm)
                        .unwrap()
                        .to_vec(),
                    frame.pcm.to_vec(),
                )
            };
            if wires.len() < 4 {
                before.extend_from_slice(&decoded);
            } else if wires.len() >= ANCHOR {
                after.extend_from_slice(&decoded);
            }
            wires.push(wire);
        }
        for wire in &wires[..4] {
            udp.send(wire).unwrap();
        }
        wait_for(|| receiver.buffer.snapshot().queued_samples == before.len());
        let mut partial = [0; FRAME_SAMPLES];
        reader.fill(&mut partial, 1, |s| s);
        assert_eq!(partial, before[..FRAME_SAMPLES]);

        // Keep old speech in the reader's private buffer. A gap, a late packet
        // just before the cutover, and reordered new packets arrive together.
        for index in [ANCHOR, ANCHOR - 1, ANCHOR + 2, ANCHOR + 1] {
            udp.send(&wires[index]).unwrap();
        }
        wait_for(|| receiver.stats.lock().unwrap().frames == (8 * blocks) as u64);
        wait_for(|| {
            reader.fill::<i16>(&mut [], 1, |s| s);
            receiver.buffer.snapshot().queued_samples >= 3 * samples
        });
        assert_eq!(receiver.buffer.snapshot().queued_samples, after.len());
        let mut actual = vec![0; after.len()];
        reader.fill(&mut actual, 1, |s| s);
        assert_eq!(
            actual, after,
            "resync leaked stale or skipped current audio"
        );
        wait_for(|| receiver.stats.lock().unwrap().late == 1);
        let status = receiver.stats.lock().unwrap().clone();
        assert_eq!(
            (
                status.resyncs,
                status.lost,
                status.reordered,
                status.rejected,
                status.decode_errors
            ),
            (1, 12, 1, 0, 0)
        );
        receiver.stop().unwrap();
        let mut wav = hound::WavReader::open(&path).unwrap();
        before.extend(after);
        assert_eq!(
            wav.samples::<i16>()
                .collect::<std::result::Result<Vec<_>, _>>()
                .unwrap(),
            before,
            "saved audio must contain the original output followed by the new cutover"
        );
        drop(wav);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn opus_resync_flushes_unplayed_audio_and_preserves_current_playback_and_wav() {
        udp_resync_roundtrip(Transport::Opus);
    }

    #[test]
    fn pcm_resync_flushes_unplayed_audio_and_preserves_current_playback_and_wav() {
        udp_resync_roundtrip(Transport::Udp);
    }

    fn receiver_controls_roundtrip(transport: Transport) {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "oddlymic-controls-{transport:?}-{}-{unique}.wav",
            std::process::id()
        ));
        let key = [82; 32];
        let mut receiver = Receiver::start_controlled(
            "127.0.0.1:0".parse().unwrap(),
            key,
            Some(&path),
            transport,
            200,
            true,
        )
        .unwrap();
        let mut reader = receiver.buffer.reader().unwrap();
        let mut sender =
            AudioSender::start_with_transport(receiver.address, key, transport).unwrap();
        wait_for(|| sender.status().connected);
        let send_batch = |count: usize, value: i16| {
            let base = receiver.stats.lock().unwrap().frames;
            // The sender holds three frames. Waiting for an acknowledgement
            // after every frame can age the first one past the playback limit
            // on coarse timers. Only wait when we need another queue slot.
            for i in 0..count {
                if i >= 3 {
                    wait_for(|| sender.status().frames_sent >= base + (i - 2) as u64);
                }
                sender.submit([value; FRAME_SAMPLES]);
            }
            wait_for(|| {
                receiver.stats.lock().unwrap().frames == base + count as u64
                    && receiver.buffer.snapshot().queued_samples == count * FRAME_SAMPLES
            });
            assert_eq!(sender.status().dropped_frames, 0);
        };
        let take = |reader: &mut crate::playback::PlaybackReader, count: usize| {
            let mut samples = vec![0; count * FRAME_SAMPLES];
            reader.fill(&mut samples, 1, |s| s);
            assert_eq!(receiver.buffer.snapshot().dropped, 0, "expired test audio");
            samples
        };
        let mut expected_wav = Vec::new();
        send_batch(3, 1234);
        let samples = take(&mut reader, 3);
        assert!(
            samples.iter().all(|s| *s == 0),
            "initial PC mute must affect playback"
        );
        expected_wav.extend(samples);
        assert!(receiver.stats.lock().unwrap().peak > 0.0);
        assert_eq!(receiver.stats.lock().unwrap().output_peak, 0.0);

        receiver.set_muted(false);
        reader.fill(&mut [], 1, |s| s);
        send_batch(4, 1234);
        let samples = take(&mut reader, 4);
        assert!(samples[..FRAME_SAMPLES]
            .windows(2)
            .all(|pair| pair[0] <= pair[1]));
        assert!(
            samples[FRAME_SAMPLES..].iter().all(|s| *s == 2468),
            "200% gain must reach playback"
        );
        expected_wav.extend(samples);

        receiver.set_gain(300).unwrap();
        send_batch(3, 20000);
        let samples = take(&mut reader, 3);
        assert!(
            samples.iter().all(|s| *s == i16::MAX),
            "gain must saturate, never wrap"
        );
        expected_wav.extend(samples);
        assert_eq!(
            receiver.stats.lock().unwrap().clipped_samples,
            3 * FRAME_SAMPLES as u64
        );

        // Keep pre-mute audio queued to ensure a live mute invalidates it.
        send_batch(3, 1234);
        expected_wav.extend(vec![3702; 3 * FRAME_SAMPLES]);
        receiver.set_muted(true);
        assert!(take(&mut reader, 1).iter().all(|s| *s == 0));
        send_batch(3, 1234);
        let samples = take(&mut reader, 3);
        assert!(samples.iter().all(|s| *s == 0));
        expected_wav.extend(samples);

        receiver.set_gain(0).unwrap();
        receiver.set_muted(false);
        reader.fill(&mut [], 1, |s| s);
        send_batch(3, 1234);
        let samples = take(&mut reader, 3);
        assert!(
            samples.iter().all(|s| *s == 0),
            "zero gain must remain silent after unmute"
        );
        expected_wav.extend(samples);
        assert!(receiver.set_gain(301).is_err());

        receiver.set_gain(100).unwrap();
        reader.fill(&mut [], 1, |s| s);
        send_batch(4, 1234);
        let samples = take(&mut reader, 4);
        assert!(samples[FRAME_SAMPLES..].iter().all(|s| *s == 1234));
        expected_wav.extend(samples);
        assert_eq!(receiver.stats.lock().unwrap().lost, 0);
        sender.stop();
        receiver.stop().unwrap();
        let actual = hound::WavReader::open(&path)
            .unwrap()
            .samples::<i16>()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            actual, expected_wav,
            "explicit WAV recording must use the processed PCM"
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn tcp_pc_gain_live_mute_and_wav_use_processed_audio() {
        receiver_controls_roundtrip(Transport::Tcp);
    }

    #[test]
    fn udp_pc_gain_live_mute_and_wav_use_processed_audio() {
        receiver_controls_roundtrip(Transport::Udp);
    }

    fn discovery_and_mute(transport: Transport) {
        use oddlymic_core::{discovery::DiscoveryServer, sender::SenderConfig};
        let key = [39; 32];
        let mut first =
            Receiver::start_with_transport("127.0.0.1:0".parse().unwrap(), key, None, transport)
                .unwrap();
        let discovery = DiscoveryServer::start(
            "127.0.0.1:0".parse().unwrap(),
            first.address.port(),
            transport,
            key,
        )
        .unwrap();
        let discovery_address = discovery.address();
        let mut sender = AudioSender::start_config(
            SenderConfig {
                address: None,
                transport,
                discovery: Some(discovery_address),
                muted: true,
            },
            key,
        )
        .unwrap();
        let feed_until = |ready: &mut dyn FnMut() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(12);
            while !ready() {
                assert!(
                    Instant::now() < deadline,
                    "feature roundtrip timed out: {}",
                    sender.status().message
                );
                sender.submit([4321; FRAME_SAMPLES]);
                thread::sleep(Duration::from_millis(10));
            }
        };
        feed_until(&mut || {
            let s = first.stats.lock().unwrap();
            s.connected && s.frames >= 4
        });
        assert_eq!(
            first.stats.lock().unwrap().peak,
            0.0,
            "initial mute must apply before the first packet"
        );
        sender.set_muted(false);
        feed_until(&mut || first.stats.lock().unwrap().peak > 0.1);
        sender.set_muted(true);
        let baseline = first.stats.lock().unwrap().frames;
        feed_until(&mut || {
            let s = first.stats.lock().unwrap();
            s.frames > baseline + 4 && s.peak == 0.0
        });

        // Simulate DHCP/service relocation: same pairing and discovery port, new audio address.
        // Both receivers are alive briefly to guarantee different ephemeral audio ports.
        let mut second =
            Receiver::start_with_transport("127.0.0.1:0".parse().unwrap(), key, None, transport)
                .unwrap();
        assert_ne!(first.address, second.address);
        first.stop().unwrap();
        drop(discovery);
        let _relocated =
            DiscoveryServer::start(discovery_address, second.address.port(), transport, key)
                .unwrap();
        feed_until(&mut || {
            let s = second.stats.lock().unwrap();
            s.connected && s.frames >= 4
        });
        assert!(sender.status().muted);
        assert_eq!(
            second.stats.lock().unwrap().peak,
            0.0,
            "reconnection must preserve mute"
        );
        sender.set_muted(false);
        feed_until(&mut || second.stats.lock().unwrap().peak > 0.1);
        assert!(sender.status().reconnects >= 1);
        sender.stop();
        second.stop().unwrap();
    }

    #[test]
    fn tcp_discovery_relocation_and_mute_work_through_real_receiver() {
        discovery_and_mute(Transport::Tcp);
    }

    #[test]
    fn udp_discovery_relocation_and_mute_work_through_real_receiver() {
        discovery_and_mute(Transport::Udp);
    }

    #[test]
    fn udp_receiver_rejects_tampering_and_replay_before_audio_handoff() {
        let key = [61; 32];
        let mut receiver = Receiver::start_with_transport(
            "127.0.0.1:0".parse().unwrap(),
            key,
            None,
            Transport::Udp,
        )
        .unwrap();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let tcp = TcpStream::connect(receiver.address).unwrap();
        let mut session =
            DatagramSession::handshake(tcp, udp.local_addr().unwrap().port(), &key, true).unwrap();
        udp.connect(session.peer()).unwrap();
        let first = session.encode(0, &[111; FRAME_SAMPLES]).unwrap();
        let mut tampered = first;
        *tampered.last_mut().unwrap() ^= 1;
        udp.send(&tampered).unwrap();
        udp.send(&first).unwrap();
        udp.send(&first).unwrap();
        for index in 1..3 {
            udp.send(
                &session
                    .encode(index * FRAME_SAMPLES as u64, &[111; FRAME_SAMPLES])
                    .unwrap(),
            )
            .unwrap();
        }
        wait_for(|| {
            let status = receiver.stats.lock().unwrap();
            status.frames == 3 && status.rejected == 2
        });
        wait_for(|| receiver.buffer.snapshot().queued_samples == 3 * FRAME_SAMPLES);
        assert_eq!(receiver.stats.lock().unwrap().lost, 0);
        receiver.stop().unwrap();
    }
}
