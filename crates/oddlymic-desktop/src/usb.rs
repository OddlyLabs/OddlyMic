//! Optional, bounded ADB reverse management. Never grants debugging authorization.
use anyhow::{bail, ensure, Context, Result};
use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub serial: String,
    pub state: String,
    pub model: String,
    pub transport_id: String,
}

fn devices(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() < 2 || fields[0] == "List" || fields[0].starts_with('*') {
                return None;
            }
            if !matches!(
                fields[1],
                "device" | "offline" | "unauthorized" | "recovery" | "sideload" | "no"
            ) {
                return None;
            }
            Some(Device {
                serial: fields[0].into(),
                state: fields[1].into(),
                model: fields
                    .iter()
                    .find_map(|f| f.strip_prefix("model:"))
                    .unwrap_or("")
                    .replace('_', " "),
                transport_id: fields
                    .iter()
                    .find_map(|f| f.strip_prefix("transport_id:"))
                    .unwrap_or("")
                    .into(),
            })
        })
        .collect()
}

pub fn adb_path(configured: &str) -> PathBuf {
    if !configured.trim().is_empty() {
        return PathBuf::from(configured.trim());
    }
    for name in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(root) = std::env::var_os(name) {
            let path = PathBuf::from(root).join("platform-tools/adb.exe");
            if path.is_file() {
                return path;
            }
        }
    }
    if let Some(root) = std::env::var_os("LOCALAPPDATA") {
        let path = PathBuf::from(root).join("Android/Sdk/platform-tools/adb.exe");
        if path.is_file() {
            return path;
        }
    }
    PathBuf::from(if cfg!(windows) { "adb.exe" } else { "adb" })
}

fn run_command(
    program: &std::path::Path,
    args: &[String],
    timeout: Duration,
    stop: &AtomicBool,
) -> Result<String> {
    ensure!(!stop.load(Ordering::Acquire), "ADB operation cancelled");
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .spawn()
        .context("Cannot launch ADB; set the path to Android platform-tools/adb.exe")?;
    #[cfg(windows)]
    {
        // Poll readable bytes instead of joining blocking pipe readers: an ADB
        // daemon or other descendant may inherit a pipe after the client exits.
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let started = Instant::now();
        let result = (|| -> Result<String> {
            loop {
                read_available(&mut stdout, &mut out)?;
                read_available(&mut stderr, &mut err)?;
                if let Some(exit) = child.try_wait()? {
                    read_available(&mut stdout, &mut out)?;
                    read_available(&mut stderr, &mut err)?;
                    ensure!(
                        exit.success(),
                        "ADB failed: {}",
                        String::from_utf8_lossy(&err).trim()
                    );
                    return Ok(String::from_utf8_lossy(&out).into_owned());
                }
                ensure!(
                    !stop.load(Ordering::Acquire) && started.elapsed() < timeout,
                    "ADB operation cancelled or timed out"
                );
                thread::sleep(Duration::from_millis(20));
            }
        })();
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    }
    #[cfg(not(windows))]
    {
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        // Drain pipes concurrently, but retain at most 64 KiB per stream.
        fn drain(mut input: impl Read) -> std::io::Result<Vec<u8>> {
            let mut saved = Vec::new();
            let mut chunk = [0; 4096];
            loop {
                let n = input.read(&mut chunk)?;
                if n == 0 {
                    return Ok(saved);
                }
                let keep = n.min(65_536usize.saturating_sub(saved.len()));
                saved.extend_from_slice(&chunk[..keep]);
            }
        }
        let out = thread::spawn(move || drain(stdout));
        let err = thread::spawn(move || drain(stderr));
        let started = Instant::now();
        let mut cancelled = false;
        let exit = loop {
            if let Some(exit) = child.try_wait()? {
                break exit;
            }
            if stop.load(Ordering::Acquire) || started.elapsed() >= timeout {
                cancelled = true;
                let _ = child.kill();
                break child.wait()?;
            }
            thread::sleep(Duration::from_millis(20));
        };
        let out = out
            .join()
            .map_err(|_| anyhow::anyhow!("ADB stdout reader stopped"))??;
        let err = err
            .join()
            .map_err(|_| anyhow::anyhow!("ADB stderr reader stopped"))??;
        ensure!(!cancelled, "ADB operation cancelled or timed out");
        ensure!(
            exit.success(),
            "ADB failed: {}",
            String::from_utf8_lossy(&err).trim()
        );
        Ok(String::from_utf8_lossy(&out).into_owned())
    }
}

#[cfg(windows)]
fn read_available(
    input: &mut (impl Read + std::os::windows::io::AsRawHandle),
    saved: &mut Vec<u8>,
) -> Result<()> {
    use windows_sys::Win32::{Foundation::ERROR_BROKEN_PIPE, System::Pipes::PeekNamedPipe};
    let mut chunk = [0; 4096];
    for _ in 0..16 {
        let mut available = 0;
        // No other reader consumes this handle, so reading at most the available
        // count is nonblocking even while the producer remains alive.
        if unsafe {
            PeekNamedPipe(
                input.as_raw_handle(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut available,
                std::ptr::null_mut(),
            )
        } == 0
        {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
                return Ok(());
            }
            return Err(error.into());
        }
        if available == 0 {
            return Ok(());
        }
        let count = input.read(&mut chunk[..(available as usize).min(4096)])?;
        ensure!(
            saved.len() + count <= 65_536,
            "ADB returned too much output; refusing to use a truncated device list"
        );
        saved.extend_from_slice(&chunk[..count]);
        if count == 0 {
            return Ok(());
        }
    }
    Ok(())
}

trait Adb {
    fn call(&mut self, args: &[String], stop: &AtomicBool) -> Result<String>;
}

struct ProcessAdb {
    program: PathBuf,
    timeout: Duration,
}
impl Adb for ProcessAdb {
    fn call(&mut self, args: &[String], stop: &AtomicBool) -> Result<String> {
        run_command(&self.program, args, self.timeout, stop)
    }
}

fn arguments(transport_id: &str, args: &[&str]) -> Vec<String> {
    ["-t", transport_id]
        .into_iter()
        .chain(args.iter().copied())
        .map(str::to_owned)
        .collect()
}

fn reverse_target(text: &str, remote: &str) -> Result<Option<String>> {
    let mut target = None;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let fields: Vec<_> = line.split_whitespace().collect();
        ensure!(
            fields.len() == 3,
            "Unexpected ADB reverse list; refusing to change mappings"
        );
        if fields[1] == remote {
            ensure!(
                target.is_none(),
                "Duplicate ADB reverse port; refusing to change mappings"
            );
            target = Some(fields[2].into());
        }
    }
    Ok(target)
}

#[derive(Clone, Default)]
pub struct Status {
    pub devices: Vec<Device>,
    pub ready: bool,
    pub message: String,
}

struct OwnedMapping {
    serial: String,
    transport_id: String,
}

struct Session {
    port: u16,
    owned: Option<OwnedMapping>,
}

impl Session {
    fn refresh(&mut self, adb: &mut impl Adb, serial: &str, stop: &AtomicBool) -> Result<Status> {
        let listing = devices(&adb.call(&["devices".into(), "-l".into()], stop)?);
        let mut status = Status {
            devices: listing,
            ready: false,
            message: String::new(),
        };
        if serial.is_empty() {
            status.message = "Select the phone to manage; other devices will be left alone.".into();
            return Ok(status);
        }
        let Some(device) = status.devices.iter().find(|d| d.serial == serial) else {
            self.owned = None; // A disconnected transport no longer owns a live mapping.
            status.message = "Waiting for the selected phone to reconnect".into();
            return Ok(status);
        };
        if device.state != "device" {
            self.owned = None;
            status.message = if device.state == "unauthorized" {
                "Unlock your phone and accept its USB debugging prompt.".into()
            } else {
                format!("Phone is {}; waiting for Android", device.state)
            };
            return Ok(status);
        }
        if self.owned.as_ref().is_some_and(|owned| {
            owned.serial != serial || owned.transport_id != device.transport_id
        }) {
            self.owned = None;
        }
        ensure!(
            device.transport_id.parse::<u64>().is_ok(),
            "ADB did not report a transport ID; update Android platform-tools"
        );
        let remote = format!("tcp:{}", self.port);
        let listing = adb.call(
            &arguments(&device.transport_id, &["reverse", "--list"]),
            stop,
        )?;
        match reverse_target(&listing, &remote)? {
            Some(target) if target == remote => {}
            Some(target) => {
                self.owned = None;
                bail!(
                    "Phone port {} is already mapped to {target}; choose another OddlyMic port",
                    self.port
                );
            }
            None => {
                adb.call(
                    &arguments(
                        &device.transport_id,
                        &["reverse", "--no-rebind", &remote, &remote],
                    ),
                    stop,
                )?;
                self.owned = Some(OwnedMapping {
                    serial: serial.into(),
                    transport_id: device.transport_id.clone(),
                });
                let verify = adb.call(
                    &arguments(&device.transport_id, &["reverse", "--list"]),
                    stop,
                )?;
                ensure!(
                    reverse_target(&verify, &remote)?.as_deref() == Some(remote.as_str()),
                    "ADB did not retain the requested mapping"
                );
            }
        }
        status.ready = true;
        status.message = format!(
            "USB/ADB ready. Use 127.0.0.1:{} on Android (TCP, discovery off).",
            self.port
        );
        Ok(status)
    }

    fn cleanup(&mut self, adb: &mut impl Adb) -> Result<()> {
        let Some(owned) = self.owned.take() else {
            return Ok(());
        };
        let stop = AtomicBool::new(false);
        let listing = devices(&adb.call(&["devices".into(), "-l".into()], &stop)?);
        if !listing.iter().any(|d| {
            d.serial == owned.serial && d.state == "device" && d.transport_id == owned.transport_id
        }) {
            return Ok(());
        }
        let remote = format!("tcp:{}", self.port);
        // Address the observed transport, so a reconnect between list/remove cannot
        // redirect cleanup to a new connection with the same serial number.
        let current = adb.call(
            &arguments(&owned.transport_id, &["reverse", "--list"]),
            &stop,
        )?;
        if reverse_target(&current, &remote)?.as_deref() == Some(remote.as_str()) {
            adb.call(
                &arguments(&owned.transport_id, &["reverse", "--remove", &remote]),
                &stop,
            )?;
        }
        Ok(())
    }
}

pub struct Manager {
    pub status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Manager {
    pub fn start(program: PathBuf, serial: String, port: u16) -> Result<Self> {
        ensure!(port != 0, "USB port must be 1..65535");
        ensure!(
            !serial.chars().any(char::is_whitespace),
            "Invalid ADB device serial"
        );
        let status = Arc::new(Mutex::new(Status {
            message: "Checking ADB devices…".into(),
            ..Status::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let report = status.clone();
        let quit = stop.clone();
        let worker = thread::Builder::new()
            .name("oddlymic-usb".into())
            .spawn(move || {
                let mut adb = ProcessAdb {
                    program,
                    timeout: Duration::from_secs(3),
                };
                let mut session = Session { port, owned: None };
                while !quit.load(Ordering::Acquire) {
                    match session.refresh(&mut adb, &serial, &quit) {
                        Ok(next) => *report.lock().unwrap() = next,
                        Err(error) => {
                            let mut state = report.lock().unwrap();
                            state.ready = false;
                            state.message = format!("USB retry: {error:#}");
                        }
                    }
                    for _ in 0..20 {
                        if quit.load(Ordering::Acquire) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
                // Each command remains bounded. Never remove mappings that predated this manager.
                adb.timeout = Duration::from_millis(500);
                if let Err(error) = session.cleanup(&mut adb) {
                    report.lock().unwrap().message =
                        format!("USB stopped; could not remove its mapping: {error:#}");
                }
            })?;
        Ok(Self {
            status,
            stop,
            worker: Some(worker),
        })
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct Fake {
        steps: VecDeque<(Vec<String>, &'static str)>,
    }
    impl Adb for Fake {
        fn call(&mut self, args: &[String], _: &AtomicBool) -> Result<String> {
            let (expected, output) = self.steps.pop_front().expect("Unexpected ADB mutation");
            assert_eq!(args, expected);
            Ok(output.into())
        }
    }
    fn list(output: &'static str) -> (Vec<String>, &'static str) {
        (vec!["devices".into(), "-l".into()], output)
    }
    fn call(args: &[&str], output: &'static str) -> (Vec<String>, &'static str) {
        (arguments("7", args), output)
    }
    const ONLINE: &str = "List of devices attached\nphone-A device model:Test_Phone transport_id:7\nphone-B device model:Other transport_id:8\n";

    #[test]
    fn reverse_manager_handles_authorization_disconnect_and_port_conflict() {
        let mut session = Session {
            port: 48763,
            owned: None,
        };
        let stop = AtomicBool::new(false);
        let mut adb = Fake {
            steps: VecDeque::from([
                list("List of devices attached\nphone-A unauthorized transport_id:7\n"),
                list(ONLINE),
                call(&["reverse", "--list"], "usb tcp:48763 tcp:9000\n"),
                list("List of devices attached\nphone-B device transport_id:8\n"),
            ]),
        };
        assert!(!session.refresh(&mut adb, "phone-A", &stop).unwrap().ready);
        assert!(session.refresh(&mut adb, "phone-A", &stop).is_err());
        assert!(!session.refresh(&mut adb, "phone-A", &stop).unwrap().ready);
        assert!(adb.steps.is_empty());
        assert!(reverse_target("malformed", "tcp:1").is_err());
    }

    #[test]
    fn reverse_manager_restores_mapping_and_cleans_only_owned_mapping() {
        let mut session = Session {
            port: 48763,
            owned: None,
        };
        let stop = AtomicBool::new(false);
        let mut adb = Fake {
            steps: VecDeque::from([
                list(ONLINE),
                call(&["reverse", "--list"], ""),
                call(&["reverse", "--no-rebind", "tcp:48763", "tcp:48763"], ""),
                call(&["reverse", "--list"], "usb tcp:48763 tcp:48763\n"),
                list(ONLINE),
                call(&["reverse", "--list"], "usb tcp:48763 tcp:48763\n"),
                list(ONLINE),
                call(&["reverse", "--list"], "usb tcp:48763 tcp:48763\n"),
                call(&["reverse", "--remove", "tcp:48763"], ""),
            ]),
        };
        assert!(session.refresh(&mut adb, "phone-A", &stop).unwrap().ready);
        assert!(session.refresh(&mut adb, "phone-A", &stop).unwrap().ready);
        session.cleanup(&mut adb).unwrap();
        assert!(adb.steps.is_empty());

        let mut adb = Fake {
            steps: VecDeque::from([
                list(ONLINE),
                call(&["reverse", "--list"], "usb tcp:48763 tcp:48763\n"),
            ]),
        };
        assert!(session.refresh(&mut adb, "phone-A", &stop).unwrap().ready);
        session.cleanup(&mut adb).unwrap(); // Existing mapping is retained; no remove call.
        assert!(adb.steps.is_empty());
    }

    #[test]
    fn reconnected_phone_gets_a_new_mapping_and_replaced_mapping_is_retained() {
        let mut session = Session {
            port: 48763,
            owned: None,
        };
        let stop = AtomicBool::new(false);
        let mut adb = Fake {
            steps: VecDeque::from([
                list(ONLINE),
                call(&["reverse", "--list"], ""),
                call(&["reverse", "--no-rebind", "tcp:48763", "tcp:48763"], ""),
                call(&["reverse", "--list"], "usb tcp:48763 tcp:48763\n"),
                list("List of devices attached\n"),
                list("List of devices attached\nphone-A device transport_id:9\n"),
                (arguments("9", &["reverse", "--list"]), ""),
                (
                    arguments("9", &["reverse", "--no-rebind", "tcp:48763", "tcp:48763"]),
                    "",
                ),
                (
                    arguments("9", &["reverse", "--list"]),
                    "usb tcp:48763 tcp:48763\n",
                ),
                list("List of devices attached\nphone-A device transport_id:9\n"),
                (
                    arguments("9", &["reverse", "--list"]),
                    "usb tcp:48763 tcp:9999\n",
                ),
            ]),
        };
        assert!(session.refresh(&mut adb, "phone-A", &stop).unwrap().ready);
        assert!(!session.refresh(&mut adb, "phone-A", &stop).unwrap().ready);
        assert!(session.refresh(&mut adb, "phone-A", &stop).unwrap().ready);
        session.cleanup(&mut adb).unwrap();
        assert!(adb.steps.is_empty());
    }

    #[test]
    fn cleanup_never_removes_a_mapping_from_a_replaced_transport() {
        let mut session = Session {
            port: 48763,
            owned: Some(OwnedMapping {
                serial: "phone-A".into(),
                transport_id: "7".into(),
            }),
        };
        let mut adb = Fake {
            steps: VecDeque::from([list(
                "List of devices attached\nphone-A device transport_id:9\n",
            )]),
        };
        session.cleanup(&mut adb).unwrap();
        assert!(adb.steps.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn adb_process_runner_cancels_stalled_commands_without_a_console() {
        let shell = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap()
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let start = Instant::now();
        assert!(run_command(
            &shell,
            &[
                "-NoProfile".into(),
                "-Command".into(),
                "Start-Sleep -Seconds 30".into()
            ],
            Duration::from_millis(200),
            &AtomicBool::new(false)
        )
        .is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
