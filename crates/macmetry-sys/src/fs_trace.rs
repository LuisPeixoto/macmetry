//! A full trace of file reads and writes, from `/usr/bin/fs_usage`.
//!
//! The trace needs administrator rights, so it is started through the password dialog of macOS itself: this program
//! never sees the password and installs nothing. Root writes to no file. Its output goes into a local socket that only
//! this process created, and only a peer running as root is accepted. Closing the socket ends the whole pipeline, and
//! `fs_usage` also stops by itself after [`MAX_SECONDS`].
//!
//! [`Parser`] is pure and tested with a capture from a real Mac.

use crate::error::{Result, SysError};
use macmetry_core::{FileEvent, FileOp, IoSource};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The longest one session runs.
pub const MAX_SECONDS: u32 = 600;
/// The longest line read from the trace.
const MAX_LINE: u64 = 8 * 1024;
/// The most open files remembered to give reads and writes their path.
const MAX_OPEN: usize = 8192;
/// How long the person has to type the password.
const PASSWORD_WAIT: Duration = Duration::from_secs(180);

/// Turns lines of `fs_usage -w -f filesys` into events.
///
/// Physical disk lines carry the path. System calls such as `read` carry only the file descriptor, so the parser
/// remembers what each `open` returned. The trace names a thread, not a process, so that memory is kept per process
/// name: two processes of the same name can be confused, and a file opened before the trace started has no path.
#[derive(Debug, Default)]
pub struct Parser {
    open: HashMap<(String, u32), String>,
}

/// A line split into its parts: time, call, everything in between, and the process name.
struct Line<'a> {
    time: &'a str,
    call: &'a str,
    body: &'a str,
    process: &'a str,
}

fn is_elapsed(token: &str) -> bool {
    token
        .split_once('.')
        .is_some_and(|(a, b)| !a.is_empty() && b.len() == 6 && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()))
}

fn split(line: &str) -> Option<Line<'_>> {
    let (head, tid) = line.trim_end().rsplit_once('.')?;
    if tid.is_empty() || !tid.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (time, rest) = head.trim_start().split_once(char::is_whitespace)?;
    let (call, rest) = rest.trim_start().split_once(char::is_whitespace)?;
    // The process name may contain spaces, so it is found after the last field that looks like an elapsed time.
    let (mut end, mut elapsed) = (rest.len(), None);
    for token in rest.rsplit(' ') {
        let start = end - token.len();
        if is_elapsed(token) {
            elapsed = Some((start, end));
            break;
        }
        end = start.saturating_sub(1);
    }
    let (start, end) = elapsed?;
    let tail = rest[end..].trim_start();
    let process = tail.strip_prefix("W ").unwrap_or(tail).trim_start();
    if process.is_empty() {
        return None;
    }
    Some(Line { time, call, body: rest[..start].trim(), process })
}

fn number(body: &str, key: &str) -> Option<u64> {
    let value = body.split_whitespace().find_map(|t| t.strip_prefix(key))?;
    match value.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => value.parse().ok(),
    }
}

/// The path of an `open`: whatever follows the flags in parentheses.
fn opened_path(body: &str) -> Option<&str> {
    let after = body.split_once('(')?.1.split_once(')')?.1.trim();
    // `openat` writes the directory descriptor before an absolute path: `[-2]//usr/lib`.
    let after = match after.strip_prefix('[').and_then(|a| a.split_once("]/")) {
        Some((_, path)) => path,
        None => after,
    };
    after.starts_with('/').then_some(after)
}

/// The path of a disk line: whatever follows the device.
fn disk_path(body: &str) -> Option<&str> {
    let device = &body[body.find("/dev/disk")?..];
    let path = device.split_once(char::is_whitespace)?.1.trim();
    (path.starts_with('/') && !path.starts_with("/dev/")).then_some(path)
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads one line. Returns an event when the line is a read or a write of a known file.
    pub fn push(&mut self, line: &str) -> Option<FileEvent> {
        let line = split(line)?;
        let call = line.call.split('[').next().unwrap_or_default().trim_end_matches("_nocancel");
        let event = |op, source, bytes, path: &str| {
            Some(FileEvent {
                time: line.time.to_string(),
                process: line.process.to_string(),
                op,
                source,
                bytes,
                path: path.to_string(),
            })
        };
        let fd = || number(line.body, "F=").and_then(|f| u32::try_from(f).ok());
        match call {
            "open" | "openat" | "guarded_open_np" => {
                if let (Some(fd), Some(path)) = (fd(), opened_path(line.body)) {
                    if self.open.len() >= MAX_OPEN {
                        self.open.clear();
                    }
                    self.open.insert((line.process.to_string(), fd), path.to_string());
                }
                None
            }
            "close" | "guarded_close_np" => {
                if let Some(fd) = fd() {
                    self.open.remove(&(line.process.to_string(), fd));
                }
                None
            }
            "read" | "pread" | "readv" | "write" | "pwrite" | "writev" | "guarded_write_np" | "guarded_pwrite_np" => {
                let path = self.open.get(&(line.process.to_string(), fd()?))?;
                let bytes = number(line.body, "B=").filter(|&b| b > 0)?;
                let op = if call.contains("write") { FileOp::Write } else { FileOp::Read };
                event(op, IoSource::Cache, bytes, path)
            }
            "RdData" | "PgIn" => event(FileOp::Read, IoSource::Disk, number(line.body, "B=")?, disk_path(line.body)?),
            "WrData" | "PgOut" => event(FileOp::Write, IoSource::Disk, number(line.body, "B=")?, disk_path(line.body)?),
            _ => None,
        }
    }
}

/// The shell command root runs. The socket path is the only part that varies, and it is checked first.
fn shell_command(socket: &str, seconds: u32) -> Result<String> {
    if socket.len() > 100 || !socket.bytes().all(|c| c.is_ascii_alphanumeric() || b"/_-.+".contains(&c)) {
        return Err(SysError::parse("the trace socket", "its path has characters that are not allowed"));
    }
    let seconds = seconds.clamp(1, MAX_SECONDS);
    Ok(format!("/usr/bin/fs_usage -w -e -f filesys -t {seconds} nc macmetry-desktop 2>&1 | /usr/bin/nc -U '{socket}'"))
}

/// The AppleScript that asks for the password. `prompt` is shown in the dialog.
fn applescript(command: &str, prompt: &str) -> String {
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "with timeout of {} seconds\ndo shell script \"{}\" with prompt \"{}\" with administrator privileges\nend timeout",
        MAX_SECONDS + PASSWORD_WAIT.as_secs() as u32,
        quote(command),
        quote(prompt)
    )
}

/// The user id at the other end of the socket.
fn peer_uid(stream: &UnixStream) -> Option<u32> {
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: the descriptor is an open socket and both pointers are writable.
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    (rc == 0).then_some(uid)
}

/// A private folder for the socket, removed when dropped.
struct SocketDir(PathBuf);

impl SocketDir {
    fn create() -> Result<Self> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let dir = std::env::temp_dir().join(format!("mm-trace-{}-{nanos}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|_| SysError::os("mkdir"))?;
        Ok(Self(dir))
    }
}

impl Drop for SocketDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0.join("s"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// Stops a running trace from another thread.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Why a trace ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// [`Stop::stop`] was called.
    Stopped,
    /// The time limit passed.
    TimeUp,
    /// The person closed the password dialog.
    Cancelled,
}

/// Waits for the root side to connect, or for the password dialog to end without it.
fn accept(listener: &UnixListener, child: &mut Child, stop: &Stop) -> Result<std::result::Result<UnixStream, End>> {
    listener.set_nonblocking(true).map_err(|_| SysError::os("fcntl"))?;
    let started = Instant::now();
    loop {
        if stop.is_stopped() {
            return Ok(Err(End::Stopped));
        }
        match listener.accept() {
            Ok((stream, _)) if peer_uid(&stream) == Some(0) => return Ok(Ok(stream)),
            // Anyone else who connects is dropped.
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
        if child.try_wait().ok().flatten().is_some() {
            let mut error = String::new();
            if let Some(stderr) = child.stderr.take() {
                let _ = stderr.take(4096).read_to_string(&mut error);
            }
            // -128 is AppleScript's "User canceled", whatever the language of the system.
            return if error.contains("-128") {
                Ok(Err(End::Cancelled))
            } else {
                Err(SysError::Os { call: "osascript", reason: error.trim().to_string() })
            };
        }
        if started.elapsed() > PASSWORD_WAIT {
            return Ok(Err(End::Cancelled));
        }
    }
}

/// Reads the trace until it ends or is stopped.
fn read_events(stream: UnixStream, stop: &Stop, sink: &mut dyn FnMut(FileEvent)) -> Result<End> {
    stream.set_nonblocking(false).map_err(|_| SysError::os("fcntl"))?;
    // A short timeout so a stop is noticed while the Mac is quiet.
    stream.set_read_timeout(Some(Duration::from_millis(200))).map_err(|_| SysError::os("setsockopt"))?;
    let mut reader = BufReader::new(stream);
    let mut parser = Parser::new();
    let mut buf = Vec::new();
    loop {
        if stop.is_stopped() {
            return Ok(End::Stopped);
        }
        match (&mut reader).take(MAX_LINE - buf.len() as u64).read_until(b'\n', &mut buf) {
            Ok(0) if buf.is_empty() => return Ok(End::TimeUp),
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf);
                if line.contains("Resource busy") && line.contains("ktrace") {
                    return Err(SysError::Os {
                        call: "fs_usage",
                        reason: "another tool is already tracing this Mac (Instruments, or a second trace)".into(),
                    });
                }
                if let Some(event) = parser.push(line.trim_end_matches('\n')) {
                    sink(event);
                }
                buf.clear();
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(SysError::Os { call: "read", reason: e.to_string() }),
        }
    }
}

/// Asks for the password, traces for at most `seconds`, and hands every read and write to `sink`. Blocks until the
/// trace ends.
pub fn run(seconds: u32, prompt: &str, stop: &Stop, sink: &mut dyn FnMut(FileEvent)) -> Result<End> {
    let dir = SocketDir::create()?;
    let socket: &Path = &dir.0.join("s");
    let listener = UnixListener::bind(socket).map_err(|_| SysError::os("bind"))?;
    let command = shell_command(&socket.to_string_lossy(), seconds)?;
    let mut child = Command::new("/usr/bin/osascript")
        .args(["-e", &applescript(&command, prompt)])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| SysError::os("osascript"))?;
    let result = match accept(&listener, &mut child, stop) {
        Ok(Ok(stream)) => read_events(stream, stop, sink),
        Ok(Err(end)) => Ok(end),
        Err(e) => Err(e),
    };
    // The socket is closed by now, which ends the pipeline; this only reaps our own `osascript`.
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPTURE: &str = include_str!("../tests/fixtures/intel-macpro7-1/fs_usage-filesys.txt");

    fn events(text: &str) -> Vec<FileEvent> {
        let mut parser = Parser::new();
        text.lines().filter_map(|l| parser.push(l)).collect()
    }

    #[test]
    fn reads_a_real_capture() {
        let found = events(CAPTURE);
        let probe = "/Users/demo/probe/fsprobe-known-file.bin";
        let has = |op, source| found.iter().any(|e| e.op == op && e.source == source && e.path == probe);
        assert!(has(FileOp::Write, IoSource::Cache), "the write system call");
        assert!(has(FileOp::Write, IoSource::Disk), "the write reaching the disk");
        assert!(has(FileOp::Read, IoSource::Cache), "a read, given its path by the open before it");
        let disk = found.iter().find(|e| e.source == IoSource::Disk && e.op == FileOp::Write).unwrap();
        assert_eq!((disk.bytes, disk.process.as_str()), (0x10_0000, "Python"));
        assert!(found.iter().any(|e| e.process == "Google Chrome He"), "a process name with spaces");
        assert!(found.iter().any(|e| e.path.ends_with("MacOS/editor") && e.op == FileOp::Read), "a page-in");
        assert!(found.iter().all(|e| !e.path.starts_with("/dev/") && e.bytes > 0), "no devices, no empty reads");
    }

    #[test]
    fn a_closed_descriptor_loses_its_path() {
        let text = "1:00:00.000001  open  F=3  (R___)  /a/b  0.000001  cat.1\n\
                    1:00:00.000002  close  F=3  0.000001  cat.1\n\
                    1:00:00.000003  read  F=3  B=0x10  0.000001  cat.1\n";
        assert!(events(text).is_empty());
    }

    #[test]
    fn another_process_does_not_borrow_a_descriptor() {
        let text = "1:00:00.000001  open  F=3  (R___)  /a/b  0.000001  cat.1\n\
                    1:00:00.000002  read  F=3  B=0x10  0.000001  grep.2\n";
        assert!(events(text).is_empty());
    }

    #[test]
    fn reads_openat_and_nocancel_calls() {
        let text = "1:00:00.000001  openat  F=4  (R___)  [-2]//usr/lib/x y  0.000001 W My App.9\n\
                    1:00:00.000002  read_nocancel  F=4  B=0x20  0.000001  My App.9\n";
        let found = events(text);
        assert_eq!((found[0].path.as_str(), found[0].process.as_str()), ("/usr/lib/x y", "My App"));
    }

    #[test]
    fn junk_and_cut_lines_are_ignored() {
        for line in ["", "fs_usage: Resource busy", "1:00 read", "1:00 read F=3 B=zz 0.000001 a.1", "é.1", " .1"] {
            assert!(Parser::new().push(line).is_none(), "{line:?}");
        }
        // Every prefix of a real line must be safe to read.
        let line = CAPTURE.lines().next().unwrap();
        for end in 0..line.len() {
            let _ = Parser::new().push(line.get(..end).unwrap_or(""));
        }
    }

    #[test]
    fn the_open_file_memory_is_bounded() {
        let mut parser = Parser::new();
        for fd in 0..(MAX_OPEN + 10) {
            parser.push(&format!("1:00:00.000001  open  F={fd}  (R___)  /a  0.000001  x.1"));
        }
        assert!(parser.open.len() <= MAX_OPEN);
    }

    #[test]
    fn the_root_command_is_fixed_apart_from_the_socket() {
        let command = shell_command("/var/folders/a+b/T/mm-trace-1-2/s", 9_999).unwrap();
        assert!(command.starts_with("/usr/bin/fs_usage -w -e -f filesys -t 600 "), "{command}");
        assert!(command.ends_with("| /usr/bin/nc -U '/var/folders/a+b/T/mm-trace-1-2/s'"));
        for bad in ["/tmp/a'b", "/tmp/a b", "/tmp/$(id)", "/tmp/a;b", &"/x".repeat(60)] {
            assert!(shell_command(bad, 5).is_err(), "{bad}");
        }
    }

    #[test]
    fn quotes_cannot_leave_the_applescript_string() {
        let script = applescript("a \\ \"b\"", "say \"hi\"");
        assert!(script.contains(r#"do shell script "a \\ \"b\"" with prompt "say \"hi\"" with administrator"#));
    }

    /// Needs a person to type the password: `cargo test -p macmetry-sys -- --ignored traces_this_mac`.
    #[test]
    #[ignore]
    fn traces_this_mac() {
        let file = std::env::temp_dir().join("mm-trace-probe.bin");
        let stop = Stop::default();
        let (writer_stop, path) = (stop.clone(), file.clone());
        let writer = std::thread::spawn(move || {
            while !writer_stop.is_stopped() {
                let _ = std::fs::write(&path, vec![7u8; 1 << 20]);
                std::thread::sleep(Duration::from_millis(300));
            }
        });
        let mut seen = false;
        let started = Instant::now();
        let end = run(120, "macmetry test: trace disk activity.", &stop, &mut |e| {
            if e.path.ends_with("mm-trace-probe.bin") && e.op == FileOp::Write {
                seen = true;
                stop.stop();
            }
        });
        stop.stop();
        writer.join().unwrap();
        let _ = std::fs::remove_file(&file);
        assert_eq!(end.unwrap(), End::Stopped);
        assert!(seen, "the probe write was traced");
        assert!(started.elapsed() < Duration::from_secs(100));
    }
}
