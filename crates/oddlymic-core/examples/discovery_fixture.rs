//! Emulator/VM test fixture. Fixed synthetic key (ab repeated 32 times), no audio.
//! Any connection to the advertised audio port fails the fixture.
use anyhow::{bail, Result};
use oddlymic_core::{datagram::Transport, discovery::DiscoveryServer};
use std::{
    io::ErrorKind,
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let audio = TcpListener::bind("0.0.0.0:48763")?;
    audio.set_nonblocking(true)?;
    let _discovery =
        DiscoveryServer::start("0.0.0.0:48764".parse()?, 48763, Transport::Udp, [0xab; 32])?;
    println!("READY: synthetic paired UDP discovery; audio connections must remain zero");
    let started = Instant::now();
    let done = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    while started.elapsed() < Duration::from_secs(240) {
        match audio.accept() {
            Ok(_) => bail!("FAIL: a diagnostic opened the audio port"),
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.into()),
        }
        if done.as_ref().is_some_and(|path| path.is_file()) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    if done.is_some_and(|path| !path.is_file()) {
        bail!("Diagnostic fixture timed out");
    }
    println!("PASS: no audio connections during the discovery checks");
    Ok(())
}
