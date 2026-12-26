//! Synthetic invitations only. Run on the test emulator, not the Windows host.
use anyhow::Result;
use oddlymic_core::{datagram::Transport, pairing::Invitation, pairing_qr::PairingQr};
use std::{io::Write, path::PathBuf};

fn main() -> Result<()> {
    let directory = PathBuf::from(std::env::args().nth(1).expect("fixture directory"));
    std::fs::create_dir_all(&directory)?;
    let mut index = 0;
    for transport in [Transport::Tcp, Transport::Udp, Transport::Opus] {
        for host in [
            None,
            Some("192.168.1.20".parse()?),
            Some("fd12:3456:789a:1::20".parse()?),
            Some("127.0.0.1".parse()?),
        ] {
            let invitation = Invitation {
                host,
                port: 48763,
                transport,
                key: [0xab; 32],
            };
            let qr = PairingQr::new(&invitation.encode())?;
            let side = qr.size() * 6;
            let mut file = std::fs::File::create(directory.join(format!("qr-{index}.pgm")))?;
            writeln!(file, "P5\n{side} {side}\n255")?;
            file.write_all(&qr.luminance(6)?)?;
            std::fs::write(directory.join(format!("qr-{index}.txt")), qr.payload())?;
            index += 1;
        }
    }
    println!("PASS: {index} synthetic pairing images generated with production Rust encoder");
    Ok(())
}
