//! Synthetic JNI interoperability fixture, run only in the owned Android emulator.
#![allow(dead_code)]
#[path = "../../oddlymic-desktop/src/controls.rs"]
mod controls;
#[path = "../../oddlymic-desktop/src/playback.rs"]
mod playback;
#[path = "../../oddlymic-desktop/src/receiver.rs"]
mod receiver;
use anyhow::{ensure, Result};
use oddlymic_core::{datagram::Transport, FRAME_SAMPLES};
use std::{
    io::{ErrorKind, Write},
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let mut receiver = receiver::Receiver::start_with_transport(
        "127.0.0.1:48765".parse()?,
        [0xab; 32],
        None,
        Transport::Opus,
    )?;
    let mut reader = receiver.buffer.reader()?;
    let control = TcpListener::bind("127.0.0.1:48766")?;
    control.set_nonblocking(true)?;
    println!("READY: Opus JNI fixture with synthetic key, no microphone or audio device");
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut control = loop {
        ensure!(Instant::now() < deadline, "JNI fixture control timed out");
        match control.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error.into()),
        }
    };
    control.set_write_timeout(Some(Duration::from_secs(2)))?;
    control.set_nodelay(true)?;
    let mut initial_silence = false;
    let mut voice = false;
    let mut final_silence = false;
    let mut final_acked = false;
    let mut initial_blocks = 0;
    let mut voice_blocks = 0;
    let mut final_blocks = 0;
    let mut voice_resync = 0;
    loop {
        ensure!(Instant::now() < deadline, "JNI fixture timed out");
        let state = receiver.stats.lock().unwrap().clone();
        if voice && state.resyncs > voice_resync && state.peak == 0.0 {
            final_silence = true;
        }
        if receiver.buffer.snapshot().queued_samples >= FRAME_SAMPLES {
            let mut pcm = [0; FRAME_SAMPLES];
            reader.fill(&mut pcm, 1, |s| s);
            if final_silence {
                ensure!(
                    pcm.iter().all(|s| *s == 0),
                    "Muted Opus leaked old audio into playback"
                );
                final_blocks += 1;
                if !final_acked && final_blocks >= 20 && state.frames >= 100 {
                    final_acked = true;
                    control.write_all(b"Z")?;
                }
            } else if pcm.iter().any(|s| s.abs() > 1000) {
                ensure!(initial_silence, "Voice preceded the initial muted phase");
                voice_blocks += 1;
                voice_resync = state.resyncs;
                if !voice && voice_blocks >= 60 && state.frames >= 80 {
                    voice = true;
                    control.write_all(b"V")?;
                }
            } else if !initial_silence {
                ensure!(pcm.iter().all(|s| *s == 0), "Initial mute leaked audio");
                initial_blocks += 1;
                if initial_blocks >= 20 && state.frames >= 20 {
                    initial_silence = true;
                    control.write_all(b"M")?;
                }
            }
        }
        if final_acked && !state.connected {
            ensure!(
                initial_blocks >= 20 && voice_blocks >= 60 && state.frames >= 100,
                "JNI did not deliver enough synthetic audio: initial={initial_blocks}, voice={voice_blocks}, frames={}", state.frames
            );
            ensure!(
                state.decode_errors == 0 && state.rejected == 0,
                "JNI codec/authentication errors"
            );
            println!("PASS: {} ten-millisecond received frames; {initial_blocks} initial silent, {voice_blocks} synthetic voice, {final_blocks} final exact silent playback blocks; {} generation resets; {} decode errors", state.frames, state.resyncs, state.decode_errors);
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    receiver.stop()?;
    Ok(())
}
