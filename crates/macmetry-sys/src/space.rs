//! What the startup volume could give back: space macOS purges when needed, and local Time Machine snapshots.

use crate::cf::{CFTypeRef, Owned};
use serde::Serialize;
use std::ffi::c_void;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(alloc: CFTypeRef, path: *const u8, len: isize, is_dir: u8) -> CFTypeRef;
    fn CFURLCopyResourcePropertyForKey(url: CFTypeRef, key: CFTypeRef, value: *mut c_void, error: CFTypeRef) -> u8;
    static kCFURLVolumeAvailableCapacityKey: CFTypeRef;
    static kCFURLVolumeAvailableCapacityForImportantUsageKey: CFTypeRef;
}

fn capacity(url: &Owned, key: CFTypeRef) -> Option<u64> {
    let mut value: CFTypeRef = std::ptr::null();
    // SAFETY: `url` is a CFURL, `key` one of its resource keys and `value` a valid out pointer for an object.
    let ok = unsafe {
        CFURLCopyResourcePropertyForKey(url.as_ptr(), key, (&mut value as *mut CFTypeRef).cast(), std::ptr::null())
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: the call returns a new object the caller owns.
    unsafe { Owned::from_create(value) }?.to_value().as_u64()
}

/// The space the volume holding `/` would free if something important needed it, beyond what is free now.
pub fn purgeable() -> Option<u64> {
    // SAFETY: the path has the length passed, and the result is a new object.
    let url =
        unsafe { Owned::from_create(CFURLCreateFromFileSystemRepresentation(std::ptr::null(), b"/".as_ptr(), 1, 1)) }?;
    // SAFETY: constants exported by CoreFoundation.
    let (free, important) =
        unsafe { (kCFURLVolumeAvailableCapacityKey, kCFURLVolumeAvailableCapacityForImportantUsageKey) };
    let (free, important) = (capacity(&url, free)?, capacity(&url, important)?);
    // Zero for the important figure means the system did not work it out.
    (important > 0).then(|| important.saturating_sub(free))
}

/// The local snapshots, by date. macOS does not say how much space each one holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshots {
    pub count: u32,
    /// `2026-12-23` of the oldest and newest.
    pub oldest: Option<String>,
    pub newest: Option<String>,
}

/// Reads `tmutil listlocalsnapshotdates`, whose dates look like `2026-12-23-101010` under a header line.
pub fn snapshots_from(output: &str) -> Snapshots {
    let mut dates: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|l| {
            let b = l.as_bytes();
            b.len() == 17
                && b.iter()
                    .enumerate()
                    .all(|(i, c)| if matches!(i, 4 | 7 | 10) { *c == b'-' } else { c.is_ascii_digit() })
        })
        .collect();
    dates.sort_unstable();
    let day = |d: &&str| d[..10].to_string();
    Snapshots { count: dates.len() as u32, oldest: dates.first().map(day), newest: dates.last().map(day) }
}

/// Asks `tmutil`, giving up after a few seconds. `None` when it fails or does not answer.
pub fn snapshots() -> Option<Snapshots> {
    let mut child = Command::new("/usr/bin/tmutil")
        .args(["listlocalsnapshotdates", "/"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().ok()? {
            break status;
        }
        if started.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // The list is a few lines, far less than a pipe holds, so reading after exit cannot have blocked the child.
    let mut output = String::new();
    child.stdout.take()?.take(64 * 1024).read_to_string(&mut output).ok()?;
    status.success().then(|| snapshots_from(&output))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_snapshot_dates_and_skips_the_header() {
        let out = "Snapshot dates for disk /:\n2026-12-23-101010\n2026-12-20-090000\nnot-a-date-at-all\n";
        let found = snapshots_from(out);
        assert_eq!(
            (found.count, found.oldest.as_deref(), found.newest.as_deref()),
            (2, Some("2026-12-20"), Some("2026-12-23"))
        );
        assert_eq!(snapshots_from("Snapshot dates for disk /:\n").count, 0);
    }

    #[test]
    fn this_mac_answers() {
        assert!(snapshots().is_some());
        assert!(purgeable().is_none_or(|bytes| bytes < 1 << 50));
    }
}
