use crate::{
    codec::PacketEncoder,
    datagram::{DatagramSession, MediaFrame, Transport, HEARTBEAT_TIMEOUT},
    protocol::Session,
    send_expired,
    tcp::{DeadlineIo, TcpCancellation, OPERATION_TIMEOUT},
    PcmFrame, FRAME_SAMPLES,
};
use anyhow::{ensure, Result};
use std::{
    collections::VecDeque,
    io::ErrorKind,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub struct SenderStatus {
    pub connected: bool,
    pub frames_sent: u64,
    pub dropped_frames: u64,
    pub reconnects: u64,
    pub message: String,
    pub muted: bool,
}

pub struct SenderConfig {
    pub address: Option<SocketAddr>,
    pub transport: Transport,
    pub discovery: Option<SocketAddr>,
    pub muted: bool,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    tcp: TcpCancellation,
    muted: AtomicBool,
    revision: AtomicU64,
    queue: Mutex<VecDeque<QueuedFrame>>,
    captured: AtomicU64,
    wake: Condvar,
    status: Mutex<SenderStatus>,
}

struct QueuedFrame {
    frame: MediaFrame,
    submitted: Instant,
    revision: u64,
    muted: bool,
}

impl Shared {
    fn can_send(&self, revision: u64, submitted: Instant, now: Instant, frames: u64) -> bool {
        if revision != self.revision.load(Ordering::Acquire) || send_expired(submitted, now) {
            self.status.lock().unwrap().dropped_frames += frames;
            return false;
        }
        true
    }

    fn can_send_datagram(
        &self,
        revision: u64,
        oldest: Instant,
        now: Instant,
        encoder: Option<&mut PacketEncoder>,
    ) -> bool {
        let frames = if encoder.is_some() { 2 } else { 1 };
        if self.can_send(revision, oldest, now, frames) {
            return true;
        }
        if let Some(encoder) = encoder {
            encoder.invalidate_history();
        }
        false
    }
}

pub struct AudioSender {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl AudioSender {
    pub fn start(address: SocketAddr, key: [u8; 32]) -> Result<Self> {
        Self::start_with_transport(address, key, Transport::Tcp)
    }

    pub fn start_with_transport(
        address: SocketAddr,
        key: [u8; 32],
        transport: Transport,
    ) -> Result<Self> {
        Self::start_config(
            SenderConfig {
                address: Some(address),
                transport,
                discovery: None,
                muted: false,
            },
            key,
        )
    }

    pub fn start_config(config: SenderConfig, key: [u8; 32]) -> Result<Self> {
        Self::start_config_with_revision(config, key, 0)
    }

    pub fn start_config_with_revision(
        config: SenderConfig,
        key: [u8; 32],
        initial_revision: u64,
    ) -> Result<Self> {
        ensure!(
            config.address.is_some() || config.discovery.is_some(),
            "Enter a PC address or enable LAN discovery"
        );
        if let Some(address) = config.address {
            crate::pairing::validate_host(address.ip())?;
            ensure!(address.port() != 0, "Port must be 1..65535");
        }
        let shared = Arc::new(Shared {
            muted: AtomicBool::new(config.muted),
            revision: AtomicU64::new(initial_revision),
            ..Shared::default()
        });
        let data = shared.clone();
        let worker = thread::Builder::new()
            .name("oddlymic-network".into())
            .spawn(move || run(data, config, key))?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    fn enqueue(
        &self,
        queue: &mut VecDeque<QueuedFrame>,
        mut frame: PcmFrame,
        submitted: Instant,
        revision: u64,
    ) -> bool {
        let muted = self.shared.muted.load(Ordering::Acquire);
        if muted {
            frame.fill(0);
        }
        // The lock serializes capture positions. Time waiting for it still ages the frame.
        let capture_sample = self.shared.captured.load(Ordering::Relaxed);
        let Some(next_sample) = capture_sample.checked_add(FRAME_SAMPLES as u64) else {
            self.shared.stop.store(true, Ordering::Release);
            return false;
        };
        self.shared.captured.store(next_sample, Ordering::Relaxed);
        if queue.len() == 3 {
            queue.pop_front();
            self.shared.status.lock().unwrap().dropped_frames += 1;
        }
        queue.push_back(QueuedFrame {
            frame: MediaFrame {
                capture_sample,
                pcm: frame,
            },
            submitted,
            revision,
            muted,
        });
        self.shared.wake.notify_one();
        true
    }

    pub fn submit(&self, frame: PcmFrame) {
        let submitted = Instant::now();
        let mut queue = self.shared.queue.lock().unwrap();
        let revision = self.shared.revision.load(Ordering::Acquire);
        self.enqueue(&mut queue, frame, submitted, revision);
    }

    pub fn submit_revision(&self, frame: PcmFrame, expected_revision: u64) -> bool {
        let submitted = Instant::now();
        let mut queue = self.shared.queue.lock().unwrap();
        let current = self.shared.revision.load(Ordering::Acquire);
        if expected_revision != current {
            self.shared.status.lock().unwrap().dropped_frames += 1;
            return false;
        }
        self.enqueue(&mut queue, frame, submitted, current)
    }

    pub fn status(&self) -> SenderStatus {
        let mut status = self.shared.status.lock().unwrap().clone();
        status.muted = self.shared.muted.load(Ordering::Acquire);
        status
    }
    pub fn set_muted(&self, muted: bool) {
        let mut queue = self.shared.queue.lock().unwrap();
        if self.shared.muted.load(Ordering::Acquire) != muted {
            self.shared.muted.store(muted, Ordering::Release);
            let next = self.shared.revision.load(Ordering::Acquire).wrapping_add(1);
            self.shared.revision.store(next, Ordering::Release);
            queue.clear();
        }
    }
    pub fn set_muted_revision(&self, muted: bool, revision: u64) -> bool {
        let mut queue = self.shared.queue.lock().unwrap();
        if revision <= self.shared.revision.load(Ordering::Acquire) {
            return false;
        }
        // Publish muted before revision so lock-free workers observing the new
        // revision always see the corresponding mute state.
        self.shared.muted.store(muted, Ordering::Release);
        self.shared.revision.store(revision, Ordering::Release);
        queue.clear();
        true
    }
    pub fn stop(&mut self) {
        // Serialize stop intent with reconnect accounting. A worker that has
        // already recorded a transport failure may finish that update first,
        // but a stop that wins this lock must not be counted as a retry.
        {
            let _status = self.shared.status.lock().unwrap();
            self.shared.stop.store(true, Ordering::Release);
        }
        self.shared.tcp.cancel();
        self.shared.wake.notify_all();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for AudioSender {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(shared: Arc<Shared>, config: SenderConfig, key: [u8; 32]) {
    #[cfg(windows)]
    let _scheduling = crate::scheduling::AudioThread::enter();
    let mut backoff = 250u64;
    let mut fallback = config.address;
    let mut first = true;
    while !shared.stop.load(Ordering::Acquire) {
        let started = Instant::now();
        let result = (|| -> Result<()> {
            if let Some(target) = config.discovery.filter(|_| !first || fallback.is_none()) {
                shared.status.lock().unwrap().message =
                    "Searching for paired PC on the local network".into();
                match crate::discovery::discover(target, &key, config.transport, Duration::from_millis(1100), &shared.stop) {
                    Ok(Some(address)) => fallback = Some(address),
                    Ok(None) => ensure!(fallback.is_some(), "Paired PC not found; start its receiver and allow UDP discovery port 48764"),
                    Err(error) if fallback.is_none() => return Err(error),
                    Err(_) => {} // Explicit or last authenticated address remains a usable fallback.
                }
            }
            if shared.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            let address = fallback.ok_or_else(|| anyhow::anyhow!("No PC address available"))?;
            shared.status.lock().unwrap().message = format!("Connecting to {address}");
            connection(&shared, address, &key, config.transport)
        })();
        first = false;
        {
            let mut status = shared.status.lock().unwrap();
            // Check under the same lock used by stop() to publish its intent,
            // so cancellation-induced I/O errors cannot race into retry stats.
            if shared.stop.load(Ordering::Acquire) {
                break;
            }
            status.connected = false;
            if let Err(error) = result {
                status.reconnects += 1;
                status.message = format!("Retrying: {error}");
            }
        }
        shared.queue.lock().unwrap().clear();
        if started.elapsed() > Duration::from_secs(5) {
            backoff = 250;
        }
        let until = Instant::now() + Duration::from_millis(backoff + rand::random::<u8>() as u64);
        while Instant::now() < until && !shared.stop.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(25));
        }
        backoff = (backoff * 2).min(5000);
    }
    let mut status = shared.status.lock().unwrap();
    status.connected = false;
    status.message = "Stopped".into();
}

fn connection(
    shared: &Shared,
    address: SocketAddr,
    key: &[u8; 32],
    transport: Transport,
) -> Result<()> {
    let mut socket = TcpStream::connect_timeout(&address, OPERATION_TIMEOUT)?;
    if transport.is_udp() {
        return udp_connection(shared, socket, key, transport);
    }
    let mut io = DeadlineIo::new(&mut socket, &shared.tcp, OPERATION_TIMEOUT)?;
    let mut session = Session::handshake(&mut io, key, true)?;
    shared.queue.lock().unwrap().clear();
    {
        let mut status = shared.status.lock().unwrap();
        status.connected = true;
        status.message = format!("Streaming to {address}");
    }
    while !shared.stop.load(Ordering::Acquire) {
        let frame = {
            let queue = shared.queue.lock().unwrap();
            let (mut queue, _) = shared
                .wake
                .wait_timeout_while(queue, Duration::from_millis(100), |q| {
                    q.is_empty() && !shared.stop.load(Ordering::Acquire)
                })
                .unwrap();
            queue.pop_front()
        };
        if let Some(queued) = frame {
            let mut frame = queued.frame;
            if shared.muted.load(Ordering::Acquire) {
                frame.pcm.fill(0);
            }
            io.begin()?;
            // Drop before encryption so TCP record sequencing and Noise stay intact.
            if !shared.can_send(queued.revision, queued.submitted, Instant::now(), 1) {
                continue;
            }
            session.send(&mut io, &frame.pcm)?;
            shared.status.lock().unwrap().frames_sent += 1;
        }
    }
    Ok(())
}

fn udp_connection(
    shared: &Shared,
    socket: TcpStream,
    key: &[u8; 32],
    transport: Transport,
) -> Result<()> {
    let wildcard = match socket.local_addr()?.ip() {
        IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
    };
    let udp = UdpSocket::bind(SocketAddr::new(wildcard, 0))?;
    let mut session = DatagramSession::handshake_mode(
        socket,
        udp.local_addr()?.port(),
        key,
        true,
        transport,
        &shared.tcp,
    )?;
    udp.connect(session.peer())?;
    udp.set_nonblocking(true)?;
    shared.queue.lock().unwrap().clear();
    {
        let mut status = shared.status.lock().unwrap();
        status.connected = true;
        status.message = format!("Authenticated UDP to {}", session.peer());
    }
    let mut last_feedback = Instant::now();
    let mut peer_received = 0;
    let mut started_sending = false;
    let mut encoder = (transport == Transport::Opus)
        .then(PacketEncoder::new)
        .transpose()?;
    while !shared.stop.load(Ordering::Acquire) {
        session.poll()?;
        if session.peer_received() != peer_received {
            peer_received = session.peer_received();
            last_feedback = Instant::now();
            shared.status.lock().unwrap().message =
                format!("Streaming {} to {}", transport.code(), session.peer());
        }
        ensure!(!started_sending || last_feedback.elapsed() < HEARTBEAT_TIMEOUT,
            "UDP audio is not reaching the PC; check its UDP firewall rule and matching transport setting");
        let frame = {
            let queue = shared.queue.lock().unwrap();
            let (mut queue, _) = shared
                .wake
                .wait_timeout_while(queue, Duration::from_millis(5), |q| {
                    q.is_empty() && !shared.stop.load(Ordering::Acquire)
                })
                .unwrap();
            queue.pop_front()
        };
        if let Some(queued) = frame {
            let now = Instant::now();
            if !shared.can_send(queued.revision, queued.submitted, now, 1) {
                continue;
            }
            let mut frame = queued.frame;
            if shared.muted.load(Ordering::Acquire) {
                frame.pcm.fill(0);
            }
            let (wire, frames, oldest) = if let Some(encoder) = encoder.as_mut() {
                let previous = encoder.discarded;
                let packet = encoder.push_submitted(
                    frame,
                    queued.revision,
                    queued.muted,
                    queued.submitted,
                    now,
                )?;
                if encoder.discarded != previous {
                    shared.status.lock().unwrap().dropped_frames += encoder.discarded - previous;
                }
                let Some((packet, oldest)) = packet else {
                    continue;
                };
                (session.encode_opus(&packet)?, 2, oldest)
            } else {
                (
                    session.encode(frame.capture_sample, &frame.pcm)?.to_vec(),
                    1,
                    queued.submitted,
                )
            };
            // Encoding can cross the deadline of either half. The encrypted
            // datagram's nonce is spent even when the packet is discarded.
            if !shared.can_send_datagram(queued.revision, oldest, Instant::now(), encoder.as_mut())
            {
                continue;
            }
            if !started_sending {
                started_sending = true;
                last_feedback = Instant::now();
            }
            match udp.send(&wire) {
                Ok(n) => {
                    ensure!(n == wire.len(), "Partial UDP send");
                    shared.status.lock().unwrap().frames_sent += frames;
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    shared.status.lock().unwrap().dropped_frames += frames;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn connect_worker(sender: &mut AudioSender, transport: Transport) -> TcpStream {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let config = SenderConfig {
            address: Some(listener.local_addr().unwrap()),
            transport,
            discovery: None,
            muted: sender.status().muted,
        };
        let data = sender.shared.clone();
        sender.worker = Some(thread::spawn(move || run(data, config, [83; 32])));
        let until = Instant::now() + Duration::from_secs(5);
        let socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    assert!(Instant::now() < until, "TCP sender did not connect");
                    thread::sleep(Duration::from_millis(2));
                }
                Err(error) => panic!("TCP accept failed: {error}"),
            }
        };
        // The Windows peer can inherit nonblocking mode from the listener.
        // This test uses blocking Session I/O directly, without DeadlineIo.
        socket.set_nonblocking(false).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        socket
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        socket
    }

    fn wait_for_connection(sender: &AudioSender) {
        let until = Instant::now() + Duration::from_secs(5);
        while !sender.status().connected {
            assert!(Instant::now() < until, "Sender did not authenticate");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn held_frame_after_mute_change(initial_muted: bool, transitions: &[bool], stale: bool) {
        let shared = Arc::new(Shared {
            muted: AtomicBool::new(initial_muted),
            ..Shared::default()
        });
        let mut sender = AudioSender {
            shared: shared.clone(),
            worker: None,
        };
        sender.submit([1111; FRAME_SAMPLES]);
        // Hold a real submitted frame outside the queue while the normal mute
        // API runs. Restoring it after authentication deterministically presents
        // that old generation to the production TCP send branch; this models
        // a worker paused between dequeue and its mute check, not OS scheduling.
        let mut held = shared.queue.lock().unwrap().pop_front().unwrap();
        for &muted in transitions {
            sender.set_muted(muted);
        }
        let current_mute = shared.muted.load(Ordering::Acquire);
        assert_eq!(
            held.revision != shared.revision.load(Ordering::Acquire),
            stale
        );
        let mut socket = connect_worker(&mut sender, Transport::Tcp);
        let mut session = Session::handshake(&mut socket, &[83; 32], false).unwrap();
        wait_for_connection(&sender);
        let until = Instant::now() + Duration::from_secs(5);
        // Exclude handshake time so this test isolates the mute generation.
        held.submitted = Instant::now();
        shared.queue.lock().unwrap().push_back(held);
        sender.submit([2222; FRAME_SAMPLES]);
        let first = session.receive(&mut socket).unwrap();
        let expected = if current_mute {
            0
        } else if stale {
            2222
        } else {
            1111
        };
        let mut second = None;
        if !stale {
            second = Some(session.receive(&mut socket).unwrap());
        }
        let expected_sent = if stale { 1 } else { 2 };
        while sender.status().frames_sent < expected_sent {
            assert!(
                Instant::now() < until,
                "TCP sender did not publish its statistics"
            );
            thread::sleep(Duration::from_millis(2));
        }
        sender.stop();
        assert_eq!(
            first, [expected; FRAME_SAMPLES],
            "Old mute generation reached TCP peer"
        );
        if let Some(second) = second {
            assert_eq!(second, [if current_mute { 0 } else { 2222 }; FRAME_SAMPLES]);
        }
        assert_eq!(sender.status().dropped_frames, u64::from(stale));
        assert_eq!(sender.status().frames_sent, expected_sent);
    }

    #[test]
    fn tcp_discards_held_speech_after_a_mute_unmute_cycle() {
        held_frame_after_mute_change(false, &[true, false], true);
    }

    #[test]
    fn tcp_discards_held_silence_after_unmute() {
        held_frame_after_mute_change(true, &[false], true);
    }

    #[test]
    fn tcp_keeps_current_frames_when_mute_value_does_not_change() {
        held_frame_after_mute_change(false, &[false, false], false);
        held_frame_after_mute_change(true, &[true, true], false);
    }

    fn paused_sender(transport: Transport) {
        let mut sender = AudioSender {
            shared: Arc::default(),
            worker: None,
        };
        sender.submit([1111; FRAME_SAMPLES]);
        let held = sender.shared.queue.lock().unwrap().pop_front().unwrap();
        let mut socket = connect_worker(&mut sender, transport);
        let resume = |sender: &AudioSender| {
            wait_for_connection(sender);
            // The worker cannot dequeue until this lock is released. Keep the
            // actual submitted frame, even though authentication clears the queue.
            {
                let mut queue = sender.shared.queue.lock().unwrap();
                queue.push_back(held);
                thread::sleep(Duration::from_millis(160));
            }
            sender.submit([2222; FRAME_SAMPLES]);
            if transport == Transport::Opus {
                sender.submit([3333; FRAME_SAMPLES]);
            }
        };
        let expected = if transport == Transport::Opus { 2 } else { 1 };
        if transport == Transport::Tcp {
            let mut peer = Session::handshake(&mut socket, &[83; 32], false).unwrap();
            resume(&sender);
            let pcm = peer.receive(&mut socket).unwrap();
            assert_eq!(pcm[0], 2222, "Expired PCM reached TCP");
            assert_eq!(pcm, [2222; FRAME_SAMPLES]);
        } else {
            let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
            udp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut peer = DatagramSession::handshake_mode(
                socket,
                udp.local_addr().unwrap().port(),
                &[83; 32],
                false,
                transport,
                &TcpCancellation::default(),
            )
            .unwrap();
            resume(&sender);
            let mut wire = [0; crate::datagram::DATAGRAM_BYTES];
            let (size, source) = udp.recv_from(&mut wire).unwrap();
            assert_eq!(source, peer.peer());
            if transport == Transport::Opus {
                let packet = peer.decode_opus(&wire[..size]).unwrap();
                assert_eq!(
                    packet.capture_sample, FRAME_SAMPLES as u64,
                    "Expired Opus half"
                );
                assert_eq!(packet.epoch, packet.capture_sample);
            } else {
                let frame = peer.decode(&wire[..size]).unwrap();
                assert_eq!(
                    frame.capture_sample, FRAME_SAMPLES as u64,
                    "Expired UDP PCM"
                );
                assert_eq!(frame.pcm, [2222; FRAME_SAMPLES]);
            }
        }
        // The peer can finish reading just before the worker publishes the
        // successful send counter. Wait for that observable result before stop.
        let expected_sent = if transport == Transport::Opus { 2 } else { 1 };
        let until = Instant::now() + Duration::from_secs(5);
        while sender.status().frames_sent < expected_sent {
            assert!(
                Instant::now() < until,
                "Sender did not publish successful frame statistics"
            );
            thread::sleep(Duration::from_millis(2));
        }
        sender.stop();
        let status = sender.status();
        assert_eq!(status.frames_sent, expected);
        assert_eq!(status.dropped_frames, 1);
        assert_eq!(status.reconnects, 0);
    }

    #[test]
    fn tcp_expires_paused_queue_before_encryption() {
        paused_sender(Transport::Tcp);
    }

    #[test]
    fn udp_expires_paused_queue_without_renumbering_capture() {
        paused_sender(Transport::Udp);
    }

    #[test]
    fn opus_expires_paused_queue_before_assembling_a_packet() {
        paused_sender(Transport::Opus);
    }

    #[test]
    fn a_frame_expiring_during_a_mute_change_is_counted_once() {
        let shared = Shared::default();
        let start = Instant::now();
        let early = start + Duration::from_millis(99);
        let deadline = start + Duration::from_millis(100);
        assert!(shared.can_send(0, start, early, 1));
        assert!(!shared.can_send(0, start, deadline, 1));
        assert!(shared.can_send_datagram(0, start, early, None));
        assert!(!shared.can_send_datagram(0, start, deadline, None));
        shared.revision.store(1, Ordering::Release);
        assert!(!shared.can_send(0, start, deadline, 1));
        assert_eq!(shared.status.lock().unwrap().dropped_frames, 3);
    }

    #[test]
    fn opus_expiring_during_encoding_discards_both_blocks_and_resets_history() {
        let shared = Shared::default();
        let mut encoder = PacketEncoder::new().unwrap();
        let start = Instant::now();
        let first = start + Duration::from_millis(80);
        let second = start + Duration::from_millis(99);
        let deadline = start + Duration::from_millis(100);
        let input = |i: u64| MediaFrame {
            capture_sample: i * FRAME_SAMPLES as u64,
            pcm: [1111 + i as i16; FRAME_SAMPLES],
        };
        assert!(encoder
            .push_submitted(input(0), 0, false, start, first)
            .unwrap()
            .is_none());
        let (_, oldest) = encoder
            .push_submitted(input(1), 0, false, second, second)
            .unwrap()
            .unwrap();
        assert_eq!(oldest, start);
        assert!(!shared.can_send_datagram(0, oldest, deadline, Some(&mut encoder)));
        assert!(encoder
            .push_submitted(input(2), 0, false, deadline, deadline)
            .unwrap()
            .is_none());
        let (fresh, oldest) = encoder
            .push_submitted(input(3), 0, false, deadline, deadline)
            .unwrap()
            .unwrap();
        assert!(shared.can_send_datagram(0, oldest, deadline, Some(&mut encoder)));
        assert_eq!(fresh.epoch, 2 * FRAME_SAMPLES as u64);
        assert_eq!(fresh.capture_sample, fresh.epoch);
        assert_eq!(encoder.discarded, 0);
        assert_eq!(shared.status.lock().unwrap().dropped_frames, 2);
    }

    #[test]
    fn start_config_with_revision_aligns_initial_revision() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut sender = AudioSender::start_config_with_revision(
            SenderConfig {
                address: Some(listener.local_addr().unwrap()),
                transport: Transport::Tcp,
                discovery: None,
                muted: false,
            },
            [77; 32],
            5,
        )
        .unwrap();
        assert!(!sender.submit_revision([1111; FRAME_SAMPLES], 0));
        assert!(!sender.submit_revision([1111; FRAME_SAMPLES], 4));
        assert_eq!(sender.shared.captured.load(Ordering::Relaxed), 0);
        assert_eq!(sender.status().dropped_frames, 2);
        assert!(sender.submit_revision([2222; FRAME_SAMPLES], 5));
        assert_eq!(
            sender.shared.captured.load(Ordering::Relaxed),
            FRAME_SAMPLES as u64
        );
        assert!(sender.set_muted_revision(true, 6));
        assert!(!sender.submit_revision([3333; FRAME_SAMPLES], 5));
        assert!(sender.submit_revision([3333; FRAME_SAMPLES], 6));
        sender.stop();
    }

    #[test]
    fn set_muted_revision_is_monotonic_and_clears_queue_with_same_bool() {
        let shared = Arc::new(Shared {
            muted: AtomicBool::new(false),
            revision: AtomicU64::new(3),
            ..Shared::default()
        });
        let sender = AudioSender {
            shared: shared.clone(),
            worker: None,
        };
        assert!(sender.submit_revision([1111; FRAME_SAMPLES], 3));
        // Stale or equal revisions must be ignored without clearing the queue.
        assert!(!sender.set_muted_revision(true, 2));
        assert!(!sender.set_muted_revision(true, 3));
        assert!(!sender.status().muted);
        assert_eq!(shared.queue.lock().unwrap().len(), 1);
        // Full mute/unmute cycle advances revision even when muted stays false.
        assert!(sender.set_muted_revision(false, 5));
        assert!(!sender.status().muted);
        assert_eq!(shared.revision.load(Ordering::Acquire), 5);
        assert!(shared.queue.lock().unwrap().is_empty());
        // Delayed older update cannot revert a newer mute state.
        assert!(sender.set_muted_revision(true, 6));
        assert!(!sender.set_muted_revision(false, 4));
        assert!(sender.status().muted);
        assert_eq!(shared.revision.load(Ordering::Acquire), 6);
    }

    fn revision_barrier_blocks_stale_submission(transport: Transport) {
        let shared = Arc::new(Shared {
            muted: AtomicBool::new(false),
            revision: AtomicU64::new(5),
            ..Shared::default()
        });
        let mut sender = AudioSender {
            shared: shared.clone(),
            worker: None,
        };
        let mut socket = connect_worker(&mut sender, transport);
        let submit_after_handshake = |sender: &AudioSender| {
            wait_for_connection(sender);
            assert!(sender.set_muted_revision(true, 6));
            // Stale unmuted frame captured under rev 5 arrives after rev 6 mute.
            assert!(!sender.submit_revision([1111; FRAME_SAMPLES], 5));
            assert_eq!(sender.shared.captured.load(Ordering::Relaxed), 0);
            // Current rev 6 frames are accepted and zeroed while muted.
            assert!(sender.submit_revision([2222; FRAME_SAMPLES], 6));
            if transport == Transport::Opus {
                assert!(sender.submit_revision([2222; FRAME_SAMPLES], 6));
            }
        };
        if transport == Transport::Tcp {
            let mut peer = Session::handshake(&mut socket, &[83; 32], false).unwrap();
            submit_after_handshake(&sender);
            let pcm = peer.receive(&mut socket).unwrap();
            assert_eq!(pcm, [0; FRAME_SAMPLES], "Stale rev 5 audio leaked on TCP");
        } else {
            let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
            udp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut peer = DatagramSession::handshake_mode(
                socket,
                udp.local_addr().unwrap().port(),
                &[83; 32],
                false,
                transport,
                &TcpCancellation::default(),
            )
            .unwrap();
            submit_after_handshake(&sender);
            let mut wire = [0; crate::datagram::DATAGRAM_BYTES];
            let (size, source) = udp.recv_from(&mut wire).unwrap();
            assert_eq!(source, peer.peer());
            if transport == Transport::Opus {
                let packet = peer.decode_opus(&wire[..size]).unwrap();
                assert!(packet.muted);
                assert_eq!(packet.capture_sample, 0);
                assert_eq!(packet.epoch, 0);
            } else {
                let frame = peer.decode(&wire[..size]).unwrap();
                assert_eq!(frame.capture_sample, 0);
                assert_eq!(frame.pcm, [0; FRAME_SAMPLES]);
            }
        }
        sender.stop();
        let status = sender.status();
        assert_eq!(status.dropped_frames, 1);
        assert_eq!(
            status.frames_sent,
            if transport == Transport::Opus { 2 } else { 1 }
        );
        assert_eq!(status.reconnects, 0);
    }

    #[test]
    fn tcp_revision_barrier_blocks_stale_unmuted_submission() {
        revision_barrier_blocks_stale_submission(Transport::Tcp);
    }

    #[test]
    fn udp_revision_barrier_blocks_stale_unmuted_submission() {
        revision_barrier_blocks_stale_submission(Transport::Udp);
    }

    #[test]
    fn opus_revision_barrier_blocks_stale_unmuted_submission() {
        revision_barrier_blocks_stale_submission(Transport::Opus);
    }

    #[test]
    fn direct_unmute_rejects_stale_muted_frames_and_opens_fresh_opus_epoch() {
        let shared = Arc::new(Shared {
            muted: AtomicBool::new(true),
            revision: AtomicU64::new(5),
            ..Shared::default()
        });
        let mut sender = AudioSender {
            shared: shared.clone(),
            worker: None,
        };
        let socket = connect_worker(&mut sender, Transport::Opus);
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        udp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut peer = DatagramSession::handshake_mode(
            socket,
            udp.local_addr().unwrap().port(),
            &[83; 32],
            false,
            Transport::Opus,
            &TcpCancellation::default(),
        )
        .unwrap();
        wait_for_connection(&sender);
        // Emit one muted Opus packet at rev 5 (samples 0..960).
        assert!(sender.submit_revision([1111; FRAME_SAMPLES], 5));
        assert!(sender.submit_revision([1111; FRAME_SAMPLES], 5));
        let mut wire = [0; crate::datagram::DATAGRAM_BYTES];
        let (size, _) = udp.recv_from(&mut wire).unwrap();
        let muted_packet = peer.decode_opus(&wire[..size]).unwrap();
        assert!(muted_packet.muted);
        assert_eq!(muted_packet.epoch, 0);
        // Direct unmute to rev 6 before CaptureLoop flushes; stale rev 5 frame must be dropped.
        assert!(sender.set_muted_revision(false, 6));
        assert!(!sender.submit_revision([4444; FRAME_SAMPLES], 5));
        // Fresh post-flush rev 6 frames start cleanly at sample 960 with a new epoch.
        let voice: PcmFrame = std::array::from_fn(|i| ((i as f32 * 0.1).sin() * 9000.0) as i16);
        assert!(sender.submit_revision(voice, 6));
        assert!(sender.submit_revision(voice, 6));
        let (size, _) = udp.recv_from(&mut wire).unwrap();
        let live_packet = peer.decode_opus(&wire[..size]).unwrap();
        assert!(!live_packet.muted);
        assert_eq!(live_packet.capture_sample, 2 * FRAME_SAMPLES as u64);
        assert_eq!(live_packet.epoch, live_packet.capture_sample);
        sender.stop();
        assert_eq!(sender.status().dropped_frames, 1);
        assert_eq!(sender.status().frames_sent, 4);
    }
}
