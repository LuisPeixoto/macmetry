//! Per-process CPU, memory, threads and disk I/O.
//!
//! Without root a program can read only its own user's processes: the kernel refuses the others with `EPERM`, and
//! those are skipped. Activity Monitor shows them through a privileged helper that macmetry does not have.

use crate::error::{Result, SysError};
use macmetry_core::apps::{AppReading, heaviest_apps};
use macmetry_core::rates::{per_second, process_cpu_percent};
use macmetry_core::{ProcessSample, app_of};
use std::collections::HashMap;
use std::ffi::CStr;
use std::time::{Duration, Instant};

/// Identifies a process across samples. The start time tells apart two processes that got the same pid in turn.
pub type ProcessKey = (i32, u64);

/// Cumulative figures for one process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessCounters {
    pub pid: i32,
    /// When the process started, in mach time units. Zero is allowed; it only weakens pid-reuse detection.
    pub start: u64,
    pub name: String,
    pub uid: u32,
    /// CPU time (user + system) in nanoseconds.
    pub cpu_ns: u64,
    /// Physical memory footprint in bytes, the figure Activity Monitor shows as "Memory".
    pub footprint: u64,
    pub threads: u32,
    pub disk_read: u64,
    pub disk_write: u64,
    pub ppid: i32,
    /// When the process started, in milliseconds since the Unix epoch.
    pub started_ms: u64,
    pub peak_footprint: u64,
    /// Times the process has woken the processor from idle.
    pub wakeups: u64,
    /// Energy used since it started, in nanojoules; stays 0 where the kernel does not count it.
    pub energy_nj: u64,
    pub translated: Option<bool>,
    pub path: Option<String>,
}

impl ProcessCounters {
    pub fn key(&self) -> ProcessKey {
        (self.pid, self.start)
    }
}

/// Converts mach time units to nanoseconds. On Intel one unit is one nanosecond; on Apple silicon it is 125/3.
pub fn mach_to_ns(ticks: u64, numer: u32, denom: u32) -> u64 {
    if denom == 0 {
        return ticks;
    }
    (u128::from(ticks) * u128::from(numer) / u128::from(denom)).min(u128::from(u64::MAX)) as u64
}

/// Turns two readings into rates. A process that has no earlier reading (just started, or its pid was reused) shows
/// 0 for the rates this time. Pure, so it is tested with made-up counters.
pub fn samples_from(
    previous: &HashMap<ProcessKey, ProcessCounters>,
    current: &[ProcessCounters],
    elapsed_ms: u64,
    mut user_name: impl FnMut(u32) -> String,
) -> Vec<ProcessSample> {
    // Where the kernel does not count energy every counter stays at zero, and then nothing is said about power.
    let counted = elapsed_ms > 0 && current.iter().any(|p| p.energy_nj > 0);
    current
        .iter()
        .map(|now| {
            let before = previous.get(&now.key());
            ProcessSample {
                pid: now.pid,
                name: now.name.clone(),
                user: user_name(now.uid),
                cpu_pct: before.map_or(0.0, |b| process_cpu_percent(b.cpu_ns, now.cpu_ns, elapsed_ms)),
                memory_bytes: now.footprint,
                threads: now.threads,
                disk_read_bps: before.map_or(0.0, |b| per_second(b.disk_read, now.disk_read, elapsed_ms)),
                disk_write_bps: before.map_or(0.0, |b| per_second(b.disk_write, now.disk_write, elapsed_ms)),
                ppid: now.ppid,
                started_ms: now.started_ms,
                cpu_time_ms: now.cpu_ns / 1_000_000,
                peak_memory_bytes: now.peak_footprint.max(now.footprint),
                wakeups_per_s: before.map_or(0.0, |b| per_second(b.wakeups, now.wakeups, elapsed_ms)),
                // Watts are joules per second: a nanojoule per millisecond is a microwatt.
                power_w: before
                    .filter(|_| counted)
                    .and_then(|b| now.energy_nj.checked_sub(b.energy_nj))
                    .map(|nj| nj as f64 / elapsed_ms as f64 / 1e6),
                translated: now.translated,
                app: now.path.as_deref().and_then(app_of).map(str::to_string),
                path: now.path.clone(),
            }
        })
        .collect()
}

fn list_pids() -> Result<Vec<i32>> {
    // SAFETY: a null buffer asks only for the number of processes.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 {
        return Err(SysError::os("proc_listallpids"));
    }
    // Room for processes that start between the two calls.
    let mut pids = vec![0i32; count as usize + 64];
    let size = (pids.len() * std::mem::size_of::<i32>()) as libc::c_int;
    // SAFETY: `pids` has `size` writable bytes.
    let filled = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
    if filled <= 0 {
        return Err(SysError::os("proc_listallpids"));
    }
    pids.truncate(filled as usize);
    pids.retain(|&p| p > 0);
    Ok(pids)
}

/// Where a process runs from, or `None` when the kernel does not say.
pub fn executable_path(pid: i32) -> Option<String> {
    let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: `buf` has the size passed.
    let len = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (len > 0).then(|| String::from_utf8_lossy(&buf[..len as usize]).into_owned())
}

/// The Mach CPU type of an x86_64 program.
const CPU_TYPE_X86_64: i32 = 0x0100_0007;
const PROC_PIDARCHINFO: libc::c_int = 19;

/// Whether an x86_64 program is being translated. Only Apple silicon runs such a program through Rosetta; on Intel
/// every process is native, so there is nothing to say.
fn translated(pid: i32) -> Option<bool> {
    if !cfg!(target_arch = "aarch64") {
        return None;
    }
    #[repr(C)]
    struct ArchInfo {
        cpu_type: i32,
        cpu_subtype: i32,
    }
    let mut info = ArchInfo { cpu_type: 0, cpu_subtype: 0 };
    let size = std::mem::size_of::<ArchInfo>() as libc::c_int;
    // SAFETY: `info` has `size` writable bytes and matches `struct proc_archinfo`.
    let got = unsafe { libc::proc_pidinfo(pid, PROC_PIDARCHINFO, 0, (&mut info as *mut ArchInfo).cast(), size) };
    (got == size).then_some(info.cpu_type == CPU_TYPE_X86_64)
}

fn executable_name(pid: i32, path: Option<&str>) -> String {
    if let Some(path) = path
        && let Some(name) = path.rsplit('/').next().filter(|n| !n.is_empty())
    {
        return name.to_string();
    }
    let mut short = [0u8; 64];
    // SAFETY: `short` has the size passed.
    let len = unsafe { libc::proc_name(pid, short.as_mut_ptr().cast(), short.len() as u32) };
    if len > 0 { String::from_utf8_lossy(&short[..len as usize]).into_owned() } else { format!("pid {pid}") }
}

/// `struct rusage_info_v6`, which the `libc` crate does not have. It starts as `rusage_info_v4`; the energy counter is
/// among what came after. The sizes are checked by a test against the system header.
#[repr(C)]
struct UsageV6 {
    v4: libc::rusage_info_v4,
    _before_energy: [u64; 5],
    energy_nj: u64,
    _after_energy: [u64; 15],
}

const RUSAGE_INFO_V6: libc::c_int = 6;

/// The resource usage of a process and its energy counter, or `None` when the kernel refuses.
fn usage_of(pid: i32) -> Option<(libc::rusage_info_v4, u64)> {
    // SAFETY: a zeroed `UsageV6` is a valid value of plain integers.
    let mut usage: UsageV6 = unsafe { std::mem::zeroed() };
    // SAFETY: `usage` is a writable `rusage_info_v6`, which is what the V6 flavor fills.
    let rc = unsafe { libc::proc_pid_rusage(pid, RUSAGE_INFO_V6, (&mut usage as *mut UsageV6).cast()) };
    if rc == 0 {
        return Some((usage.v4, usage.energy_nj));
    }
    // Only an older macOS, which does not know the flavor, is worth a second try.
    if std::io::Error::last_os_error().raw_os_error() != Some(libc::EINVAL) {
        return None;
    }
    // SAFETY: a zeroed `rusage_info_v4` is a valid value of plain integers.
    let mut usage: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    // SAFETY: `usage` is a writable `rusage_info_v4`, which is what the V4 flavor fills.
    let rc =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, (&mut usage as *mut libc::rusage_info_v4).cast()) };
    (rc == 0).then_some((usage, 0))
}

/// Reads one process, or `None` when the kernel refuses (another user's process) or it has already exited.
fn read_process(pid: i32, numer: u32, denom: u32) -> Option<ProcessCounters> {
    let (usage, energy_nj) = usage_of(pid)?;
    // SAFETY: a zeroed `proc_taskinfo` is a valid value of plain integers.
    let mut task: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let task_size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
    // SAFETY: `task` has `task_size` writable bytes.
    let got = unsafe {
        libc::proc_pidinfo(pid, libc::PROC_PIDTASKINFO, 0, (&mut task as *mut libc::proc_taskinfo).cast(), task_size)
    };
    let threads = if got == task_size { u32::try_from(task.pti_threadnum).unwrap_or(0) } else { 0 };

    // SAFETY: a zeroed `proc_bsdinfo` is a valid value of plain integers and arrays.
    let mut bsd: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let bsd_size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: `bsd` has `bsd_size` writable bytes.
    let got = unsafe {
        libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&mut bsd as *mut libc::proc_bsdinfo).cast(), bsd_size)
    };
    let uid = if got == bsd_size { bsd.pbi_uid } else { u32::MAX };

    let known = got == bsd_size;
    let path = executable_path(pid);
    Some(ProcessCounters {
        pid,
        start: usage.ri_proc_start_abstime,
        name: executable_name(pid, path.as_deref()),
        uid,
        cpu_ns: mach_to_ns(usage.ri_user_time.saturating_add(usage.ri_system_time), numer, denom),
        footprint: usage.ri_phys_footprint,
        threads,
        disk_read: usage.ri_diskio_bytesread,
        disk_write: usage.ri_diskio_byteswritten,
        ppid: if known { i32::try_from(bsd.pbi_ppid).unwrap_or(0) } else { 0 },
        started_ms: if known {
            bsd.pbi_start_tvsec.saturating_mul(1000).saturating_add(bsd.pbi_start_tvusec / 1000)
        } else {
            0
        },
        peak_footprint: usage.ri_lifetime_max_phys_footprint,
        wakeups: usage.ri_pkg_idle_wkups,
        energy_nj,
        translated: translated(pid),
        path,
    })
}

/// Reads one process now, or `None` when it is gone or belongs to another user.
pub fn read_one(pid: i32) -> Option<ProcessCounters> {
    // CPU time is not wanted here, so the time base does not matter.
    read_process(pid, 1, 1)
}

/// The name of a user, or the number when it has no name.
fn lookup_user(uid: u32) -> String {
    if uid == u32::MAX {
        return String::new();
    }
    let mut buf = vec![0 as libc::c_char; 1024];
    // SAFETY: a zeroed `passwd` is a valid value to be filled in.
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: all pointers are valid and `buf` has the length passed.
    let rc = unsafe { libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc == 0 && !out.is_null() {
        // SAFETY: on success `pw_name` points to a NUL-terminated string inside `buf`.
        return unsafe { CStr::from_ptr(pwd.pw_name) }.to_string_lossy().into_owned();
    }
    uid.to_string()
}

/// Reads every process the kernel lets this user see.
pub fn read_all() -> Result<Vec<ProcessCounters>> {
    let (numer, denom) = crate::mach::timebase();
    Ok(list_pids()?.into_iter().filter_map(|pid| read_process(pid, numer, denom)).collect())
}

/// Keeps the previous readings so each call returns rates since the last one.
pub struct ProcessCollector {
    previous: HashMap<ProcessKey, ProcessCounters>,
    users: HashMap<u32, String>,
}

impl ProcessCollector {
    pub fn new() -> Self {
        let previous = read_all().unwrap_or_default().into_iter().map(|p| (p.key(), p)).collect();
        Self { previous, users: HashMap::new() }
    }

    /// Every readable process, in no particular order. Use [`macmetry_core::top`] to sort and trim.
    pub fn sample(&mut self, elapsed_ms: u64) -> Result<Vec<ProcessSample>> {
        let current = read_all()?;
        let users = &mut self.users;
        let mut name_of = |uid: u32| users.entry(uid).or_insert_with(|| lookup_user(uid)).clone();
        let samples = samples_from(&self.previous, &current, elapsed_ms, &mut name_of);
        self.previous = current.into_iter().map(|p| (p.key(), p)).collect();
        Ok(samples)
    }
}

impl Default for ProcessCollector {
    fn default() -> Self {
        Self::new()
    }
}

/// How often what each app uses is recorded.
pub const APPS_EVERY: Duration = Duration::from_secs(60);
/// A gap longer than this (the Mac slept) is not one interval any more, so the reading is dropped.
const LONGEST_INTERVAL: Duration = Duration::from_secs(5 * 60);

/// Reads the processes once a minute, for the history of each app. It has its own counters, so CPU use and disk bytes
/// are averaged over the whole minute, however often the screen reads the processes.
pub struct AppRecorder {
    collector: ProcessCollector,
    last: Instant,
}

impl AppRecorder {
    pub fn new() -> Self {
        Self { collector: ProcessCollector::new(), last: Instant::now() }
    }

    /// The apps worth storing, when a minute has passed since the last time.
    pub fn due(&mut self) -> Option<Vec<AppReading>> {
        (self.last.elapsed() >= APPS_EVERY).then(|| self.read()).flatten()
    }

    /// Reads now, whatever the time since the last reading.
    pub fn read(&mut self) -> Option<Vec<AppReading>> {
        let elapsed = self.last.elapsed();
        self.last = Instant::now();
        match self.collector.sample(elapsed.as_millis() as u64) {
            Ok(all) if elapsed <= LONGEST_INTERVAL => Some(heaviest_apps(&all, elapsed.as_secs_f64())),
            Ok(_) => None,
            Err(e) => {
                tracing::warn!("apps: {e}");
                None
            }
        }
    }
}

impl Default for AppRecorder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters(pid: i32, start: u64, cpu_ns: u64, read: u64) -> ProcessCounters {
        ProcessCounters {
            pid,
            start,
            name: format!("p{pid}"),
            uid: 501,
            cpu_ns,
            footprint: 1 << 20,
            threads: 3,
            disk_read: read,
            disk_write: 0,
            ..Default::default()
        }
    }

    #[test]
    fn converts_mach_time() {
        assert_eq!(mach_to_ns(1_000, 1, 1), 1_000, "Intel");
        assert_eq!(mach_to_ns(24, 125, 3), 1_000, "Apple silicon");
        assert_eq!(mach_to_ns(7, 5, 0), 7, "a bad timebase does not divide by zero");
        assert_eq!(mach_to_ns(u64::MAX, 125, 3), u64::MAX, "no overflow");
    }

    #[test]
    fn computes_cpu_and_disk_rates() {
        let before: HashMap<_, _> = [counters(10, 1, 1_000_000_000, 1_000)].into_iter().map(|c| (c.key(), c)).collect();
        let now = [counters(10, 1, 2_500_000_000, 5_000)];
        let out = samples_from(&before, &now, 1_000, |_| "luis".into());
        assert_eq!(out[0].cpu_pct, 150.0, "1.5 s of CPU in 1 s is 150% of a core");
        assert_eq!(out[0].disk_read_bps, 4_000.0);
        assert_eq!(out[0].user, "luis");
        assert_eq!(out[0].threads, 3);
    }

    #[test]
    fn carries_the_details_and_names_the_app() {
        let mut before = counters(20, 1, 0, 0);
        before.wakeups = 100;
        let mut now = counters(20, 1, 3_000_000, 0);
        now.wakeups = 130;
        now.peak_footprint = 5 << 20;
        now.path = Some("/Applications/Tool.app/Contents/MacOS/tool".into());
        let before: HashMap<_, _> = [before].into_iter().map(|c| (c.key(), c)).collect();
        let out = samples_from(&before, &[now], 2_000, |_| String::new());
        assert_eq!(out[0].wakeups_per_s, 15.0);
        assert_eq!((out[0].cpu_time_ms, out[0].peak_memory_bytes), (3, 5 << 20));
        assert_eq!(out[0].app.as_deref(), Some("Tool"));
    }

    #[test]
    fn the_hand_written_usage_struct_matches_the_system_header() {
        assert_eq!(std::mem::size_of::<libc::rusage_info_v4>(), 296);
        assert_eq!(std::mem::size_of::<UsageV6>(), 464);
        assert_eq!(std::mem::offset_of!(UsageV6, energy_nj), 336);
    }

    #[test]
    fn power_is_the_energy_used_over_the_time() {
        let with = |pid, energy_nj| ProcessCounters { energy_nj, ..counters(pid, 1, 0, 0) };
        let before: HashMap<_, _> =
            [with(1, 1_000_000_000), with(2, 500), with(3, 9_000)].into_iter().map(|c| (c.key(), c)).collect();
        // 3 J in 2 s; an idle one; one whose counter went back; one seen for the first time.
        let now = [with(1, 4_000_000_000), with(2, 500), with(3, 1), with(4, 7_000)];
        let out = samples_from(&before, &now, 2_000, |_| String::new());
        assert_eq!(out.iter().map(|p| p.power_w).collect::<Vec<_>>(), [Some(1.5), Some(0.0), None, None]);
    }

    #[test]
    fn a_mac_that_does_not_count_energy_reports_no_power() {
        let before: HashMap<_, _> = [counters(1, 1, 0, 0)].into_iter().map(|c| (c.key(), c)).collect();
        let out = samples_from(&before, &[counters(1, 1, 5_000_000, 0)], 1_000, |_| String::new());
        assert_eq!(out[0].power_w, None, "not 0 W");
    }

    #[test]
    fn a_new_process_has_no_rates_yet() {
        let out = samples_from(&HashMap::new(), &[counters(11, 1, 9_000_000_000, 9_000)], 1_000, |_| String::new());
        assert_eq!(out[0].cpu_pct, 0.0);
        assert_eq!(out[0].disk_read_bps, 0.0);
    }

    #[test]
    fn a_reused_pid_is_a_different_process() {
        let before: HashMap<_, _> = [counters(12, 100, 50_000_000_000, 0)].into_iter().map(|c| (c.key(), c)).collect();
        // Same pid, later start: the old process's big CPU total must not be subtracted from the new one's.
        let out = samples_from(&before, &[counters(12, 200, 1_000, 0)], 1_000, |_| String::new());
        assert_eq!(out[0].cpu_pct, 0.0);
    }

    #[test]
    fn lists_this_process() {
        let me = std::process::id() as i32;
        let all = read_all().unwrap();
        assert!(all.len() > 10, "a Mac runs many processes");
        let mine = all.iter().find(|p| p.pid == me).expect("this test process is readable");
        assert!(mine.footprint > 0 && mine.threads >= 1 && mine.cpu_ns > 0);
        assert!(!mine.name.is_empty());
        assert!(mine.ppid > 1, "a test is started by a test runner");
        assert!(mine.peak_footprint >= mine.footprint / 2, "the peak is near or above what it holds now");
        assert!(mine.started_ms > 1_600_000_000_000, "started {}", mine.started_ms);
        assert!(mine.path.as_deref().is_some_and(|p| p.starts_with('/')));
    }

    #[test]
    fn the_recorder_waits_a_minute_but_can_be_read_now() {
        let mut recorder = AppRecorder::new();
        assert!(recorder.due().is_none(), "not yet");
        std::thread::sleep(std::time::Duration::from_millis(150));
        let apps = recorder.read().expect("a reading");
        assert!(!apps.is_empty());
        assert!(apps.iter().all(|a| a.cpu_pct >= 0.0));
    }

    #[test]
    fn samples_with_names_and_users() {
        let mut collector = ProcessCollector::new();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let out = collector.sample(200).unwrap();
        let me = std::process::id() as i32;
        let mine = out.iter().find(|p| p.pid == me).unwrap();
        assert!(!mine.user.is_empty());
        assert!(out.iter().all(|p| p.cpu_pct >= 0.0));
    }
}
