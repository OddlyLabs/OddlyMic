//! Virtual capture/output clocks; synthetic PCM, no sleep or audio hardware.
use oddlymic_core::{buffer::PlaybackBuffer, FRAME_SAMPLES};

const RATE: u64 = 48_000;

#[derive(Debug)]
struct Observation {
    dropped: u64,
    underruns: u64,
    unexpected_silence: u64,
    min_queue: usize,
    max_queue: usize,
    final_ppm: f64,
}

fn simulate(batch: u64, seconds: u64, clock: impl Fn(u64) -> f64) -> Observation {
    let mut buffer = PlaybackBuffer::default();
    let mut packet = 0u64;
    let mut capture_time = 0.0;
    let mut arrival = 0.0;
    let mut result = Observation {
        dropped: 0,
        underruns: 0,
        unexpected_silence: 0,
        min_queue: usize::MAX,
        max_queue: 0,
        final_ppm: 0.0,
    };
    for tick in 0..RATE * seconds {
        if tick as f64 >= arrival {
            for _ in 0..batch {
                buffer.push(&[1234; FRAME_SAMPLES]);
            }
            packet += 1;
            capture_time +=
                (batch as usize * FRAME_SAMPLES) as f64 / (1.0 + clock(tick / RATE) / 1_000_000.0);
            // 0..3 ms deterministic packet jitter, as in the earlier 10 ms test.
            arrival = capture_time + ((packet * 73) % 145) as f64;
        }
        let sample = buffer.next_sample();
        if tick > RATE {
            result.unexpected_silence += u64::from(sample != 1234);
            result.min_queue = result.min_queue.min(buffer.queued_samples());
            result.max_queue = result.max_queue.max(buffer.queued_samples());
        }
    }
    result.dropped = buffer.dropped;
    result.underruns = buffer.underruns;
    result.final_ppm = buffer.drift_ppm();
    result
}

#[test]
#[ignore = "long virtual clock audit; run in release mode with --ignored"]
fn ten_and_twenty_ms_batches_track_thirty_minutes_of_independent_clocks() {
    for batch in [1, 2] {
        for ppm in [-1000.0, 0.0, 1000.0] {
            let result = simulate(batch, 1800, |_| ppm);
            println!("steady batch={batch} ppm={ppm}: {result:?}");
            assert_eq!(result.unexpected_silence, 0, "{result:?}");
            assert_eq!(result.dropped, 0, "{result:?}");
            assert_eq!(result.underruns, 0, "{result:?}");
            assert!(result.max_queue <= 10 * FRAME_SAMPLES);
            assert!((result.final_ppm - ppm).abs() < 120.0, "{result:?}");
        }
    }
}

#[test]
#[ignore = "long virtual clock audit; run in release mode with --ignored"]
fn twenty_ms_playback_remains_continuous_when_clock_drift_changes_direction() {
    for initial in [-1000.0, 1000.0] {
        let result = simulate(
            2,
            600,
            |second| if second < 300 { initial } else { -initial },
        );
        println!("direction switch initial={initial}: {result:?}");
        assert_eq!(result.unexpected_silence, 0, "{result:?}");
        assert_eq!(result.dropped, 0, "{result:?}");
        assert_eq!(result.underruns, 0, "{result:?}");
        assert!((result.final_ppm + initial).abs() < 120.0, "{result:?}");
    }
}

#[test]
#[ignore = "long virtual clock audit; run in release mode with --ignored"]
fn independent_clocks_preserve_a_synthetic_waveform_instead_of_only_constant_samples() {
    // A complete period avoids an expensive oscillator in the simulation loop.
    // 1 kHz is high enough to reveal skipped/repeated samples and hard splices.
    let tone: [i16; 48] = std::array::from_fn(|i| {
        (10_000.0 * (i as f64 * std::f64::consts::TAU / 48.0).sin()).round() as i16
    });
    let input = std::array::from_fn(|i| tone[i % tone.len()]);
    for batch in [1, 2] {
        for ppm in [-1000.0, 1000.0] {
            let mut queue = PlaybackBuffer::default();
            let interval = (batch * FRAME_SAMPLES) as f64 / (1.0 + ppm / 1_000_000.0);
            let mut packet = 0u64;
            let mut arrival = 0.0;
            let mut previous: Option<i16> = None;
            let mut largest_step = 0;
            let mut energy = 0.0;
            let mut crossings = 0u64;
            let mut measured = 0u64;
            for tick in 0..RATE * 300 {
                if tick as f64 >= arrival {
                    for _ in 0..batch {
                        queue.push(&input);
                    }
                    packet += 1;
                    arrival = packet as f64 * interval + ((packet * 73) % 145) as f64;
                }
                let sample = queue.next_sample();
                if tick >= RATE {
                    if let Some(previous) = previous {
                        largest_step =
                            largest_step.max((i32::from(sample) - i32::from(previous)).abs());
                        crossings += u64::from(previous <= 0 && sample > 0);
                    }
                    energy += f64::from(sample).powi(2);
                    measured += 1;
                    previous = Some(sample);
                }
            }
            let rms = (energy / measured as f64).sqrt();
            let frequency = crossings as f64 * RATE as f64 / measured as f64;
            println!("waveform batch={batch} ppm={ppm} rms={rms:.3} hz={frequency:.3} max_step={largest_step}");
            assert_eq!(queue.dropped, 0);
            assert_eq!(queue.underruns, 0);
            assert!(
                (7000.0..7100.0).contains(&rms),
                "Unexpected amplitude: {rms}"
            );
            assert!(
                (998.0..1002.0).contains(&frequency),
                "Unexpected frequency: {frequency}"
            );
            assert!(largest_step <= 1320, "Sample discontinuity: {largest_step}");
        }
    }
}

#[test]
#[ignore = "long virtual clock audit; run in release mode with --ignored"]
fn long_arrival_gap_re_primes_once_and_reconnect_clears_estimated_clock_and_history() {
    let mut buffer = PlaybackBuffer::default();
    let mut packet = 0u64;
    let mut arrival = 0.0;
    for tick in 0..RATE * 120 {
        if tick as f64 >= arrival {
            buffer.push(&[1234; FRAME_SAMPLES]);
            packet += 1;
            arrival = packet as f64 * FRAME_SAMPLES as f64 / 1.001;
        }
        buffer.next_sample();
    }
    assert!(
        buffer.drift_ppm() > 800.0,
        "Clock never converged before interruption"
    );
    for _ in 0..RATE {
        buffer.next_sample();
    }
    assert_eq!(
        buffer.underruns, 1,
        "One starvation must not count every silent sample"
    );
    assert_eq!(buffer.drift_ppm(), 0.0);
    buffer.push(&[2222; FRAME_SAMPLES]);
    buffer.push(&[2222; FRAME_SAMPLES]);
    assert_eq!(
        buffer.next_sample(),
        0,
        "Recovered stream skipped the prefill"
    );
    buffer.push(&[2222; FRAME_SAMPLES]);
    for _ in 0..FRAME_SAMPLES {
        assert_eq!(buffer.next_sample(), 2222);
    }
    let generation = buffer.generation();
    buffer.clear();
    assert_ne!(buffer.generation(), generation);
    assert_eq!(buffer.queued_samples(), 0);
    assert_eq!(buffer.drift_ppm(), 0.0);
    for _ in 0..FRAME_SAMPLES {
        assert_eq!(buffer.next_sample(), 0);
    }
    for _ in 0..3 {
        buffer.push(&[3333; FRAME_SAMPLES]);
    }
    for _ in 0..FRAME_SAMPLES {
        assert_eq!(buffer.next_sample(), 3333);
    }
}
