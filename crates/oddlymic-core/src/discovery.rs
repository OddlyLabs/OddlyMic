//! IPv4 LAN discovery of a receiver already holding the same random pairing secret.
//! No secret or machine name is broadcast. Discovery never replaces the Noise handshake.
use crate::datagram::Transport;
use anyhow::{ensure, Context, Result};
use blake2::{digest::Mac, Blake2sMac256};
use std::{
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const PORT: u16 = 48764;
const BYTES: usize = 64;
const QUERY: &[u8; 8] = b"OMDISC01";
const REPLY: &[u8; 8] = b"OMREPL01";

pub fn broadcast_target() -> SocketAddr {
    (Ipv4Addr::BROADCAST, PORT).into()
}

fn mac(key: &[u8; 32]) -> Blake2sMac256 {
    let mut derive = Blake2sMac256::new_from_slice(key).expect("32-byte key");
    derive.update(b"OddlyMic/discovery/key/v1");
    Blake2sMac256::new_from_slice(&derive.finalize().into_bytes()).expect("32-byte derived key")
}

fn sign(wire: &mut [u8; BYTES], key: &[u8; 32]) {
    let mut auth = mac(key);
    auth.update(&wire[..32]);
    wire[32..].copy_from_slice(&auth.finalize().into_bytes());
}

fn authenticated(wire: &[u8], key: &[u8; 32]) -> bool {
    if wire.len() != BYTES {
        return false;
    }
    let mut auth = mac(key);
    auth.update(&wire[..32]);
    auth.verify_slice(&wire[32..]).is_ok()
}

fn query(key: &[u8; 32], nonce: &[u8; 16]) -> [u8; BYTES] {
    let mut wire = [0; BYTES];
    wire[..8].copy_from_slice(QUERY);
    wire[8..24].copy_from_slice(nonce);
    sign(&mut wire, key);
    wire
}

fn answer(request: &[u8], key: &[u8; 32], port: u16, transport: Transport) -> Option<[u8; BYTES]> {
    if !authenticated(request, key) || &request[..8] != QUERY || request[24..32] != [0; 8] {
        return None;
    }
    let mut wire = [0; BYTES];
    wire[..8].copy_from_slice(REPLY);
    wire[8..24].copy_from_slice(&request[8..24]);
    wire[24..26].copy_from_slice(&port.to_be_bytes());
    wire[26] = match transport {
        Transport::Tcp => 1,
        Transport::Udp => 2,
        Transport::Opus => 3,
    };
    sign(&mut wire, key);
    Some(wire)
}

fn reply(wire: &[u8], key: &[u8; 32], nonce: &[u8; 16]) -> Option<(u16, Transport)> {
    if !authenticated(wire, key)
        || &wire[..8] != REPLY
        || &wire[8..24] != nonce
        || wire[27..32] != [0; 5]
    {
        return None;
    }
    let transport = match wire[26] {
        1 => Transport::Tcp,
        2 => Transport::Udp,
        3 => Transport::Opus,
        _ => return None,
    };
    let port = u16::from_be_bytes([wire[24], wire[25]]);
    (port != 0).then_some((port, transport))
}

/// A receiver that proved possession of the pairing key for this query's challenge.
/// This is not an audio connection or evidence that its audio port is reachable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Announcement {
    pub address: SocketAddr,
    pub transport: Transport,
}

pub const MAX_INSPECTION_RESULTS: usize = 16;

#[derive(Debug, Default)]
pub struct Inspection {
    pub receivers: Vec<Announcement>,
    pub truncated: bool,
}

impl Inspection {
    fn record(&mut self, receiver: Announcement) {
        if self.receivers.contains(&receiver) {
            return;
        }
        if self.receivers.len() == MAX_INSPECTION_RESULTS {
            self.truncated = true;
        } else {
            self.receivers.push(receiver);
        }
    }
}

pub struct DiscoveryServer {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl DiscoveryServer {
    pub fn start(
        bind: SocketAddr,
        audio_port: u16,
        transport: Transport,
        key: [u8; 32],
    ) -> Result<Self> {
        ensure!(
            bind.is_ipv4() && audio_port != 0,
            "LAN discovery requires IPv4 and a nonzero audio port"
        );
        let socket = UdpSocket::bind(bind).context("Cannot bind LAN discovery port")?;
        socket.set_nonblocking(true)?;
        let address = socket.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let worker = thread::Builder::new()
            .name("oddlymic-discovery".into())
            .spawn(move || {
                let mut wire = [0; BYTES + 1];
                let mut last_reply = Instant::now() - Duration::from_secs(1);
                while !quit.load(Ordering::Acquire) {
                    // Bound both CPU work and response rate, including repeated valid requests.
                    for _ in 0..32 {
                        let (size, peer) = match socket.recv_from(&mut wire) {
                            Ok(packet) => packet,
                            Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                            Err(error) if matches!(error.raw_os_error(), Some(10040 | 10054)) => {
                                continue
                            }
                            Err(_) => return,
                        };
                        if last_reply.elapsed() < Duration::from_millis(125) {
                            continue;
                        }
                        if let Some(reply) = answer(&wire[..size], &key, audio_port, transport) {
                            let _ = socket.send_to(&reply, peer);
                            last_reply = Instant::now();
                        }
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            })?;
        Ok(Self {
            address,
            stop,
            worker: Some(worker),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }
}

impl Drop for DiscoveryServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn discover(
    target: SocketAddr,
    key: &[u8; 32],
    transport: Transport,
    timeout: Duration,
    stop: &AtomicBool,
) -> Result<Option<SocketAddr>> {
    let mut found = None;
    probe(target, key, timeout, stop, |receiver| {
        if receiver.transport == transport {
            found = Some(receiver.address);
            true
        } else {
            false
        }
    })?;
    Ok(found)
}

/// Observe all authenticated replies during the window, including mode mismatches.
/// Bounded and deduplicated; never opens an audio/control socket or changes pairing.
/// Cancellation returns only observations already received.
pub fn inspect(
    target: SocketAddr,
    key: &[u8; 32],
    timeout: Duration,
    stop: &AtomicBool,
) -> Result<Inspection> {
    let mut result = Inspection::default();
    probe(target, key, timeout, stop, |receiver| {
        result.record(receiver);
        false
    })?;
    result
        .receivers
        .sort_by_key(|receiver| (receiver.address, receiver.transport));
    Ok(result)
}

fn probe(
    target: SocketAddr,
    key: &[u8; 32],
    timeout: Duration,
    stop: &AtomicBool,
    mut observe: impl FnMut(Announcement) -> bool,
) -> Result<()> {
    ensure!(target.is_ipv4(), "Discovery supports IPv4 LANs");
    ensure!(target.port() != 0, "Discovery requires a nonzero port");
    if stop.load(Ordering::Acquire) || timeout.is_zero() {
        return Ok(());
    }
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    let nonce: [u8; 16] = rand::random();
    let request = query(key, &nonce);
    let started = Instant::now();
    let mut next_send = started;
    let mut wire = [0; BYTES + 1];
    while started.elapsed() < timeout && !stop.load(Ordering::Acquire) {
        if Instant::now() >= next_send {
            socket
                .send_to(&request, target)
                .context("LAN discovery send failed")?;
            next_send = Instant::now() + Duration::from_millis(350);
        }
        for _ in 0..32 {
            let (size, peer) = match socket.recv_from(&mut wire) {
                Ok(packet) => packet,
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) if matches!(error.raw_os_error(), Some(10040 | 10054)) => continue,
                Err(error) => return Err(error.into()),
            };
            // A unicast probe must be answered by that address, not another paired PC.
            if peer.port() != target.port()
                || (target.ip() != std::net::IpAddr::V4(Ipv4Addr::BROADCAST)
                    && peer.ip() != target.ip())
            {
                continue;
            }
            if let Some((port, transport)) = reply(&wire[..size], key, &nonce) {
                if observe(Announcement {
                    address: SocketAddr::new(peer.ip(), port),
                    transport,
                }) {
                    return Ok(());
                }
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply_port(
        wire: &[u8],
        key: &[u8; 32],
        nonce: &[u8; 16],
        transport: Transport,
    ) -> Option<u16> {
        reply(wire, key, nonce)
            .filter(|(_, mode)| *mode == transport)
            .map(|(port, _)| port)
    }

    #[test]
    fn authenticated_discovery_rejects_tampering_replay_and_mode_changes() {
        let key = [7; 32];
        let nonce = [8; 16];
        let request = query(&key, &nonce);
        assert!(answer(&request, &[9; 32], 1234, Transport::Tcp).is_none());
        let reply = answer(&request, &key, 1234, Transport::Tcp).unwrap();
        assert_eq!(reply_port(&reply, &key, &nonce, Transport::Tcp), Some(1234));
        assert_eq!(reply_port(&reply, &key, &[10; 16], Transport::Tcp), None);
        assert_eq!(reply_port(&reply, &key, &nonce, Transport::Udp), None);
        assert!(answer(&reply, &key, 1234, Transport::Tcp).is_none());
        assert_eq!(reply_port(&request, &key, &nonce, Transport::Tcp), None);
        for index in 0..BYTES {
            let mut bad = reply;
            bad[index] ^= 1;
            assert_eq!(reply_port(&bad, &key, &nonce, Transport::Tcp), None);
        }
        for len in 0..BYTES {
            assert_eq!(
                reply_port(&reply[..len], &key, &nonce, Transport::Tcp),
                None
            );
        }
    }

    #[test]
    fn discovery_uses_authenticated_reply_and_stops_promptly() {
        let key = [21; 32];
        let server =
            DiscoveryServer::start("127.0.0.1:0".parse().unwrap(), 12345, Transport::Udp, key)
                .unwrap();
        let stop = AtomicBool::new(false);
        assert_eq!(
            discover(
                server.address(),
                &key,
                Transport::Udp,
                Duration::from_secs(2),
                &stop
            )
            .unwrap(),
            Some("127.0.0.1:12345".parse().unwrap())
        );
        assert!(discover(
            server.address(),
            &[22; 32],
            Transport::Udp,
            Duration::from_millis(150),
            &stop
        )
        .unwrap()
        .is_none());
        stop.store(true, Ordering::Release);
        let started = Instant::now();
        assert!(discover(
            server.address(),
            &key,
            Transport::Udp,
            Duration::from_secs(30),
            &stop
        )
        .unwrap()
        .is_none());
        drop(server);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn opus_discovery_is_explicit_and_cannot_match_pcm() {
        let key = [38; 32];
        let server =
            DiscoveryServer::start("127.0.0.1:0".parse().unwrap(), 12345, Transport::Opus, key)
                .unwrap();
        let stop = AtomicBool::new(false);
        let result = inspect(server.address(), &key, Duration::from_millis(200), &stop).unwrap();
        assert_eq!(result.receivers[0].transport, Transport::Opus);
        assert!(discover(
            server.address(),
            &key,
            Transport::Udp,
            Duration::from_millis(200),
            &stop
        )
        .unwrap()
        .is_none());
        assert_eq!(
            discover(
                server.address(),
                &key,
                Transport::Opus,
                Duration::from_secs(1),
                &stop
            )
            .unwrap(),
            Some("127.0.0.1:12345".parse().unwrap())
        );
    }

    #[test]
    fn inspection_rejects_authenticated_but_invalid_advertisements() {
        let key = [31; 32];
        let nonce = [32; 16];
        let valid = answer(&query(&key, &nonce), &key, 1234, Transport::Tcp).unwrap();
        assert_eq!(reply(&valid, &key, &nonce), Some((1234, Transport::Tcp)));
        for (offset, value) in [(24, 0), (26, 0), (26, 4), (27, 1), (31, 1)] {
            let mut bad = valid;
            bad[offset] = value;
            if offset == 24 {
                bad[25] = 0;
            }
            sign(&mut bad, &key);
            assert_eq!(reply(&bad, &key, &nonce), None);
        }
    }

    #[test]
    fn inspection_reports_mode_without_connecting_to_audio_and_deduplicates_retries() {
        let key = [33; 32];
        let audio = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        audio.set_nonblocking(true).unwrap();
        let server = DiscoveryServer::start(
            "127.0.0.1:0".parse().unwrap(),
            audio.local_addr().unwrap().port(),
            Transport::Udp,
            key,
        )
        .unwrap();
        let stop = AtomicBool::new(false);
        let result = inspect(server.address(), &key, Duration::from_millis(850), &stop).unwrap();
        assert_eq!(
            result.receivers,
            vec![Announcement {
                address: audio.local_addr().unwrap(),
                transport: Transport::Udp
            }]
        );
        assert!(!result.truncated);
        assert_eq!(audio.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
        assert!(discover(
            server.address(),
            &key,
            Transport::Tcp,
            Duration::from_millis(200),
            &stop
        )
        .unwrap()
        .is_none());
        assert!(inspect(
            server.address(),
            &[34; 32],
            Duration::from_millis(200),
            &stop
        )
        .unwrap()
        .receivers
        .is_empty());
    }

    #[test]
    fn inspection_rejects_bad_sources_replays_tampering_and_oversized_packets() {
        let key = [35; 32];
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let address = socket.local_addr().unwrap();
        let responder = thread::spawn(move || {
            let mut request = [0; BYTES + 1];
            let (size, peer) = socket.recv_from(&mut request).unwrap();
            let valid = answer(&request[..size], &key, 1234, Transport::Tcp).unwrap();
            // Correct MAC from a different IP or port must not answer a unicast check.
            let other_port = UdpSocket::bind("127.0.0.1:0").unwrap();
            let other_ip = UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 2), address.port())).unwrap();
            other_port.send_to(&valid, peer).unwrap();
            other_ip.send_to(&valid, peer).unwrap();
            socket.send_to(&request[..size], peer).unwrap(); // Reflected query.
            let mut replay = valid;
            replay[8] ^= 1;
            sign(&mut replay, &key);
            socket.send_to(&replay, peer).unwrap();
            let mut corrupt = valid;
            corrupt[32] ^= 1;
            socket.send_to(&corrupt, peer).unwrap();
            let mut unknown_mode = valid;
            unknown_mode[26] = 4;
            sign(&mut unknown_mode, &key);
            socket.send_to(&unknown_mode, peer).unwrap();
            let mut large = valid.to_vec();
            large.push(0);
            socket.send_to(&large, peer).unwrap();
            // Different ports make acceptance of any of the preceding packets observable.
            for (port, mode) in [(2345, Transport::Tcp), (3456, Transport::Udp)] {
                socket
                    .send_to(&answer(&request[..size], &key, port, mode).unwrap(), peer)
                    .unwrap();
            }
        });
        let result = inspect(
            address,
            &key,
            Duration::from_millis(200),
            &AtomicBool::new(false),
        )
        .unwrap();
        responder.join().unwrap();
        assert_eq!(
            result.receivers,
            vec![
                Announcement {
                    address: "127.0.0.1:2345".parse().unwrap(),
                    transport: Transport::Tcp
                },
                Announcement {
                    address: "127.0.0.1:3456".parse().unwrap(),
                    transport: Transport::Udp
                },
            ]
        );
    }

    #[test]
    fn inspection_bounds_unique_results_and_reports_overflow() {
        let key = [36; 32];
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let address = socket.local_addr().unwrap();
        let responder = thread::spawn(move || {
            let mut request = [0; BYTES];
            let (size, peer) = socket.recv_from(&mut request).unwrap();
            for port in 1000..1020 {
                let packet = answer(&request[..size], &key, port, Transport::Tcp).unwrap();
                socket.send_to(&packet, peer).unwrap();
                socket.send_to(&packet, peer).unwrap();
            }
        });
        let result = inspect(
            address,
            &key,
            Duration::from_millis(200),
            &AtomicBool::new(false),
        )
        .unwrap();
        responder.join().unwrap();
        assert_eq!(result.receivers.len(), MAX_INSPECTION_RESULTS);
        assert!(result.truncated);
        for (index, receiver) in result.receivers.iter().enumerate() {
            assert_eq!(receiver.address.port(), 1000 + index as u16);
        }
    }

    #[test]
    fn inspection_cancel_is_bounded_and_pre_cancel_sends_nothing() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let address = socket.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(true));
        assert!(inspect(address, &[37; 32], Duration::from_secs(30), &stop)
            .unwrap()
            .receivers
            .is_empty());
        assert_eq!(
            socket.recv_from(&mut [0; BYTES]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        stop.store(false, Ordering::Release);
        let quit = stop.clone();
        let cancel = thread::spawn(move || {
            thread::sleep(Duration::from_millis(75));
            quit.store(true, Ordering::Release);
        });
        let start = Instant::now();
        let result = inspect(address, &[37; 32], Duration::from_secs(30), &stop).unwrap();
        cancel.join().unwrap();
        assert!(result.receivers.is_empty());
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
