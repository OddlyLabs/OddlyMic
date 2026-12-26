use crate::playback::AudioPipe;
use anyhow::{bail, Context, Result};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Device, SampleFormat, Stream, StreamConfig,
};
use oddlymic_core::SAMPLE_RATE;
use std::sync::{Arc, Mutex};

pub fn devices() -> Result<Vec<String>> {
    cpal::default_host()
        .output_devices()?
        .map(|d| d.name().map_err(Into::into))
        .collect()
}

pub struct Output {
    pub _stream: Stream,
    pub error: Arc<Mutex<Option<String>>>,
}

pub fn start(name: &str, buffer: Arc<AudioPipe>) -> Result<Output> {
    let host = cpal::default_host();
    let device: Device = host
        .output_devices()?
        .find(|d| d.name().ok().as_deref() == Some(name))
        .context("Output device disappeared. Refresh devices and select it again.")?;
    let supported = device
        .supported_output_configs()?
        .find(|c| {
            c.min_sample_rate().0 <= SAMPLE_RATE
                && c.max_sample_rate().0 >= SAMPLE_RATE
                && matches!(
                    c.sample_format(),
                    SampleFormat::F32 | SampleFormat::I16 | SampleFormat::U16
                )
        })
        .context("Set the Windows output device to 48000 Hz in Sound settings")?
        .with_sample_rate(cpal::SampleRate(SAMPLE_RATE));
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let error = Arc::new(Mutex::new(None));
    let report = error.clone();
    let mut reader = buffer.reader()?;
    let channels = config.channels as usize;
    let on_error = move |e: cpal::StreamError| {
        *report.lock().unwrap() = Some(e.to_string());
    };
    let stream = match format {
        SampleFormat::F32 => device.build_output_stream(
            &config,
            move |out: &mut [f32], _| {
                reader.fill(out, channels, |s| s as f32 / 32768.0);
            },
            on_error,
            None,
        )?,
        SampleFormat::I16 => device.build_output_stream(
            &config,
            move |out: &mut [i16], _| {
                reader.fill(out, channels, |s| s);
            },
            on_error,
            None,
        )?,
        SampleFormat::U16 => device.build_output_stream(
            &config,
            move |out: &mut [u16], _| {
                reader.fill(out, channels, |s| (s as i32 + 32768) as u16);
            },
            on_error,
            None,
        )?,
        _ => bail!("Unsupported sample format"),
    };
    stream.play()?;
    Ok(Output {
        _stream: stream,
        error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use oddlymic_core::{protocol::Session, FRAME_SAMPLES};
    use std::{
        net::{TcpListener, TcpStream},
        thread,
        time::{Duration, Instant},
    };

    /// Explicit opt-in: reads only the VB-CABLE recording endpoint, never a real microphone.
    #[test]
    #[ignore = "requires installed VB-CABLE; temporarily sends a synthetic tone to the virtual cable"]
    fn encrypted_audio_reaches_virtual_microphone() {
        let output_name = "CABLE Input (VB-Audio Virtual Cable)";
        let input_name = "CABLE Output (VB-Audio Virtual Cable)";
        let input = cpal::default_host()
            .input_devices()
            .unwrap()
            .find(|d| d.name().ok().as_deref() == Some(input_name))
            .expect("VB-CABLE recording endpoint required");
        let config = input
            .supported_input_configs()
            .unwrap()
            .find(|c| {
                c.min_sample_rate().0 <= SAMPLE_RATE
                    && c.max_sample_rate().0 >= SAMPLE_RATE
                    && c.sample_format() == SampleFormat::F32
            })
            .expect("VB-CABLE must offer 48 kHz float input")
            .with_sample_rate(cpal::SampleRate(SAMPLE_RATE));
        let channels = config.channels() as usize;
        let recorded = Arc::new(Mutex::new(Vec::<f32>::with_capacity(240_000)));
        let capture = recorded.clone();
        let input_errors = Arc::new(Mutex::new(Vec::<String>::new()));
        let errors = input_errors.clone();
        let input_stream = input
            .build_input_stream(
                &config.into(),
                move |data: &[f32], _| {
                    let mut samples = capture.lock().unwrap();
                    for frame in data.chunks(channels) {
                        if samples.len() < 240_000 {
                            samples.push(frame[0]);
                        }
                    }
                },
                move |e| errors.lock().unwrap().push(e.to_string()),
                None,
            )
            .unwrap();
        input_stream.play().unwrap();
        let buffer = Arc::new(AudioPipe::default());
        let output = start(output_name, buffer.clone()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let key = [71; 32];
        let received = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut session = Session::handshake(&mut socket, &key, false).unwrap();
            for _ in 0..250 {
                let frame = session.receive(&mut socket).unwrap();
                buffer.push(&frame);
            }
        });
        let mut socket = TcpStream::connect(address).unwrap();
        socket.set_nodelay(true).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut session = Session::handshake(&mut socket, &key, true).unwrap();
        let start = Instant::now();
        for index in 0..250 {
            let frame = std::array::from_fn(|i| {
                let phase = (index * FRAME_SAMPLES + i) as f32 * 440.0 * std::f32::consts::TAU
                    / SAMPLE_RATE as f32;
                (phase.sin() * 8000.0) as i16
            });
            session.send(&mut socket, &frame).unwrap();
            thread::sleep(
                (start + Duration::from_millis((index as u64 + 1) * 10))
                    .saturating_duration_since(Instant::now()),
            );
        }
        received.join().unwrap();
        thread::sleep(Duration::from_millis(300));
        drop(input_stream);
        assert!(input_errors.lock().unwrap().is_empty());
        assert!(output.error.lock().unwrap().is_none());
        let samples = recorded.lock().unwrap();
        assert!(samples.len() >= 96_000, "Capture returned too little audio");
        // Inspect the middle second, after device startup and prefill have settled.
        let steady = &samples[48_000..96_000];
        let rms = (steady.iter().map(|s| s * s).sum::<f32>() / steady.len() as f32).sqrt();
        let crossings = steady
            .windows(2)
            .filter(|p| p[0] <= 0.0 && p[1] > 0.0)
            .count();
        println!(
            "VB-CABLE captured RMS={rms:.4}, frequency={crossings} Hz, total={} samples",
            samples.len()
        );
        assert!(
            (0.10..0.24).contains(&rms),
            "Unexpected virtual microphone amplitude: {rms}"
        );
        assert!(
            (425..455).contains(&crossings),
            "Virtual microphone does not contain the test tone: {crossings} Hz"
        );
    }
}
