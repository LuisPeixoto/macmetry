//! Whether the screen is on, and the clock that keeps running while the Mac sleeps.

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayIsAsleep(display: u32) -> u32;
}

/// Whether the main display is lit.
pub fn is_on() -> bool {
    // SAFETY: neither call takes a pointer; an unknown display id is answered, not dereferenced.
    unsafe { CGDisplayIsAsleep(CGMainDisplayID()) == 0 }
}

/// Milliseconds since an arbitrary point, sleep included. Setting the time of day does not move it.
pub fn continuous_ms() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `time` is a valid out pointer.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_RAW, &mut time) } != 0 {
        return 0;
    }
    (time.tv_sec.max(0) as u64) * 1_000 + (time.tv_nsec.max(0) as u64) / 1_000_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_continuous_clock_runs() {
        let start = continuous_ms();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(continuous_ms() - start >= 20);
        let _ = is_on();
    }
}
