use oddlymic_core::{
    datagram::{DatagramSession, Transport, DATAGRAM_BYTES},
    sender::AudioSender,
    FRAME_SAMPLES,
};
use std::{
    net::{TcpListener, UdpSocket},
    thread,
    time::{Duration, Instant},
};

#[test]
fn udp_sender_reconnects_with_fresh_keys_and_continuing_capture_time() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let udp = UdpSocket::bind(address).unwrap();
    udp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let server = thread::spawn(move || {
        let mut old_packet: Option<Vec<u8>> = None;
        let mut last_sample = 0;
        for round in 0..2 {
            let (socket, _) = listener.accept().unwrap();
            let mut session =
                DatagramSession::handshake(socket, address.port(), &[6; 32], false).unwrap();
            if let Some(old) = old_packet.as_ref() {
                assert!(session.decode(old).is_err());
            }
            let mut accepted = 0;
            let mut wire = [0; DATAGRAM_BYTES];
            let deadline = Instant::now() + Duration::from_secs(5);
            while accepted < 5 {
                assert!(Instant::now() < deadline);
                let (n, peer) = udp.recv_from(&mut wire).unwrap();
                if peer != session.peer() {
                    continue;
                }
                let Ok(frame) = session.decode(&wire[..n]) else {
                    continue;
                };
                assert_eq!(frame.pcm, [1234; FRAME_SAMPLES]);
                if round > 0 {
                    assert!(frame.capture_sample > last_sample);
                }
                last_sample = frame.capture_sample;
                accepted += 1;
                old_packet = Some(wire.to_vec());
                session.poll().unwrap();
            }
            // Closing control must make AudioSender reconnect, even if UDP writes still succeed.
        }
    });
    let mut sender = AudioSender::start_with_transport(address, [6; 32], Transport::Udp).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !server.is_finished() && Instant::now() < deadline {
        sender.submit([1234; FRAME_SAMPLES]);
        thread::sleep(Duration::from_millis(10));
    }
    sender.stop();
    assert!(
        server.is_finished(),
        "UDP reconnect did not complete: {}",
        sender.status().message
    );
    server.join().unwrap();
    assert!(sender.status().reconnects >= 1);
}
