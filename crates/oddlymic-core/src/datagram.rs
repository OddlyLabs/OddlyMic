//! Protocol v2: a paired TCP control session and independently authenticated PCM datagrams.
//! Noise's stateless transport supplies AEAD; we own nonce allocation and replay rejection.
use crate::codec::{OpusFrame, MAX_OPUS_BYTES};
use crate::tcp::{DeadlineIo, TcpCancellation, OPERATION_TIMEOUT};
use crate::{PcmFrame, FRAME_SAMPLES};
use anyhow::{bail, ensure, Context, Result};
use snow::{Builder, StatelessTransportState};
use std::{
    io::{ErrorKind, Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};

const PROLOGUE: &[u8] = b"OddlyMic/v2/udp-pcm/48000/mono/s16le/480";
const OPUS_PROLOGUE: &[u8] = b"OddlyMic/v3/udp-opus/48000/mono/960/epoch-mute";
const OPUS_HEADER_BYTES: usize = 18;
pub const OPUS_DATAGRAM_MAX: usize = 8 + OPUS_HEADER_BYTES + MAX_OPUS_BYTES + 16;
const MEDIA_BIT: u64 = 1 << 63;
const PLAIN_BYTES: usize = 1 + 8 + FRAME_SAMPLES * 2;
pub const DATAGRAM_BYTES: usize = 8 + PLAIN_BYTES + 16;
pub const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(3);
const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(500);
const CONTROL_BYTES: usize = 9 + 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Transport {
    #[default]
    Tcp,
    Udp,
    Opus,
}

impl Transport {
    pub fn is_udp(self) -> bool {
        self != Self::Tcp
    }
    pub fn code(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
            Self::Opus => "opus",
        }
    }
    pub fn from_code(code: &str) -> Result<Self> {
        match code {
            "tcp" => Ok(Self::Tcp),
            "udp" => Ok(Self::Udp),
            "opus" => Ok(Self::Opus),
            _ => bail!("Unsupported transport"),
        }
    }
    pub fn from_flags(udp: bool, opus: bool) -> Self {
        if opus {
            Self::Opus
        } else if udp {
            Self::Udp
        } else {
            Self::Tcp
        }
    }
}

#[derive(Default)]
struct ReplayWindow {
    highest: Option<u64>,
    seen: u128,
}

impl ReplayWindow {
    fn accepts(&self, sequence: u64) -> bool {
        match self.highest {
            None => true,
            Some(highest) if sequence > highest => true,
            Some(highest) => {
                let distance = highest - sequence;
                distance < 128 && self.seen & (1u128 << distance) == 0
            }
        }
    }

    // Called only after AEAD and payload validation. Forged packets cannot move the window.
    fn commit(&mut self, sequence: u64) {
        match self.highest {
            None => {
                self.highest = Some(sequence);
                self.seen = 1;
            }
            Some(highest) if sequence > highest => {
                let distance = sequence - highest;
                self.seen = if distance >= 128 {
                    1
                } else {
                    (self.seen << distance) | 1
                };
                self.highest = Some(sequence);
            }
            Some(highest) => self.seen |= 1u128 << (highest - sequence),
        }
    }
}

pub struct MediaFrame {
    pub capture_sample: u64,
    pub pcm: PcmFrame,
}

pub struct DatagramSession {
    transport: Transport,
    noise: StatelessTransportState,
    control: TcpStream,
    peer: SocketAddr,
    tx_media: u64,
    replay: ReplayWindow,
    tx_control: u64,
    rx_control: u64,
    rx: Vec<u8>,
    tx: Vec<u8>,
    tx_offset: usize,
    last_send: Instant,
    last_peer: Instant,
    received: u64,
    peer_received: u64,
}

fn write_record(io: &mut impl Write, bytes: &[u8]) -> Result<()> {
    ensure!(
        !bytes.is_empty() && bytes.len() <= 128,
        "Invalid v2 control length"
    );
    io.write_all(&(bytes.len() as u16).to_be_bytes())?;
    io.write_all(bytes)?;
    Ok(())
}

fn read_record(io: &mut impl Read, bytes: &mut [u8; 128]) -> Result<usize> {
    let mut size = [0; 2];
    io.read_exact(&mut size)?;
    let size = u16::from_be_bytes(size) as usize;
    ensure!((1..=128).contains(&size), "Invalid v2 control length");
    io.read_exact(&mut bytes[..size])?;
    Ok(size)
}

impl DatagramSession {
    pub fn handshake(
        control: TcpStream,
        port: u16,
        key: &[u8; 32],
        initiator: bool,
    ) -> Result<Self> {
        Self::handshake_cancellable(control, port, key, initiator, &TcpCancellation::default())
    }

    pub fn handshake_cancellable(
        control: TcpStream,
        port: u16,
        key: &[u8; 32],
        initiator: bool,
        cancellation: &TcpCancellation,
    ) -> Result<Self> {
        Self::handshake_mode(control, port, key, initiator, Transport::Udp, cancellation)
    }

    pub fn handshake_mode(
        mut control: TcpStream,
        port: u16,
        key: &[u8; 32],
        initiator: bool,
        transport: Transport,
        cancellation: &TcpCancellation,
    ) -> Result<Self> {
        ensure!(port != 0, "UDP port must be nonzero");
        ensure!(transport.is_udp(), "Datagram session requires a UDP mode");
        let mut io = DeadlineIo::new(&mut control, cancellation, OPERATION_TIMEOUT)?;
        let builder = Builder::new("Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s".parse()?)
            .prologue(if transport == Transport::Opus {
                OPUS_PROLOGUE
            } else {
                PROLOGUE
            })
            .psk(0, key);
        let mut handshake = if initiator {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        let mut input = [0; 128];
        let mut output = [0; 128];
        let mut remote = [0; 128];
        let remote_len;
        if initiator {
            let n = handshake.write_message(&port.to_be_bytes(), &mut output)?;
            write_record(&mut io, &output[..n])?;
            let n = read_record(&mut io, &mut input)?;
            remote_len = handshake.read_message(&input[..n], &mut remote)?;
        } else {
            let n = read_record(&mut io, &mut input)?;
            remote_len = handshake.read_message(&input[..n], &mut remote)?;
            let n = handshake.write_message(&port.to_be_bytes(), &mut output)?;
            write_record(&mut io, &output[..n])?;
        }
        ensure!(remote_len == 2, "Invalid authenticated UDP port");
        let remote_port = u16::from_be_bytes([remote[0], remote[1]]);
        ensure!(remote_port != 0, "Invalid authenticated UDP port");
        let noise = handshake.into_stateless_transport_mode()?;
        // Both peers confirm possession of the fresh transport keys before streaming.
        let n = noise.write_message(0, b"ready", &mut output)?;
        write_record(&mut io, &output[..n])?;
        let n = read_record(&mut io, &mut input)?;
        let n = noise.read_message(0, &input[..n], &mut output)?;
        ensure!(&output[..n] == b"ready", "Invalid v2 ready message");
        drop(io);
        let peer = SocketAddr::new(control.peer_addr()?.ip(), remote_port);
        control.set_nonblocking(true)?;
        let now = Instant::now();
        Ok(Self {
            transport,
            noise,
            control,
            peer,
            tx_media: 0,
            replay: ReplayWindow::default(),
            tx_control: 1,
            rx_control: 1,
            rx: Vec::with_capacity(128),
            tx: Vec::with_capacity(32),
            tx_offset: 0,
            last_send: now,
            last_peer: now,
            received: 0,
            peer_received: 0,
        })
    }

    pub fn peer(&self) -> SocketAddr {
        self.peer
    }
    pub fn peer_received(&self) -> u64 {
        self.peer_received
    }

    pub fn encode(&mut self, capture_sample: u64, pcm: &PcmFrame) -> Result<[u8; DATAGRAM_BYTES]> {
        ensure!(
            self.transport == Transport::Udp,
            "PCM payload in Opus session"
        );
        ensure!(
            capture_sample.is_multiple_of(FRAME_SAMPLES as u64),
            "Unaligned capture timestamp"
        );
        ensure!(
            self.tx_media < MEDIA_BIT - 1,
            "Media nonce exhausted; reconnect required"
        );
        let nonce = MEDIA_BIT | self.tx_media;
        // Burn the nonce even if encryption or the subsequent socket write fails.
        self.tx_media += 1;
        let mut plain = [0; PLAIN_BYTES];
        plain[0] = 1;
        plain[1..9].copy_from_slice(&capture_sample.to_be_bytes());
        for (bytes, sample) in plain[9..].as_chunks_mut::<2>().0.iter_mut().zip(pcm) {
            bytes.copy_from_slice(&sample.to_le_bytes());
        }
        let mut wire = [0; DATAGRAM_BYTES];
        wire[..8].copy_from_slice(&nonce.to_be_bytes());
        let n = self.noise.write_message(nonce, &plain, &mut wire[8..])?;
        ensure!(n + 8 == DATAGRAM_BYTES, "Invalid encrypted PCM size");
        Ok(wire)
    }

    pub fn decode(&mut self, wire: &[u8]) -> Result<MediaFrame> {
        ensure!(
            self.transport == Transport::Udp,
            "PCM payload in Opus session"
        );
        ensure!(wire.len() == DATAGRAM_BYTES, "Invalid UDP audio length");
        let nonce = u64::from_be_bytes(wire[..8].try_into()?);
        ensure!(
            nonce & MEDIA_BIT != 0 && nonce != u64::MAX,
            "Invalid media nonce domain"
        );
        let sequence = nonce & !MEDIA_BIT;
        ensure!(
            self.replay.accepts(sequence),
            "Replayed or stale UDP packet"
        );
        let mut plain = [0; PLAIN_BYTES];
        let n = self.noise.read_message(nonce, &wire[8..], &mut plain)?;
        ensure!(n == PLAIN_BYTES && plain[0] == 1, "Invalid PCM payload");
        let capture_sample = u64::from_be_bytes(plain[1..9].try_into()?);
        ensure!(
            capture_sample.is_multiple_of(FRAME_SAMPLES as u64)
                && capture_sample <= u64::MAX - FRAME_SAMPLES as u64,
            "Invalid capture timestamp"
        );
        let mut pcm = [0; FRAME_SAMPLES];
        for (sample, bytes) in pcm.iter_mut().zip(plain[9..].as_chunks::<2>().0) {
            *sample = i16::from_le_bytes([bytes[0], bytes[1]]);
        }
        self.replay.commit(sequence);
        self.received = self.received.saturating_add(1);
        Ok(MediaFrame {
            capture_sample,
            pcm,
        })
    }

    pub fn encode_opus(&mut self, frame: &OpusFrame) -> Result<Vec<u8>> {
        ensure!(
            self.transport == Transport::Opus,
            "Opus payload in PCM session"
        );
        frame.validate()?;
        ensure!(
            self.tx_media < MEDIA_BIT - 1,
            "Media nonce exhausted; reconnect required"
        );
        let nonce = MEDIA_BIT | self.tx_media;
        self.tx_media += 1;
        let mut plain = Vec::with_capacity(OPUS_HEADER_BYTES + frame.data.len());
        plain.push(3);
        plain.extend_from_slice(&frame.capture_sample.to_be_bytes());
        plain.extend_from_slice(&frame.epoch.to_be_bytes());
        plain.push(u8::from(frame.muted));
        plain.extend_from_slice(&frame.data);
        let mut wire = vec![0; 8 + plain.len() + 16];
        wire[..8].copy_from_slice(&nonce.to_be_bytes());
        let size = self.noise.write_message(nonce, &plain, &mut wire[8..])?;
        ensure!(size + 8 == wire.len(), "Invalid encrypted Opus length");
        Ok(wire)
    }

    pub fn decode_opus(&mut self, wire: &[u8]) -> Result<OpusFrame> {
        ensure!(
            self.transport == Transport::Opus,
            "Opus payload in PCM session"
        );
        ensure!(
            (8 + OPUS_HEADER_BYTES + 1 + 16..=OPUS_DATAGRAM_MAX).contains(&wire.len()),
            "Invalid Opus datagram length"
        );
        let nonce = u64::from_be_bytes(wire[..8].try_into()?);
        ensure!(
            nonce & MEDIA_BIT != 0 && nonce != u64::MAX,
            "Invalid media nonce domain"
        );
        let sequence = nonce & !MEDIA_BIT;
        ensure!(
            self.replay.accepts(sequence),
            "Replayed or stale UDP packet"
        );
        let mut plain = [0; OPUS_HEADER_BYTES + MAX_OPUS_BYTES];
        let size = self.noise.read_message(nonce, &wire[8..], &mut plain)?;
        ensure!(
            size > OPUS_HEADER_BYTES && plain[0] == 3 && plain[17] <= 1,
            "Invalid Opus payload"
        );
        let frame = OpusFrame {
            capture_sample: u64::from_be_bytes(plain[1..9].try_into()?),
            epoch: u64::from_be_bytes(plain[9..17].try_into()?),
            muted: plain[17] == 1,
            data: plain[OPUS_HEADER_BYTES..size].to_vec(),
        };
        frame.validate()?;
        self.replay.commit(sequence);
        self.received = self.received.saturating_add(1);
        Ok(frame)
    }

    /// Bounded nonblocking control pump. Partial TCP records survive across polls.
    pub fn poll(&mut self) -> Result<()> {
        let now = Instant::now();
        if self.tx.is_empty() && now.duration_since(self.last_send) >= HEARTBEAT_INTERVAL {
            ensure!(self.tx_control < MEDIA_BIT, "Control nonce exhausted");
            let mut plain = [0; 9];
            plain[0] = 2;
            plain[1..].copy_from_slice(&self.received.to_be_bytes());
            let mut wire = [0; CONTROL_BYTES];
            let n = self
                .noise
                .write_message(self.tx_control, &plain, &mut wire)?;
            self.tx_control += 1;
            self.tx.extend_from_slice(&(n as u16).to_be_bytes());
            self.tx.extend_from_slice(&wire[..n]);
            self.last_send = now;
        }
        if !self.tx.is_empty() {
            match self.control.write(&self.tx[self.tx_offset..]) {
                Ok(0) => bail!("Control connection closed"),
                Ok(n) => {
                    self.tx_offset += n;
                    if self.tx_offset == self.tx.len() {
                        self.tx.clear();
                        self.tx_offset = 0;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(e).context("Control write failed"),
            }
        }
        // Limit work even if an authenticated peer floods the control connection.
        for _ in 0..4 {
            let mut bytes = [0; CONTROL_BYTES + 2];
            let remaining = (CONTROL_BYTES + 2).saturating_sub(self.rx.len());
            ensure!(remaining > 0, "Oversized control record");
            match self.control.read(&mut bytes[..remaining]) {
                Ok(0) => bail!("Control connection closed"),
                Ok(n) => self.rx.extend_from_slice(&bytes[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(e).context("Control read failed"),
            }
            if self.rx.len() >= 2 {
                let n = u16::from_be_bytes([self.rx[0], self.rx[1]]) as usize;
                ensure!(n == CONTROL_BYTES, "Invalid heartbeat length");
                if self.rx.len() == n + 2 {
                    ensure!(self.rx_control < MEDIA_BIT, "Control nonce exhausted");
                    let mut plain = [0; 9];
                    let n = self
                        .noise
                        .read_message(self.rx_control, &self.rx[2..], &mut plain)?;
                    ensure!(n == 9 && plain[0] == 2, "Invalid heartbeat");
                    let received = u64::from_be_bytes(plain[1..].try_into()?);
                    ensure!(
                        received >= self.peer_received,
                        "Media feedback moved backwards"
                    );
                    self.peer_received = received;
                    self.rx_control += 1;
                    self.rx.clear();
                    self.last_peer = now;
                }
            }
        }
        ensure!(
            now.duration_since(self.last_peer) < HEARTBEAT_TIMEOUT,
            "Control heartbeat timed out"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};

    fn pair() -> (DatagramSession, DatagramSession) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            DatagramSession::handshake(listener.accept().unwrap().0, 31001, &[7; 32], false)
                .unwrap()
        });
        let sender =
            DatagramSession::handshake(TcpStream::connect(address).unwrap(), 31002, &[7; 32], true)
                .unwrap();
        (sender, worker.join().unwrap())
    }

    #[test]
    fn datagrams_survive_reordering_and_forgery_cannot_advance_replay_window() {
        let (mut sender, mut receiver) = pair();
        let first = sender.encode(0, &[123; FRAME_SAMPLES]).unwrap();
        let second = sender.encode(960, &[456; FRAME_SAMPLES]).unwrap();
        let mut forged = second;
        forged[..8].copy_from_slice(&(MEDIA_BIT | 1_000_000).to_be_bytes());
        assert!(receiver.decode(&forged).is_err());
        assert_eq!(receiver.decode(&second).unwrap().capture_sample, 960);
        assert_eq!(receiver.decode(&first).unwrap().pcm, [123; FRAME_SAMPLES]);
        assert!(receiver.decode(&first).is_err());
        assert!(receiver.decode(&first[..first.len() - 1]).is_err());
        let (_, mut other_session) = pair();
        assert!(other_session.decode(&second).is_err());
        for i in 2..132 {
            let packet = sender.encode(i * 480, &[0; FRAME_SAMPLES]).unwrap();
            receiver.decode(&packet).unwrap();
        }
        assert!(receiver.decode(&second).is_err());
    }

    #[test]
    fn control_feedback_and_close_are_observed() {
        let (mut sender, mut receiver) = pair();
        let packet = sender.encode(0, &[0; FRAME_SAMPLES]).unwrap();
        receiver.decode(&packet).unwrap();
        receiver.last_send -= HEARTBEAT_INTERVAL;
        let deadline = Instant::now() + Duration::from_secs(2);
        while sender.peer_received() == 0 && Instant::now() < deadline {
            receiver.poll().unwrap();
            sender.poll().unwrap();
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(sender.peer_received(), 1);
        drop(receiver);
        let deadline = Instant::now() + Duration::from_secs(2);
        while sender.poll().is_ok() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn partial_control_records_survive_and_inactivity_expires() {
        let (mut sender, mut receiver) = pair();
        let mut plain = [0; 9];
        plain[0] = 2;
        plain[1..].copy_from_slice(&3u64.to_be_bytes());
        let mut cipher = [0; CONTROL_BYTES];
        sender.noise.write_message(1, &plain, &mut cipher).unwrap();
        sender.control.write_all(&[0]).unwrap();
        receiver.poll().unwrap();
        assert_eq!(receiver.peer_received(), 0);
        sender.control.write_all(&[CONTROL_BYTES as u8]).unwrap();
        sender.control.write_all(&cipher[..3]).unwrap();
        receiver.poll().unwrap();
        sender.control.write_all(&cipher[3..]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while receiver.peer_received() == 0 {
            receiver.poll().unwrap();
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(receiver.peer_received(), 3);
        receiver.last_peer -= HEARTBEAT_TIMEOUT;
        assert!(receiver.poll().is_err());
    }

    #[test]
    fn wrong_pairing_secret_never_establishes_udp_session() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            DatagramSession::handshake(listener.accept().unwrap().0, 31001, &[1; 32], false)
                .is_err()
        });
        assert!(DatagramSession::handshake(
            TcpStream::connect(address).unwrap(),
            31002,
            &[2; 32],
            true
        )
        .is_err());
        assert!(worker.join().unwrap());
    }
}
