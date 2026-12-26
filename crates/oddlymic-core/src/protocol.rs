use crate::{PcmFrame, FRAME_SAMPLES};
use anyhow::{bail, ensure, Context, Result};
use rand::RngCore;
use snow::{Builder, TransportState};
use std::io::{Read, Write};

const NOISE: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE: &[u8] = b"OddlyMic/v1/48000/mono/s16le/480";
const MAX_RECORD: usize = 1024;
const AUDIO_BYTES: usize = 8 + FRAME_SAMPLES * 2;

pub fn generate_key() -> String {
    let mut bytes = [0; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn parse_key(text: &str) -> Result<[u8; 32]> {
    let text = text.trim();
    ensure!(
        text.len() == 64 && text.is_ascii(),
        "Pairing key must be 64 hexadecimal characters"
    );
    let mut key = [0; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)
            .context("Pairing key contains a non-hexadecimal character")?;
    }
    Ok(key)
}

fn write_record(io: &mut impl Write, data: &[u8]) -> Result<()> {
    ensure!(
        !data.is_empty() && data.len() <= MAX_RECORD,
        "Invalid record length"
    );
    io.write_all(&(data.len() as u16).to_be_bytes())?;
    io.write_all(data)?;
    io.flush()?;
    Ok(())
}

fn read_record(io: &mut impl Read, data: &mut [u8; MAX_RECORD]) -> Result<usize> {
    let mut header = [0; 2];
    io.read_exact(&mut header)?;
    let len = u16::from_be_bytes(header) as usize;
    ensure!(len > 0 && len <= MAX_RECORD, "Invalid record length: {len}");
    // A short read or timeout terminates the session: never resume half a record.
    io.read_exact(&mut data[..len])?;
    Ok(len)
}

pub struct Session {
    noise: TransportState,
    next_sequence: u64,
}

impl Session {
    pub fn handshake(
        io: &mut (impl Read + Write),
        key: &[u8; 32],
        initiator: bool,
    ) -> Result<Self> {
        let builder = Builder::new(NOISE.parse()?).prologue(PROLOGUE).psk(0, key);
        let mut state = if initiator {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        let mut input = [0; MAX_RECORD];
        let mut output = [0; MAX_RECORD];
        if initiator {
            let len = state.write_message(&[], &mut output)?;
            write_record(io, &output[..len])?;
            let len = read_record(io, &mut input)?;
            ensure!(
                state.read_message(&input[..len], &mut output)? == 0,
                "Unexpected handshake payload"
            );
        } else {
            let len = read_record(io, &mut input)?;
            ensure!(
                state.read_message(&input[..len], &mut output)? == 0,
                "Unexpected handshake payload"
            );
            let len = state.write_message(&[], &mut output)?;
            write_record(io, &output[..len])?;
        }
        Ok(Self {
            noise: state.into_transport_mode()?,
            next_sequence: 0,
        })
    }

    pub fn send(&mut self, io: &mut impl Write, frame: &PcmFrame) -> Result<()> {
        let mut plain = [0; AUDIO_BYTES];
        plain[..8].copy_from_slice(&self.next_sequence.to_be_bytes());
        for (chunk, sample) in plain[8..].as_chunks_mut::<2>().0.iter_mut().zip(frame) {
            chunk.copy_from_slice(&sample.to_le_bytes());
        }
        let mut encrypted = [0; MAX_RECORD];
        let len = self.noise.write_message(&plain, &mut encrypted)?;
        write_record(io, &encrypted[..len])?;
        self.advance()?;
        Ok(())
    }

    pub fn receive(&mut self, io: &mut impl Read) -> Result<PcmFrame> {
        let mut encrypted = [0; MAX_RECORD];
        let len = read_record(io, &mut encrypted)?;
        let mut plain = [0; MAX_RECORD];
        let count = self.noise.read_message(&encrypted[..len], &mut plain)?;
        ensure!(count == AUDIO_BYTES, "Invalid audio frame size");
        let sequence = u64::from_be_bytes(plain[..8].try_into()?);
        ensure!(sequence == self.next_sequence, "Unexpected audio sequence");
        let mut frame = [0; FRAME_SAMPLES];
        for (sample, bytes) in frame.iter_mut().zip(plain[8..count].as_chunks::<2>().0) {
            *sample = i16::from_le_bytes([bytes[0], bytes[1]]);
        }
        self.advance()?;
        Ok(frame)
    }

    fn advance(&mut self) -> Result<()> {
        if self.next_sequence == u64::MAX {
            bail!("Session expired");
        }
        self.next_sequence += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Cursor,
        net::{TcpListener, TcpStream},
        thread,
        time::Duration,
    };

    fn pair(server_key: [u8; 32], client_key: [u8; 32]) -> (Result<Session>, Result<Session>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            Session::handshake(&mut socket, &server_key, false)
        });
        let mut socket = TcpStream::connect(address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let client = Session::handshake(&mut socket, &client_key, true);
        (worker.join().unwrap(), client)
    }

    #[test]
    fn encrypted_pcm_round_trip_and_replay_rejected() {
        let (server, client) = pair([42; 32], [42; 32]);
        let (mut server, mut client) = (server.unwrap(), client.unwrap());
        let frame = std::array::from_fn(|i| i as i16 * 23 - 1234);
        let mut wire = Vec::new();
        client.send(&mut wire, &frame).unwrap();
        assert_eq!(server.receive(&mut Cursor::new(&wire)).unwrap(), frame);
        assert!(server.receive(&mut Cursor::new(&wire)).is_err());
    }

    #[test]
    fn wrong_key_cannot_pair() {
        let (server, client) = pair([1; 32], [2; 32]);
        assert!(server.is_err());
        assert!(client.is_err());
    }

    #[test]
    fn altered_ciphertext_rejected() {
        let (server, client) = pair([7; 32], [7; 32]);
        let (mut server, mut client) = (server.unwrap(), client.unwrap());
        let mut wire = Vec::new();
        client.send(&mut wire, &[1234; FRAME_SAMPLES]).unwrap();
        wire[100] ^= 1;
        assert!(server.receive(&mut Cursor::new(wire)).is_err());
    }

    #[test]
    fn invalid_length_and_truncation_rejected() {
        for bytes in [vec![255, 255], vec![0, 0], vec![0, 4, 1, 2]] {
            assert!(read_record(&mut Cursor::new(bytes), &mut [0; MAX_RECORD]).is_err());
        }
    }

    #[test]
    fn key_validation() {
        assert!(parse_key(&generate_key()).is_ok());
        for invalid in ["a".repeat(63), "g".repeat(64), "中".repeat(64)] {
            assert!(parse_key(&invalid).is_err());
        }
    }
}
