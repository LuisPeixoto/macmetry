//! Runs every collector and assembles one [`Snapshot`] per call.
//!
//! A collector that this Mac cannot support is left out for good; one that fails once is skipped for that sample and
//! logged. Neither stops the others, so a Mac without a battery or a virtual machine without sensors still reports
//! everything it has.

use crate::battery;
use crate::cpu::CpuCollector;
use crate::disk::DiskCollector;
use crate::display;
use crate::gpu;
use crate::hid;
use crate::ioreport::{EnergyCollector, IntelEnergyCollector};
use crate::memory::MemoryCollector;
use crate::network::NetworkCollector;
use crate::process::ProcessCollector;
use crate::sensors::SensorCollector;
use crate::smart;
use crate::system;
use crate::thermal::ThermalCollector;
use macmetry_core::health::summarize;
use macmetry_core::{Arch, Battery, DriveHealth, Gpu, PowerDraw, Sleep, Snapshot, SystemInfo, busiest};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How many processes a snapshot is built around when [`SampleOptions::processes`] is on: about half by CPU, two
/// fifths by memory and a tenth by disk traffic, without repeats. All of them would be hundreds of rows every second.
pub const TOP_PROCESSES: usize = 100;

/// How often the drives are asked about their health. It changes over days, not seconds.
pub const HEALTH_EVERY: Duration = Duration::from_secs(30 * 60);
/// The most one measurement waits for drives that have not answered before.
const HEALTH_PATIENCE: Duration = Duration::from_secs(1);

/// What this Mac can report. The interface hides the cards of what it cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct Capabilities {
    pub cpu: bool,
    pub memory: bool,
    pub disks: bool,
    pub network: bool,
    pub gpu: bool,
    pub temperatures: bool,
    pub fans: bool,
    pub power: bool,
    pub battery: bool,
    pub thermal_pressure: bool,
    pub processes: bool,
}

/// What to measure in one call.
#[derive(Debug, Clone, Copy)]
pub struct SampleOptions {
    /// Include the busiest processes. They cost the most, so the loop asks for them less often.
    pub processes: bool,
    /// How many processes to keep, sorted by CPU.
    pub top_processes: usize,
    /// Keep every process instead, for a screen that lists and groups them all.
    pub all_processes: bool,
}

impl Default for SampleOptions {
    fn default() -> Self {
        Self { processes: true, top_processes: TOP_PROCESSES, all_processes: false }
    }
}

pub struct Sampler {
    system: SystemInfo,
    cpu: Option<CpuCollector>,
    memory: Option<MemoryCollector>,
    disk: DiskCollector,
    network: NetworkCollector,
    processes: ProcessCollector,
    sensors: Option<SensorCollector>,
    apple_energy: Option<EnergyCollector>,
    intel_energy: Option<IntelEnergyCollector>,
    thermal: Option<ThermalCollector>,
    has_gpu: bool,
    has_battery: bool,
    last: Instant,
    /// When the previous reading finished. `last` is when it began, which is what rates are measured from; this is
    /// what "how long ago" means to a caller deciding whether to wait.
    last_done: Instant,
    last_processes: Instant,
    /// The clock that keeps going in sleep, the time of day and the battery (charge, on the charger) at the previous
    /// reading, to tell how long the Mac slept and what that cost.
    last_continuous: u64,
    last_wall_ms: u64,
    last_battery: Option<(f64, bool)>,
    capabilities: Capabilities,
    drives: Vec<DriveHealth>,
    drives_read: Option<Instant>,
    /// A read of the drives that has not answered yet.
    drives_coming: Option<Receiver<Option<Vec<DriveHealth>>>>,
}

impl Sampler {
    /// Starts every collector and takes the baseline the first sample is measured against.
    pub fn new() -> Self {
        let system = system::read().unwrap_or_default();
        let cpu = CpuCollector::new().ok();
        let memory = MemoryCollector::new().ok();
        let sensors = SensorCollector::new().ok();
        let apple_energy = EnergyCollector::new().ok();
        let intel_energy = if apple_energy.is_none() { IntelEnergyCollector::new().ok() } else { None };
        let thermal = ThermalCollector::new();
        let has_gpu = gpu::read().is_ok();
        let has_battery = battery::read().is_ok();

        let (has_temperatures, has_fans) = sensors
            .as_ref()
            .and_then(|s| s.sample().ok())
            .map(|(s, _)| (!s.temperatures.is_empty(), !s.fans.is_empty()))
            .unwrap_or((false, false));
        let has_hid = system.arch == Arch::Arm64 && !hid::read_temperatures().is_empty();
        let capabilities = Capabilities {
            cpu: cpu.is_some(),
            memory: memory.is_some(),
            disks: true,
            network: true,
            gpu: has_gpu,
            temperatures: has_temperatures || has_hid,
            fans: has_fans,
            power: apple_energy.is_some() || intel_energy.is_some(),
            battery: has_battery,
            thermal_pressure: thermal.is_some(),
            processes: true,
        };
        let last_battery = has_battery.then(battery::read).and_then(Result::ok).map(|b| (b.percent, b.on_ac_power));
        let now = Instant::now();
        Self {
            last_continuous: display::continuous_ms(),
            last_wall_ms: wall_ms(),
            last_battery,
            system,
            cpu,
            memory,
            disk: DiskCollector::new(),
            network: NetworkCollector::new(),
            processes: ProcessCollector::new(),
            sensors,
            apple_energy,
            intel_energy,
            thermal,
            has_gpu,
            has_battery,
            last: now,
            last_done: now,
            last_processes: now,
            capabilities,
            drives: Vec::new(),
            drives_read: None,
            drives_coming: None,
        }
    }

    /// The health of the drives as of the last time it was read.
    pub fn drives(&self) -> &[DriveHealth] {
        &self.drives
    }

    /// Asks the drives from time to time, on a thread of their own: a hard disk that is asleep takes many seconds to
    /// answer, and nothing else may wait for it. The measurement that asks for the first time waits a moment, so that a
    /// single measurement of awake drives still has their health.
    fn read_drives(&mut self) {
        let mut patience = Duration::ZERO;
        if self.drives_coming.is_none() && self.drives_read.is_none_or(|at| at.elapsed() >= HEALTH_EVERY) {
            self.drives_read = Some(Instant::now());
            let (send, receive) = mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("macmetry-drives".into())
                .spawn(move || send.send(keep("drive health", smart::health())));
            if spawned.is_ok() {
                self.drives_coming = Some(receive);
                if self.drives.is_empty() {
                    patience = HEALTH_PATIENCE;
                }
            }
        }
        if let Some(coming) = &self.drives_coming {
            match coming.recv_timeout(patience) {
                Ok(answer) => {
                    self.drives = answer.unwrap_or_else(|| std::mem::take(&mut self.drives));
                    self.drives_coming = None;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => self.drives_coming = None,
            }
        }
    }

    /// Makes the next sample read the drives again.
    pub fn refresh_drives(&mut self) {
        self.drives_read = None;
    }

    pub fn system(&self) -> &SystemInfo {
        &self.system
    }

    pub fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    /// How long ago the previous sample (or the baseline) was taken. A caller that needs meaningful rates waits
    /// until this is long enough.
    pub fn idle_for(&self) -> Duration {
        self.last_done.elapsed()
    }

    /// Measures everything now. Rates cover the time since the previous call (or since [`Sampler::new`]).
    pub fn sample(&mut self, options: SampleOptions) -> Snapshot {
        let now = Instant::now();
        let elapsed_ms = now.duration_since(self.last).as_millis() as u64;
        self.last = now;

        let mut snapshot = Snapshot {
            timestamp_ms: wall_ms(),
            elapsed_ms: elapsed_ms.min(u64::from(u32::MAX)) as u32,
            thermal_pressure: self.thermal.as_ref().and_then(ThermalCollector::sample),
            ..Default::default()
        };
        let continuous = display::continuous_ms();
        snapshot.cpu = self.cpu.as_mut().and_then(|c| keep("cpu", c.sample()));
        snapshot.memory = self.memory.as_mut().and_then(|m| keep("memory", m.sample(elapsed_ms)));
        snapshot.disks = keep("disk", self.disk.sample(elapsed_ms));
        snapshot.network = keep("network", self.network.sample(elapsed_ms));
        if self.has_gpu {
            snapshot.gpus = keep("gpu", gpu::read()).unwrap_or_default();
        }
        if self.has_battery {
            snapshot.battery = keep::<Battery>("battery", battery::read());
            snapshot.display_on = Some(display::is_on());
        }

        let battery = snapshot.battery.as_ref().map(|b| (b.percent, b.on_ac_power));
        snapshot.sleep = slept_ms(elapsed_ms, continuous.saturating_sub(self.last_continuous)).map(|asleep_ms| Sleep {
            start_ms: self.last_wall_ms,
            end_ms: snapshot.timestamp_ms,
            asleep_ms,
            percent_before: self.last_battery.map(|(percent, _)| percent),
            percent_after: battery.map(|(percent, _)| percent),
            on_ac_before: self.last_battery.is_some_and(|(_, on_ac)| on_ac),
            on_ac_after: battery.is_some_and(|(_, on_ac)| on_ac),
        });
        (self.last_continuous, self.last_wall_ms, self.last_battery) = (continuous, snapshot.timestamp_ms, battery);

        let (smc, system_w) = self.sensors.as_ref().and_then(|s| keep("sensors", s.sample())).unzip();
        let mut sensors = smc.unwrap_or_default();
        if self.system.arch == Arch::Arm64 {
            sensors.temperatures.extend(hid::read_temperatures());
        }
        if !sensors.temperatures.is_empty() || !sensors.fans.is_empty() {
            snapshot.sensors = Some(sensors);
        }

        let mut power = self
            .apple_energy
            .as_mut()
            .and_then(|e| keep("energy", e.sample()))
            .or_else(|| self.intel_energy.as_mut().and_then(|e| keep("energy", e.sample())));
        if let Some(watts) = system_w.flatten() {
            power.get_or_insert_with(PowerDraw::default).system_w = Some(watts);
        }
        complete_power(self.system.arch, &mut power, &mut snapshot.gpus);
        snapshot.power = power;

        if options.processes {
            let process_ms = now.duration_since(self.last_processes).as_millis() as u64;
            self.last_processes = now;
            if let Some(all) = keep("processes", self.processes.sample(process_ms)) {
                // The busiest by CPU, by memory and by disk, so a table sorted by any of them is complete.
                let n = options.top_processes;
                snapshot.processes = if options.all_processes { all } else { busiest(&all, n / 2, n * 2 / 5, n / 10) };
            }
        }
        self.read_drives();
        snapshot.drive_health = summarize(&self.drives);
        self.last_done = Instant::now();
        snapshot
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

/// Joins what the energy counters and the GPU drivers say about power.
///
/// On Apple silicon the GPU's power comes from the energy model, not from its driver. On Intel the driver of a
/// graphics card is the only source for it, and the processor's own graphics are already inside the CPU package's
/// figure, so they are not added again.
fn complete_power(arch: Arch, power: &mut Option<PowerDraw>, gpus: &mut [Gpu]) {
    if arch == Arch::Arm64 {
        if let (Some(gpu), Some(watts)) = (gpus.first_mut(), power.as_ref().and_then(|p| p.gpu_w))
            && gpu.power_w.is_none()
        {
            gpu.power_w = Some(watts);
        }
        if let Some(power) = power {
            power.parts_w = power
                .cpu_w
                .map(|cpu| cpu + [power.gpu_w, power.ane_w, power.dram_w].into_iter().flatten().sum::<f64>());
        }
        return;
    }
    let cards: Vec<f64> = gpus.iter().filter(|g| !g.name.starts_with("Intel")).filter_map(|g| g.power_w).collect();
    let cards = (!cards.is_empty()).then(|| cards.iter().sum::<f64>());
    if cards.is_some() {
        power.get_or_insert_with(PowerDraw::default).gpu_w = cards;
    }
    if let Some(power) = power {
        power.parts_w = power.cpu_w.map(|cpu| cpu + cards.unwrap_or(0.0));
    }
}

fn wall_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Shorter than this is a stall, not a sleep.
const SHORTEST_SLEEP_MS: u64 = 30_000;

/// How long the Mac slept between two readings: the clock that keeps going in sleep moved that much further than the
/// one that stops. Neither is moved by setting the time of day.
fn slept_ms(awake_ms: u64, continuous_ms: u64) -> Option<u64> {
    continuous_ms.checked_sub(awake_ms).filter(|&asleep| asleep >= SHORTEST_SLEEP_MS)
}

/// Logs a failure once per kind of message instead of every second, and turns the result into an option.
fn keep<T>(what: &str, result: crate::error::Result<T>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(e) => {
            if !e.is_unsupported() {
                tracing::warn!("{what}: {e}");
            }
            None
        }
    }
}

/// Samples forever, calling `on_snapshot` every `interval` until `stop` is set. Processes are included every
/// `process_every` snapshots. The wait before the next sample accounts for the time the last one took, so the
/// interval does not drift.
pub fn run(
    sampler: &mut Sampler,
    interval: Duration,
    process_every: u32,
    stop: &AtomicBool,
    mut on_snapshot: impl FnMut(Snapshot),
) {
    let process_every = process_every.max(1);
    let mut tick = 0u32;
    let mut next = Instant::now() + interval;
    while !stop.load(Ordering::Relaxed) {
        // Sleep in short steps so a stop request is noticed quickly, whatever the interval is.
        while Instant::now() < next {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep((next - Instant::now()).min(Duration::from_millis(50)));
        }
        let options = SampleOptions { processes: tick.is_multiple_of(process_every), ..Default::default() };
        on_snapshot(sampler.sample(options));
        tick = tick.wrapping_add(1);
        next += interval;
        // If sampling took longer than the interval, do not try to catch up with a burst.
        next = next.max(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::Metric;

    #[test]
    fn samples_a_complete_snapshot_of_this_mac() {
        let mut sampler = Sampler::new();
        std::thread::sleep(Duration::from_millis(300));
        let s = sampler.sample(SampleOptions::default());

        assert!(s.timestamp_ms > 1_600_000_000_000);
        assert!(s.elapsed_ms >= 250, "the sample covers the time since the baseline: {}", s.elapsed_ms);
        let caps = sampler.capabilities();
        assert_eq!(s.cpu.is_some(), caps.cpu);
        assert_eq!(s.memory.is_some(), caps.memory);
        assert_eq!(!s.gpus.is_empty(), caps.gpu);
        assert_eq!(s.battery.is_some(), caps.battery);
        assert_eq!(s.thermal_pressure.is_some(), caps.thermal_pressure);
        assert!(s.disks.is_some() && s.network.is_some());
        assert!(
            !s.processes.is_empty() && s.processes.len() <= TOP_PROCESSES * 11 / 10,
            "{} processes",
            s.processes.len()
        );
        assert!(s.processes.windows(2).all(|w| w[0].cpu_pct >= w[1].cpu_pct), "sorted by CPU");

        // The metrics a Mac provides are readable, and the ones it does not are absent rather than zero.
        assert!(Metric::CpuTotal.value(&s).is_some());
        assert!(Metric::MemoryUsedPct.value(&s).is_some());
        assert_eq!(Metric::BatteryPercent.value(&s).is_some(), caps.battery);
        assert_eq!(Metric::TempMax.value(&s).is_some(), caps.temperatures);
    }

    #[test]
    fn knows_how_long_ago_it_last_sampled() {
        let mut sampler = Sampler::new();
        std::thread::sleep(Duration::from_millis(120));
        assert!(sampler.idle_for() >= Duration::from_millis(100));
        sampler.sample(SampleOptions { processes: false, ..Default::default() });
        assert!(sampler.idle_for() < Duration::from_millis(100), "sampling resets the clock");
    }

    #[test]
    fn the_snapshot_round_trips_through_json() {
        let mut sampler = Sampler::new();
        let s = sampler.sample(SampleOptions { processes: false, ..Default::default() });
        let json = serde_json::to_string(&s).unwrap();
        let back: Snapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        assert!(s.processes.is_empty(), "processes were not asked for");
    }

    #[test]
    fn the_loop_runs_until_stopped_and_includes_processes_every_n() {
        let mut sampler = Sampler::new();
        let stop = AtomicBool::new(false);
        let mut seen: Vec<bool> = Vec::new();
        run(&mut sampler, Duration::from_millis(60), 2, &stop, |s| {
            seen.push(!s.processes.is_empty());
            if seen.len() == 4 {
                stop.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(seen, [true, false, true, false]);
    }

    #[test]
    fn a_stop_request_ends_a_long_wait_quickly() {
        let mut sampler = Sampler::new();
        let stop = AtomicBool::new(true);
        let started = Instant::now();
        run(&mut sampler, Duration::from_secs(30), 1, &stop, |_| panic!("no sample should be taken"));
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    fn card(name: &str, power_w: Option<f64>) -> Gpu {
        Gpu { name: name.into(), power_w, ..Default::default() }
    }

    #[test]
    fn sleep_is_what_one_clock_saw_and_the_other_did_not() {
        assert_eq!(slept_ms(1_000, 1_001), None);
        assert_eq!(slept_ms(1_000, 20_000), None, "a stall");
        assert_eq!(slept_ms(1_000, 3_601_000), Some(3_600_000));
        assert_eq!(slept_ms(5_000, 4_000), None, "the clocks never go back");
    }

    #[test]
    fn on_apple_silicon_the_gpu_takes_the_energy_models_figure() {
        let mut gpus = vec![card("Apple M3", None)];
        let mut power = Some(PowerDraw {
            cpu_w: Some(4.0),
            gpu_w: Some(3.5),
            ane_w: Some(0.5),
            dram_w: Some(1.0),
            system_w: Some(20.0),
            ..Default::default()
        });
        complete_power(Arch::Arm64, &mut power, &mut gpus);
        assert_eq!(gpus[0].power_w, Some(3.5));
        assert_eq!(power.unwrap().parts_w, Some(9.0), "the total of the whole Mac is not one of the parts");
        let mut with_driver = vec![card("Apple M3", Some(21.0))];
        complete_power(Arch::Arm64, &mut Some(PowerDraw { gpu_w: Some(3.5), ..Default::default() }), &mut with_driver);
        assert_eq!(with_driver[0].power_w, Some(21.0), "the driver's own figure wins");
    }

    #[test]
    fn on_intel_a_graphics_card_is_added_to_the_processor_once() {
        let mut gpus = vec![card("AMD Radeon RX 6600 XT", Some(21.0)), card("Intel UHD Graphics 630", Some(2.0))];
        let mut power = Some(PowerDraw { cpu_w: Some(30.0), gpu_w: Some(1.5), ..Default::default() });
        complete_power(Arch::X86_64, &mut power, &mut gpus);
        let power = power.unwrap();
        assert_eq!(power.gpu_w, Some(21.0));
        assert_eq!(power.parts_w, Some(51.0), "the processor's own graphics are inside its figure");

        let mut alone = Some(PowerDraw { cpu_w: Some(30.0), gpu_w: Some(1.5), ..Default::default() });
        complete_power(Arch::X86_64, &mut alone, &mut []);
        let alone = alone.unwrap();
        assert_eq!((alone.gpu_w, alone.parts_w), (Some(1.5), Some(30.0)));
    }

    #[test]
    fn without_the_processors_figure_there_is_no_total_of_parts() {
        let mut gpus = vec![card("AMD Radeon", Some(21.0))];
        let mut power = None;
        complete_power(Arch::X86_64, &mut power, &mut gpus);
        let power = power.unwrap();
        assert_eq!((power.gpu_w, power.parts_w), (Some(21.0), None));
        let mut nothing = None;
        complete_power(Arch::X86_64, &mut nothing, &mut []);
        assert_eq!(nothing, None);
    }
}
