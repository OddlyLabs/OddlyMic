use oddlymic_core::{protocol::Session, sender::AudioSender, FRAME_SAMPLES};
use std::{
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

fn accept_until(listener: &TcpListener, deadline: Instant) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    loop {
        match listener.accept() {
            Ok((socket, _)) => {
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                socket
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                return socket;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "Timed out waiting for reconnect");
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("Accept failed: {e}"),
        }
    }
}

#[test]
fn sender_reconnects_after_receiver_disconnect_and_stop_is_bounded() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let key = [91; 32];
    let address = listener.local_addr().unwrap();
    let (sent, received) = mpsc::channel();
    let producer_stop = Arc::new(AtomicBool::new(false));
    let producer_quit = producer_stop.clone();
    let producer = thread::spawn(move || {
        let mut sender = AudioSender::start(address, key).unwrap();
        while !producer_quit.load(Ordering::Acquire) {
            sender.submit([4321; FRAME_SAMPLES]);
            thread::sleep(Duration::from_millis(10));
        }
        let start = Instant::now();
        sender.stop();
        sent.send(start.elapsed()).unwrap();
    });
    // Drop each TCP connection; the same sender must perform a fresh handshake.
    for _ in 0..2 {
        let mut socket = accept_until(&listener, Instant::now() + Duration::from_secs(10));
        let mut session = Session::handshake(&mut socket, &key, false).unwrap();
        assert_eq!(session.receive(&mut socket).unwrap(), [4321; FRAME_SAMPLES]);
    }
    producer_stop.store(true, Ordering::Release);
    assert!(received.recv_timeout(Duration::from_secs(5)).unwrap() < Duration::from_secs(4));
    producer.join().unwrap();
}
