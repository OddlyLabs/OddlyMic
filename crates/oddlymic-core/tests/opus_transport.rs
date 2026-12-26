use oddlymic_core::{
    codec::{self, OpusFrame, PacketEncoder, MAX_OPUS_BYTES, OPUS_SAMPLES},
    datagram::{DatagramSession, MediaFrame, Transport, DATAGRAM_BYTES},
    opus_timeline::OpusTimeline,
    sender::AudioSender,
    tcp::TcpCancellation,
    PcmFrame, FRAME_SAMPLES,
};
use std::{
    net::{TcpListener, TcpStream, UdpSocket},
    thread,
    time::{Duration, Instant},
};

fn input(index: u64) -> MediaFrame {
    MediaFrame {
        capture_sample: index * FRAME_SAMPLES as u64,
        pcm: std::array::from_fn(|i| {
            let t = (index * FRAME_SAMPLES as u64 + i as u64) as f64 / 48_000.0;
            let voice = (t * 170.0 * std::f64::consts::TAU).sin()
                + 0.35 * (t * 340.0 * std::f64::consts::TAU).sin()
                + 0.15 * (t * 510.0 * std::f64::consts::TAU).sin();
            (voice * 9000.0 * (0.65 + 0.35 * (t * 3.0 * std::f64::consts::TAU).sin())) as i16
        }),
    }
}

fn packets(count: usize) -> Vec<OpusFrame> {
    let mut encoder = PacketEncoder::new().unwrap();
    (0..count as u64 * 2)
        .filter_map(|i| encoder.push(input(i), 0, false).unwrap())
        .collect()
}

fn explicitly_reset_packet(first_index: u64) -> Vec<u8> {
    let pcm = |index| {
        let mut pcm = [0; OPUS_SAMPLES];
        pcm[..FRAME_SAMPLES].copy_from_slice(&input(index).pcm);
        pcm[FRAME_SAMPLES..].copy_from_slice(&input(index + 1).pcm);
        pcm
    };
    // Compare to libopus' explicit reset with the same prior configuration.
    // A newly allocated encoder need not make identical bandwidth choices.
    let mut reference = codec::encoder().unwrap();
    reference.reset_state().unwrap();
    reference.encode_vec(&pcm(0), MAX_OPUS_BYTES).unwrap();
    reference.reset_state().unwrap();
    reference
        .encode_vec(&pcm(first_index), MAX_OPUS_BYTES)
        .unwrap()
}

#[test]
fn capture_pause_discards_the_pending_opus_half_and_starts_fresh_history() {
    let mut encoder = PacketEncoder::new().unwrap();
    assert!(encoder.push(input(0), 0, false).unwrap().is_none());
    let before = encoder.push(input(1), 0, false).unwrap().unwrap();
    assert!(encoder.push(input(2), 0, false).unwrap().is_none());
    // Capture can stop briefly without reaching Android's two-second rebuild
    // timeout. Sample positions alone remain contiguous across this real gap.
    thread::sleep(Duration::from_millis(160));
    let resumed = encoder.push(input(3), 0, false).unwrap();
    assert!(
        resumed.is_none(),
        "Resuming capture joined an old half-packet: {resumed:?}"
    );
    let after = encoder.push(input(4), 0, false).unwrap().unwrap();
    assert_eq!(encoder.discarded, 1);
    assert_eq!(after.epoch, 3 * FRAME_SAMPLES as u64);
    assert_eq!(after.capture_sample, after.epoch);
    assert!(after.epoch > before.epoch);
    assert_eq!(
        after.data,
        explicitly_reset_packet(3),
        "Old codec history crossed the pause"
    );
}

#[test]
fn real_sender_starts_a_new_opus_epoch_after_capture_pauses() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let udp = UdpSocket::bind(address).unwrap();
    udp.set_nonblocking(true).unwrap();
    let mut sender = AudioSender::start_with_transport(address, [79; 32], Transport::Opus).unwrap();
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let socket = loop {
        if let Ok((socket, _)) = listener.accept() {
            break socket;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    };
    let mut session = DatagramSession::handshake_mode(
        socket,
        address.port(),
        &[79; 32],
        false,
        Transport::Opus,
        &TcpCancellation::default(),
    )
    .unwrap();
    while !sender.status().connected {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    fn receive(session: &mut DatagramSession, udp: &UdpSocket) -> OpusFrame {
        let until = Instant::now() + Duration::from_secs(3);
        let mut wire = [0; DATAGRAM_BYTES];
        loop {
            session.poll().unwrap();
            match udp.recv_from(&mut wire) {
                Ok((size, peer)) => {
                    assert_eq!(peer, session.peer());
                    return session.decode_opus(&wire[..size]).unwrap();
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => panic!("UDP receive failed: {error}"),
            }
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(2));
        }
    }
    sender.submit(input(0).pcm);
    sender.submit(input(1).pcm);
    let before = receive(&mut session, &udp);
    assert_eq!(before.epoch, 0);
    // A complete packet proves encoder work has already happened. A pause must
    // reset history even when there is no partial frame left to discard.
    thread::sleep(Duration::from_millis(160));
    sender.submit(input(2).pcm);
    sender.submit(input(3).pcm);
    let after = receive(&mut session, &udp);
    assert_eq!(after.epoch, 2 * FRAME_SAMPLES as u64);
    assert_eq!(after.capture_sample, after.epoch);
    assert_eq!(after.data, explicitly_reset_packet(2));
    let until = Instant::now() + Duration::from_secs(1);
    while sender.status().frames_sent != 4 {
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(sender.status().dropped_frames, 0);
    sender.stop();
}

fn pair(transport: Transport) -> (DatagramSession, DatagramSession) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let worker = thread::spawn(move || {
        DatagramSession::handshake_mode(
            listener.accept().unwrap().0,
            31001,
            &[77; 32],
            false,
            transport,
            &TcpCancellation::default(),
        )
        .unwrap()
    });
    let sender = DatagramSession::handshake_mode(
        TcpStream::connect(address).unwrap(),
        31002,
        &[77; 32],
        true,
        transport,
        &TcpCancellation::default(),
    )
    .unwrap();
    (sender, worker.join().unwrap())
}

#[test]
fn opus_wire_authenticates_mode_generation_mute_and_payload_before_replay_commit() {
    let (mut sender, mut receiver) = pair(Transport::Opus);
    let packets = packets(2);
    let first = sender.encode_opus(&packets[0]).unwrap();
    let second = sender.encode_opus(&packets[1]).unwrap();
    for offset in [0, 8, 17, 25, 26, first.len() - 1] {
        let mut forged = first.clone();
        forged[offset] ^= 1;
        assert!(
            receiver.decode_opus(&forged).is_err(),
            "tampered byte {offset}"
        );
    }
    assert!(receiver.decode_opus(&first[..first.len() - 1]).is_err());
    assert!(receiver.decode_opus(&vec![0; DATAGRAM_BYTES + 1]).is_err());
    assert_eq!(receiver.decode_opus(&second).unwrap().data, packets[1].data);
    assert_eq!(receiver.decode_opus(&first).unwrap().data, packets[0].data);
    assert!(receiver.decode_opus(&first).is_err());
    assert!(sender.encode(0, &[0; FRAME_SAMPLES]).is_err());
    let (_, mut other) = pair(Transport::Opus);
    assert!(other.decode_opus(&first).is_err());
    let (_, mut pcm) = pair(Transport::Udp);
    assert!(pcm.decode_opus(&first).is_err());
    for i in 2..132 {
        let mut frame = packets[0].clone();
        frame.capture_sample = i * OPUS_SAMPLES as u64;
        let wire = sender.encode_opus(&frame).unwrap();
        receiver.decode_opus(&wire).unwrap();
    }
    assert!(receiver.decode_opus(&second).is_err());
}

#[test]
fn opus_and_pcm_handshakes_never_downgrade_when_modes_differ() {
    for (local, remote) in [
        (Transport::Opus, Transport::Udp),
        (Transport::Udp, Transport::Opus),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            DatagramSession::handshake_mode(
                listener.accept().unwrap().0,
                31001,
                &[77; 32],
                false,
                remote,
                &TcpCancellation::default(),
            )
            .is_err()
        });
        assert!(DatagramSession::handshake_mode(
            TcpStream::connect(address).unwrap(),
            31002,
            &[77; 32],
            true,
            local,
            &TcpCancellation::default()
        )
        .is_err());
        assert!(server.join().unwrap());
    }
}

#[test]
fn reordered_opus_decodes_identically_to_capture_order_and_uses_less_payload() {
    let packets = packets(100);
    let bytes: usize = packets.iter().map(|p| p.data.len()).sum();
    assert!(
        bytes < 100 * OPUS_SAMPLES * 2 / 8,
        "voice payload exceeds one eighth of PCM"
    );
    assert!(packets.iter().all(|p| p.data.len() <= MAX_OPUS_BYTES));
    let mut reference = codec::decoder().unwrap();
    let mut expected = Vec::new();
    for packet in &packets {
        let mut pcm = [0; OPUS_SAMPLES];
        assert_eq!(
            reference.decode(&packet.data, &mut pcm, false).unwrap(),
            OPUS_SAMPLES
        );
        expected.extend(pcm);
    }
    assert!(expected.iter().any(|s| s.abs() > 1000));
    let mut actual = Vec::new();
    let mut timeline = OpusTimeline::new().unwrap();
    let now = Instant::now();
    for (i, chunk) in packets.chunks(2).enumerate() {
        let at = now + Duration::from_millis(i as u64 * 40);
        for packet in chunk.iter().rev() {
            timeline.push(packet.clone(), at).unwrap();
        }
        timeline
            .drain(at + Duration::from_millis(20), |pcm| actual.extend(pcm))
            .unwrap();
    }
    assert_eq!(actual, expected, "decoder was advanced in arrival order");
    assert_eq!(timeline.stats.lost, 0);
    assert_eq!(timeline.stats.reordered, 50);
    eprintln!("Synthetic voice: {bytes} Opus payload bytes vs {} PCM bytes; not a network/latency benchmark", 100 * OPUS_SAMPLES * 2);
}

#[test]
fn burst_loss_uses_plc_then_successor_fec_without_consuming_the_successor_twice() {
    let packets = packets(12);
    assert!(
        codec::has_fec(&packets[6].data).unwrap(),
        "synthetic voice must exercise real in-band FEC"
    );
    let mut reference = codec::decoder().unwrap();
    let mut expected = Vec::new();
    for i in 0..packets.len() {
        let mut pcm = [0; OPUS_SAMPLES];
        let (data, fec): (&[u8], bool) = match i {
            4 => (&[], false),
            5 => (&packets[6].data, true),
            _ => (&packets[i].data, false),
        };
        reference.decode(data, &mut pcm, fec).unwrap();
        expected.extend(pcm);
    }
    let mut timeline = OpusTimeline::new().unwrap();
    let mut actual = Vec::new();
    let now = Instant::now();
    for (i, packet) in packets.iter().enumerate() {
        if i == 4 || i == 5 {
            continue;
        }
        let at = now + Duration::from_millis(i as u64 * 20);
        timeline.push(packet.clone(), at).unwrap();
        timeline.drain(at, |pcm| actual.extend(pcm)).unwrap();
    }
    timeline
        .drain(now + Duration::from_secs(1), |pcm| actual.extend(pcm))
        .unwrap();
    assert_eq!(actual, expected);
    assert_eq!(
        (
            timeline.stats.lost,
            timeline.stats.plc,
            timeline.stats.fec,
            timeline.stats.decode_errors
        ),
        (2, 1, 1, 0)
    );
    timeline
        .push(packets[4].clone(), now + Duration::from_secs(1))
        .unwrap();
    assert_eq!(timeline.stats.late, 1);
}

#[test]
fn no_fec_falls_back_to_plc_and_long_outage_discards_backlog() {
    let mut encoder = codec::encoder().unwrap();
    encoder.set_inband_fec(false).unwrap();
    let mut data = vec![0; MAX_OPUS_BYTES];
    let size = encoder.encode(&[1000; OPUS_SAMPLES], &mut data).unwrap();
    data.truncate(size);
    assert!(!codec::has_fec(&data).unwrap());
    let frame = |i| OpusFrame {
        epoch: 0,
        capture_sample: i * OPUS_SAMPLES as u64,
        muted: false,
        data: data.clone(),
    };
    let now = Instant::now();
    let mut output = Vec::new();
    let mut timeline = OpusTimeline::new().unwrap();
    timeline.push(frame(0), now).unwrap();
    timeline
        .drain(now + Duration::from_millis(20), |pcm| output.extend(pcm))
        .unwrap();
    timeline
        .push(frame(2), now + Duration::from_millis(40))
        .unwrap();
    timeline
        .drain(now + Duration::from_millis(40), |pcm| output.extend(pcm))
        .unwrap();
    timeline
        .drain(now + Duration::from_millis(60), |pcm| output.extend(pcm))
        .unwrap();
    assert_eq!(
        (timeline.stats.lost, timeline.stats.plc, timeline.stats.fec),
        (1, 1, 0)
    );
    timeline
        .push(frame(100_000), now + Duration::from_millis(80))
        .unwrap();
    timeline
        .push(frame(3), now + Duration::from_millis(80))
        .unwrap();
    timeline
        .drain(now + Duration::from_millis(100), |pcm| output.extend(pcm))
        .unwrap();
    assert_eq!(output.len(), 4 * OPUS_SAMPLES);
    assert_eq!((timeline.stats.resyncs, timeline.stats.late), (1, 1));
}

#[test]
fn mute_and_capture_gaps_reset_half_packets_and_receiver_history() {
    let mut encoder = PacketEncoder::new().unwrap();
    assert!(encoder.push(input(0), 0, false).unwrap().is_none());
    let before = encoder.push(input(1), 0, false).unwrap().unwrap();
    assert!(encoder.push(input(2), 0, false).unwrap().is_none());
    assert!(encoder.push(input(3), 1, true).unwrap().is_none());
    let muted = encoder.push(input(4), 1, true).unwrap().unwrap();
    assert_eq!(muted.epoch, 3 * FRAME_SAMPLES as u64);
    assert!(encoder.push(input(8), 1, true).unwrap().is_none());
    let after_gap = encoder.push(input(9), 1, true).unwrap().unwrap();
    assert_eq!(after_gap.epoch, 8 * FRAME_SAMPLES as u64);
    assert_eq!(encoder.discarded, 1);
    let now = Instant::now();
    let mut timeline = OpusTimeline::new().unwrap();
    timeline.push(before.clone(), now).unwrap(); // Pending speech must be invalidated.
    timeline.push(muted, now).unwrap();
    timeline.push(before, now).unwrap(); // Delayed previous generation must not return.
    let mut output = Vec::new();
    timeline
        .drain(now + Duration::from_millis(20), |pcm| output.extend(pcm))
        .unwrap();
    assert_eq!(output, vec![0; OPUS_SAMPLES]);
    assert_eq!((timeline.stats.resyncs, timeline.stats.late), (1, 1));
    timeline
        .push(after_gap, now + Duration::from_millis(40))
        .unwrap();
    timeline
        .drain(now + Duration::from_millis(60), |pcm| output.extend(pcm))
        .unwrap();
    assert_eq!(output, vec![0; 2 * OPUS_SAMPLES]);
    assert!(encoder.push(input(9), 1, true).is_err());
}

#[test]
fn invalid_duration_channel_generation_and_oversized_payload_are_rejected() {
    let valid = packets(1).remove(0);
    let mut invalid = valid.clone();
    invalid.capture_sample += 1;
    assert!(invalid.validate().is_err());
    invalid = valid.clone();
    invalid.epoch = 480;
    assert!(invalid.validate().is_err());
    invalid = valid.clone();
    invalid.data = vec![0; MAX_OPUS_BYTES + 1];
    assert!(invalid.validate().is_err());
    invalid.data.clear();
    assert!(invalid.validate().is_err());
    let mut encoder = codec::encoder().unwrap();
    invalid.data = encoder
        .encode_vec(&[0; FRAME_SAMPLES], MAX_OPUS_BYTES)
        .unwrap();
    invalid.epoch = 0;
    assert!(invalid.validate().is_err());
    let mut stereo =
        opus::Encoder::new(48_000, opus::Channels::Stereo, opus::Application::Voip).unwrap();
    stereo
        .set_force_channels(Some(opus::Channels::Stereo))
        .unwrap();
    invalid.data = stereo
        .encode_vec(&[1000; OPUS_SAMPLES * 2], MAX_OPUS_BYTES)
        .unwrap();
    assert!(invalid.validate().is_err());
}

#[test]
fn real_opus_sender_reconnects_with_fresh_keys_continuing_capture_and_mute() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let udp = UdpSocket::bind(address).unwrap();
    udp.set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        let mut old: Option<Vec<u8>> = None;
        let mut last = 0;
        for round in 0..2 {
            let deadline = Instant::now() + Duration::from_secs(7);
            let socket = loop {
                if let Ok((socket, _)) = listener.accept() {
                    break socket;
                }
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(5));
            };
            let mut session = DatagramSession::handshake_mode(
                socket,
                address.port(),
                &[78; 32],
                false,
                Transport::Opus,
                &TcpCancellation::default(),
            )
            .unwrap();
            if let Some(old) = old.as_ref() {
                assert!(session.decode_opus(old).is_err());
            }
            let mut timeline = OpusTimeline::new().unwrap();
            let mut accepted = 0;
            let mut rendered = 0;
            let mut wire = [0; DATAGRAM_BYTES];
            while accepted < 6 || rendered < 4 {
                assert!(Instant::now() < deadline);
                session.poll().unwrap();
                if let Ok((size, peer)) = udp.recv_from(&mut wire) {
                    if peer != session.peer() {
                        continue;
                    }
                    let Ok(frame) = session.decode_opus(&wire[..size]) else {
                        continue;
                    };
                    assert!(frame.muted);
                    if round > 0 {
                        assert!(frame.capture_sample > last);
                    }
                    last = frame.capture_sample;
                    timeline.push(frame, Instant::now()).unwrap();
                    accepted += 1;
                    old = Some(wire[..size].to_vec());
                }
                timeline
                    .drain(Instant::now(), |pcm: PcmFrame| {
                        assert!(pcm.iter().all(|s| *s == 0));
                        rendered += 1;
                    })
                    .unwrap();
            }
        }
    });
    let mut sender = AudioSender::start_config(
        oddlymic_core::sender::SenderConfig {
            address: Some(address),
            transport: Transport::Opus,
            discovery: None,
            muted: true,
        },
        [78; 32],
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(16);
    let mut i = 0;
    while !server.is_finished() && Instant::now() < deadline {
        sender.submit(input(i).pcm);
        i += 1;
        thread::sleep(Duration::from_millis(10));
    }
    sender.stop();
    assert!(server.is_finished());
    server.join().unwrap();
    assert!(sender.status().reconnects >= 1);
}
