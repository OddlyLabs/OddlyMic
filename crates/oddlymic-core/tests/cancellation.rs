use oddlymic_core::{datagram::Transport, sender::AudioSender};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[test]
fn stop_interrupts_tcp_and_udp_handshakes_waiting_for_a_response() {
    for transport in [Transport::Tcp, Transport::Udp, Transport::Opus] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut header = [0; 2];
            socket.read_exact(&mut header).unwrap();
            let mut handshake = vec![0; u16::from_be_bytes(header) as usize];
            socket.read_exact(&mut handshake).unwrap();
            // The real sender is now waiting for the peer's handshake response.
            ready_tx.send(()).unwrap();
            let mut byte = [0];
            assert_eq!(
                socket.read(&mut byte).unwrap(),
                0,
                "Stopping did not close TCP"
            );
        });
        let mut sender = AudioSender::start_with_transport(address, [45; 32], transport).unwrap();
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let started = Instant::now();
        sender.stop();
        let elapsed = started.elapsed();
        server.join().unwrap();
        eprintln!("{transport:?}: stopped while awaiting handshake in {elapsed:?}");
        assert!(
            elapsed < Duration::from_millis(750),
            "{transport:?} stop waited for the handshake timeout: {elapsed:?}"
        );
        assert!(!sender.status().connected);
        assert_eq!(
            sender.status().reconnects,
            0,
            "intentional stop must not be reported as a reconnect"
        );
    }
}

#[test]
fn slow_handshake_bytes_do_not_extend_the_reconnect_deadline() {
    for transport in [Transport::Tcp, Transport::Udp, Transport::Opus] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let mut header = [0; 2];
            socket.read_exact(&mut header).unwrap();
            let mut handshake = vec![0; u16::from_be_bytes(header) as usize];
            socket.read_exact(&mut handshake).unwrap();
            socket.write_all(&80u16.to_be_bytes()).unwrap();
            ready_tx.send(()).unwrap();
            // Every individual receive makes progress within the old two-second
            // socket timeout, but the full record would take over five seconds.
            for _ in 0..80 {
                if socket.write_all(&[0]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(75));
            }
        });
        let mut sender = AudioSender::start_with_transport(address, [46; 32], transport).unwrap();
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let start = Instant::now();
        while sender.status().reconnects == 0 && start.elapsed() < Duration::from_millis(3200) {
            thread::sleep(Duration::from_millis(10));
        }
        let elapsed = start.elapsed();
        let retried = sender.status().reconnects != 0;
        sender.stop();
        server.join().unwrap();
        eprintln!("{transport:?}: incomplete trickled handshake rejected in {elapsed:?}");
        assert!(
            retried,
            "Partial {transport:?} handshake kept extending its timeout"
        );
        assert!(
            elapsed >= Duration::from_millis(1500),
            "Handshake failed before exercising the deadline"
        );
    }
}
