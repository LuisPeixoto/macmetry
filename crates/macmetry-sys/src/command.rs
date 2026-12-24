//! Running a tool of the system with fixed arguments, bounded in time and in how much it may say.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What `program` printed, or `None` when it cannot start, fails, takes too long or says more than `limit` bytes.
pub(crate) fn output(program: &str, args: &[&str], timeout: Duration, limit: u64) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Read while it runs: a child that fills the pipe would otherwise never finish.
    let pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        pipe.take(limit + 1).read_to_end(&mut out).ok().map(|_| out)
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < timeout => std::thread::sleep(Duration::from_millis(20)),
            _ => break None,
        }
    };
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let out = reader.join().ok()??;
    if !status?.success() || out.len() as u64 > limit {
        return None;
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    #[test]
    fn gives_up_on_what_is_slow_failing_missing_or_too_long() {
        assert_eq!(output("/bin/echo", &["hi"], WAIT, 16).as_deref(), Some("hi\n"));
        assert_eq!(output("/bin/sleep", &["5"], Duration::from_millis(100), 16), None);
        assert_eq!(output("/usr/bin/false", &[], WAIT, 16), None);
        assert_eq!(output("/no/such/tool", &[], WAIT, 16), None);
        assert_eq!(output("/bin/echo", &["a longer line than allowed"], WAIT, 8), None);
    }
}
