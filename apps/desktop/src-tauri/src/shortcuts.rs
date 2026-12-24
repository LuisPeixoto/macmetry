//! Running one of the person's own Shortcuts when an alert fires. Off unless a rule names one.
//!
//! Only `/usr/bin/shortcuts` is run, never a shell. The name goes as a single argument, has to be one that
//! `shortcuts list` gives back, and nothing is fed to the shortcut.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PROGRAM: &str = "/usr/bin/shortcuts";
const LIST_TIMEOUT: Duration = Duration::from_secs(10);
/// A shortcut still running after this is stopped.
const RUN_TIMEOUT: Duration = Duration::from_secs(60);
/// Far more than any list of names needs.
const MAX_OUTPUT: u64 = 256 * 1024;

/// Runs `program`, stopping it after `timeout`, and returns what it printed.
fn run_bounded(program: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Shortcuts could not be started: {e}"))?;
    // Read on its own thread, so a program that prints a lot cannot stall waiting for a reader.
    let out = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(out) = out {
            let mut limited = out.take(MAX_OUTPUT);
            let _ = limited.read_to_end(&mut bytes);
            let _ = std::io::copy(&mut limited.into_inner(), &mut std::io::sink());
        }
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(reader.join().unwrap_or_default()),
            Ok(Some(status)) => return Err(format!("Shortcuts ended with {status}.")),
            Ok(None) if started.elapsed() < timeout => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("The shortcut took too long and was stopped.".into());
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn names(output: &str) -> Vec<String> {
    output.lines().map(str::trim_end).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

fn list_with(program: &str) -> Result<Vec<String>, String> {
    Ok(names(&run_bounded(program, &["list"], LIST_TIMEOUT)?))
}

fn run_with(program: &str, name: &str) -> Result<(), String> {
    // A name starting with a dash would be read as an option.
    if name.starts_with('-') || !list_with(program)?.iter().any(|n| n == name) {
        return Err(format!("There is no shortcut called `{name}`."));
    }
    run_bounded(program, &["run", name], RUN_TIMEOUT).map(drop)
}

/// The names of the person's Shortcuts.
pub fn list() -> Result<Vec<String>, String> {
    list_with(PROGRAM)
}

/// Runs the shortcut called `name` and waits for it.
pub fn run(name: &str) -> Result<(), String> {
    run_with(PROGRAM, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in that lists two names and notes what it is asked to run.
    fn fake(dir: &std::path::Path) -> (String, std::path::PathBuf) {
        let (program, ran) = (dir.join("shortcuts"), dir.join("ran"));
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = list ]; then printf 'Night mode\\n-x\\n$(touch {0}/shell)\\n'; else echo \"$2\" > {1}; fi\n",
            dir.display(),
            ran.display()
        );
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        (program.display().to_string(), ran)
    }

    #[test]
    fn runs_only_a_listed_name_and_never_through_a_shell() {
        let dir = tempfile::tempdir().unwrap();
        let (program, ran) = fake(dir.path());
        assert!(run_with(&program, "Missing").is_err());
        assert!(run_with(&program, "-x").is_err(), "it would be read as an option");
        assert!(run_with(&program, "Night mode; rm x").is_err());
        assert!(!ran.exists());
        run_with(&program, "Night mode").unwrap();
        assert_eq!(std::fs::read_to_string(&ran).unwrap(), "Night mode\n");
        let odd = format!("$(touch {}/shell)", dir.path().display());
        run_with(&program, &odd).unwrap();
        assert!(!dir.path().join("shell").exists(), "the name is only ever text");
    }

    #[test]
    fn a_program_that_hangs_is_stopped() {
        let started = Instant::now();
        assert!(run_bounded("/bin/sleep", &["30"], Duration::from_millis(200)).is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
