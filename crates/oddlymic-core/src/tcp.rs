//! Bounded TCP operations, with cancellation of the active socket.
//! A deadline covers a complete handshake or frame, including all short reads/writes.
use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

pub const OPERATION_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct TcpCancellation {
    cancelled: AtomicBool,
    active: Mutex<Option<TcpStream>>,
}

impl TcpCancellation {
    /// Permanent for this sender/receiver lifetime. No join, polling thread or async runtime.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        let active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(socket) = active.as_ref() {
            // A clone shares the connection. Also check the cancellation flag
            // between readiness waits where shutdown alone may not wake I/O.
            let _ = socket.shutdown(Shutdown::Both);
        }
    }

    fn check(&self) -> io::Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "TCP operation cancelled",
            ))
        } else {
            Ok(())
        }
    }
}

pub struct DeadlineIo<'a> {
    socket: &'a mut TcpStream,
    cancellation: &'a TcpCancellation,
    deadline: Instant,
    timeout: Duration,
}

impl<'a> DeadlineIo<'a> {
    pub fn new(
        socket: &'a mut TcpStream,
        cancellation: &'a TcpCancellation,
        timeout: Duration,
    ) -> io::Result<Self> {
        let deadline = next_deadline(timeout)?;
        socket.set_nonblocking(cfg!(windows))?;
        socket.set_nodelay(true)?;
        let mut active = cancellation
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Register and cancel under the same lock. A stop racing registration must
        // either reject it or shut down this exact connection, never miss the socket.
        cancellation.check()?;
        if active.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "TCP operation already active",
            ));
        }
        *active = Some(socket.try_clone()?);
        Ok(Self {
            socket,
            cancellation,
            deadline,
            timeout,
        })
    }

    /// Call only between complete protocol records, never after partial progress.
    pub fn begin(&mut self) -> io::Result<()> {
        self.cancellation.check()?;
        self.deadline = next_deadline(self.timeout)?;
        Ok(())
    }

    fn remaining(&self) -> io::Result<Duration> {
        self.cancellation.check()?;
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "TCP operation deadline exceeded",
            ))
        } else {
            Ok(remaining)
        }
    }

    // A blocking Winsock call can outlive shutdown on a clone. Only retry a
    // nonblocking WouldBlock, never a potentially partial timed-out write.
    #[cfg(windows)]
    fn transfer(
        &mut self,
        events: i16,
        mut operation: impl FnMut(&mut TcpStream) -> io::Result<usize>,
    ) -> io::Result<usize> {
        use std::os::windows::io::AsRawSocket;
        use windows_sys::Win32::Networking::WinSock::{WSAGetLastError, WSAPoll, WSAPOLLFD};

        loop {
            self.remaining()?;
            match operation(self.socket) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                result => {
                    self.remaining()?;
                    return result;
                }
            }
            let mut fd = WSAPOLLFD {
                fd: self.socket.as_raw_socket() as _,
                events,
                revents: 0,
            };
            let wait_ms = self.remaining()?.as_millis().clamp(1, 50) as i32;
            // SAFETY: fd describes a single live, borrowed socket for this call.
            if unsafe { WSAPoll(&mut fd, 1, wait_ms) } < 0 {
                // SAFETY: read the calling thread's Winsock error immediately.
                return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
            }
            // Timeout, readiness and hangup all recheck the same record budget
            // and cancellation before touching the socket again.
        }
    }
}

fn next_deadline(timeout: Duration) -> io::Result<Instant> {
    if timeout.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "TCP timeout must be positive",
        ));
    }
    Instant::now()
        .checked_add(timeout)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "TCP timeout is too large"))
}

impl Read for DeadlineIo<'_> {
    #[cfg(windows)]
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        use windows_sys::Win32::Networking::WinSock::POLLRDNORM;
        self.transfer(POLLRDNORM, |socket| socket.read(bytes))
    }

    #[cfg(not(windows))]
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.socket.set_read_timeout(Some(self.remaining()?))?;
        let count = self.socket.read(bytes)?;
        self.remaining()?;
        Ok(count)
    }
}

impl Write for DeadlineIo<'_> {
    #[cfg(windows)]
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        use windows_sys::Win32::Networking::WinSock::POLLWRNORM;
        self.transfer(POLLWRNORM, |socket| socket.write(bytes))
    }

    #[cfg(not(windows))]
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.socket.set_write_timeout(Some(self.remaining()?))?;
        let count = self.socket.write(bytes)?;
        self.remaining()?;
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.remaining()?;
        self.socket.flush()
    }
}

impl Drop for DeadlineIo<'_> {
    fn drop(&mut self) {
        let mut active = self
            .cancellation
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        active.take();
        #[cfg(windows)]
        let _ = self.socket.set_nonblocking(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        net::TcpListener,
        sync::{mpsc, Arc},
        thread,
    };

    fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        (client, server)
    }

    #[test]
    fn cancellation_wakes_a_blocked_reader() {
        let (mut client, _server) = pair();
        let cancellation = Arc::new(TcpCancellation::default());
        let worker_cancel = cancellation.clone();
        let (ready_tx, ready_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut io =
                DeadlineIo::new(&mut client, &worker_cancel, Duration::from_secs(10)).unwrap();
            ready_tx.send(()).unwrap();
            io.read_exact(&mut [0; 8])
        });
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        thread::sleep(Duration::from_millis(50));
        assert!(!worker.is_finished(), "Reader did not wait for the peer");
        let start = Instant::now();
        cancellation.cancel();
        assert!(worker.join().unwrap().is_err());
        assert!(start.elapsed() < Duration::from_millis(750));
    }

    #[test]
    fn cancellation_wakes_a_writer_when_the_peer_stops_reading() {
        let (mut client, _server) = pair();
        let cancellation = Arc::new(TcpCancellation::default());
        let worker_cancel = cancellation.clone();
        let (ready_tx, ready_rx) = mpsc::channel();
        let worker = thread::spawn(move || -> io::Result<()> {
            let mut io = DeadlineIo::new(&mut client, &worker_cancel, Duration::from_secs(10))?;
            ready_tx.send(()).unwrap();
            // More than normal TCP socket buffers, without a large allocation.
            for _ in 0..4096 {
                io.write_all(&[1; 65536])?;
            }
            Ok(())
        });
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        thread::sleep(Duration::from_millis(100));
        assert!(!worker.is_finished(), "Write did not reach backpressure");
        let start = Instant::now();
        cancellation.cancel();
        assert!(worker.join().unwrap().is_err());
        assert!(start.elapsed() < Duration::from_millis(750));
    }

    #[test]
    fn partial_reads_share_a_deadline_and_whole_records_can_restart_it() {
        let (mut client, mut server) = pair();
        let cancellation = TcpCancellation::default();
        let mut io =
            DeadlineIo::new(&mut client, &cancellation, Duration::from_millis(300)).unwrap();
        server.write_all(&[1, 2]).unwrap();
        let mut first = [0; 2];
        io.read_exact(&mut first).unwrap();
        assert_eq!(first, [1, 2]);
        thread::sleep(Duration::from_millis(350));
        server.write_all(&[3, 4]).unwrap();
        assert_eq!(
            io.read(&mut first).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        io.begin().unwrap();
        io.read_exact(&mut first).unwrap();
        assert_eq!(first, [3, 4]);
    }

    #[test]
    fn expired_writes_do_not_send_data_and_cancellation_cannot_be_reset() {
        let (mut client, mut server) = pair();
        server.set_nonblocking(true).unwrap();
        let cancellation = TcpCancellation::default();
        let mut io =
            DeadlineIo::new(&mut client, &cancellation, Duration::from_millis(25)).unwrap();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(io.write(&[9]).unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert_eq!(
            server.read(&mut [0]).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        cancellation.cancel();
        assert_eq!(
            io.begin().unwrap_err().kind(),
            io::ErrorKind::ConnectionAborted
        );
        drop(io);
        assert!(DeadlineIo::new(&mut client, &cancellation, OPERATION_TIMEOUT).is_err());
    }

    #[test]
    fn dropping_a_registration_allows_reconnect_without_shutting_down_old_socket() {
        let (mut client, mut server) = pair();
        let (mut replacement, _peer) = pair();
        let cancellation = TcpCancellation::default();
        let io = DeadlineIo::new(&mut client, &cancellation, OPERATION_TIMEOUT).unwrap();
        assert!(DeadlineIo::new(&mut replacement, &cancellation, OPERATION_TIMEOUT).is_err());
        drop(io);
        let _replacement_io =
            DeadlineIo::new(&mut replacement, &cancellation, OPERATION_TIMEOUT).unwrap();
        cancellation.cancel();
        client.write_all(&[7]).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut byte = [0];
        server.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [7], "A later stop shut down an unregistered socket");
    }

    #[test]
    fn fragmented_valid_records_complete_within_one_deadline() {
        let (mut client, mut server) = pair();
        let worker = thread::spawn(move || {
            for byte in 0..32 {
                server.write_all(&[byte]).unwrap();
                thread::sleep(Duration::from_millis(2));
            }
        });
        let cancellation = TcpCancellation::default();
        let mut io = DeadlineIo::new(&mut client, &cancellation, OPERATION_TIMEOUT).unwrap();
        let mut bytes = [0; 32];
        io.read_exact(&mut bytes).unwrap();
        worker.join().unwrap();
        assert_eq!(bytes, std::array::from_fn(|i| i as u8));
    }
}
