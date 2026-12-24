//! What each command does. Collectors and the database are used as they are; this module only wires them up and
//! prints.

use crate::args::{AppsCommand, Command, Format, resolve_range};
use crate::render::*;
use anyhow::{Context, Result, bail};
use macmetry_core::series::{to_csv, to_json};
use macmetry_core::{Metric, ProcessSort, Series, Snapshot, Watcher, group_by_app, sort_groups, top};
use macmetry_store::{Store, app_recording_allowed, energy_price};
use macmetry_sys::net_apps::{NetMonitor, TrafficRecorder};
use macmetry_sys::process::{AppRecorder, ProcessCollector};
use macmetry_sys::sampler::{HEALTH_EVERY, SampleOptions, Sampler, run};
use macmetry_sys::system::utc_offset_ms;
use macmetry_sys::{accessories, awake, battery, connection, net_apps, smart, system, usb};
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn print_json(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// The installed apps, or one app's leftovers.
fn installed_apps(sizes: bool, leftovers_of: Option<&str>, json: bool) -> Result<()> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).context("HOME is not set")?;
    let mut apps = macmetry_disk::list_apps(&macmetry_disk::app_folders(&home));
    if let Some(name) = leftovers_of {
        let Some(app) = apps.iter().find(|a| a.name.eq_ignore_ascii_case(name)) else {
            bail!("No installed app is called `{name}`. `macmetry apps installed` lists them.");
        };
        let found = macmetry_disk::leftovers(app, &apps, &home, Path::new("/Library"));
        if json {
            return print_json(&found);
        }
        print!("{}", render_leftovers(app, &found));
        return Ok(());
    }
    macmetry_disk::add_last_used(&mut apps);
    let sizes: Vec<Option<u64>> =
        apps.iter().map(|a| if sizes { macmetry_disk::size_of(Path::new(&a.path)) } else { None }).collect();
    if json {
        let rows: Vec<serde_json::Value> = apps
            .iter()
            .zip(&sizes)
            .map(|(app, size)| {
                let mut row = serde_json::to_value(app)?;
                row["size"] = serde_json::to_value(size)?;
                Ok::<_, serde_json::Error>(row)
            })
            .collect::<Result<_, _>>()?;
        return print_json(&rows);
    }
    print!("{}", render_installed(&apps, &sizes, now_ms()));
    Ok(())
}

/// Answers Prometheus with the latest reading until interrupted.
fn serve(port: u16, network: bool) -> Result<()> {
    use macmetry_core::exposition::{Machine, prometheus};
    // From the environment, so that it does not show in the list of processes.
    let token = std::env::var("MACMETRY_TOKEN").ok().filter(|t| !t.is_empty());
    if network && token.as_ref().is_none_or(|t| t.len() < 16) {
        bail!("To open it to the network, put a token of at least 16 characters in MACMETRY_TOKEN.");
    }
    let mut sampler = Sampler::new();
    let system = sampler.system().clone();
    let machine = Machine {
        name: system.model.clone(),
        model: system.model,
        os_version: system.os_version,
        version: env!("CARGO_PKG_VERSION").to_string(),
    };
    let latest = Arc::new(std::sync::Mutex::new(None::<Snapshot>));
    let shown = latest.clone();
    let listen = macmetry_fleet::Listen { port, network, token };
    let server = macmetry_fleet::MetricsServer::start(listen, move || {
        prometheus(&machine, shown.lock().ok().and_then(|s| s.clone()).as_ref())
    })?;
    let where_ = if network { "on every address" } else { "for this Mac only" };
    println!("Serving http://localhost:{}/metrics {where_}. Press Ctrl-C to stop.", server.port());
    loop {
        let snapshot = sampler.sample(SampleOptions { processes: false, ..Default::default() });
        if let Ok(mut held) = latest.lock() {
            *held = Some(snapshot);
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

/// Starts the collectors, waits, and measures. Rates are meaningless without the wait.
fn measure(wait: Duration, processes: usize) -> (Sampler, Snapshot) {
    let mut sampler = Sampler::new();
    std::thread::sleep(wait);
    let snapshot =
        sampler.sample(SampleOptions { processes: processes > 0, top_processes: processes, ..Default::default() });
    (sampler, snapshot)
}

pub fn run_command(command: Command) -> Result<()> {
    match command {
        Command::Info { json } => {
            let info = system::read().context("Could not read this Mac's details")?;
            if json {
                print_json(&info)
            } else {
                print!("{}", render_info(&info));
                Ok(())
            }
        }
        Command::Snapshot { json, wait_ms, processes } => {
            let (sampler, snapshot) = measure(Duration::from_millis(wait_ms), processes as usize);
            if json {
                print_json(
                    &serde_json::json!({ "system": sampler.system(), "capabilities": sampler.capabilities(), "snapshot": snapshot }),
                )
            } else {
                print!("{}", render_snapshot(&snapshot, processes as usize));
                Ok(())
            }
        }
        Command::Watch { interval, count, processes } => watch(interval, count, processes as usize),
        Command::Top { sort, limit, filter, by_app, json } => {
            let mut collector = ProcessCollector::new();
            std::thread::sleep(Duration::from_millis(1000));
            let all = collector.sample(1000).context("Could not read the processes")?;
            if by_app {
                let needle = filter.unwrap_or_default().to_lowercase();
                let mut groups = group_by_app(&all);
                groups.retain(|g| g.name.to_lowercase().contains(&needle));
                sort_groups(&mut groups, ProcessSort::from(sort));
                groups.truncate(limit as usize);
                return if json {
                    print_json(&groups)
                } else {
                    print!("{}", render_apps(&groups));
                    Ok(())
                };
            }
            let picked = top(&all, ProcessSort::from(sort), limit as usize, filter.as_deref());
            if json {
                print_json(&picked)
            } else {
                print!("{}", render_processes(&picked));
                Ok(())
            }
        }
        Command::Startup { json } => {
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from).context("HOME is not set")?;
            let items = macmetry_sys::startup::startup_items(&home);
            if json {
                print_json(&items)
            } else {
                print!("{}", render_startup(&items));
                Ok(())
            }
        }
        Command::Apps { command: AppsCommand::Installed { sizes, leftovers: of, json } } => {
            installed_apps(sizes, of.as_deref(), json)
        }
        Command::Apps { command: AppsCommand::History { since, app, limit, json } } => {
            let store = open_history()?;
            let now = now_ms();
            let from = now.saturating_sub(since);
            match app {
                Some(app) => {
                    let points = store.app_series(&app, from, now, limit as usize)?;
                    if json {
                        print_json(&points)
                    } else {
                        print!("{}", render_app_points(&app, &points));
                        Ok(())
                    }
                }
                None => {
                    let totals = store.app_totals(from, now, limit as usize)?;
                    if json {
                        print_json(&totals)
                    } else {
                        print!("{}", render_app_totals(&totals));
                        Ok(())
                    }
                }
            }
        }
        Command::Sensors { json } => {
            let (_, snapshot) = measure(Duration::from_millis(300), 0);
            match snapshot.sensors {
                Some(sensors) if json => print_json(&sensors),
                Some(sensors) => {
                    print!("{}", render_sensors(&sensors));
                    Ok(())
                }
                None if json => print_json(&serde_json::Value::Null),
                None => {
                    println!("This Mac reports no temperature or fan sensors.");
                    Ok(())
                }
            }
        }
        Command::Battery { json } => match battery::read() {
            Ok(b) if json => print_json(&b),
            Ok(b) => {
                print!("{}", render_battery(&b));
                Ok(())
            }
            Err(e) if e.is_unsupported() && json => print_json(&serde_json::Value::Null),
            Err(e) if e.is_unsupported() => {
                println!("This Mac has no battery.");
                Ok(())
            }
            Err(e) => Err(e.into()),
        },
        Command::Why { json } => crate::why::why(json),
        Command::Events { since, json } => crate::why::events(since, json),
        Command::Compare { days, json } => crate::why::compare(days, json),
        Command::Report { output, force } => write_output(output.as_deref(), &crate::why::report_html()?, force),
        Command::Energy { days, json } => {
            let report = open_history()?.energy_report(now_ms(), system::utc_offset_ms(), days, energy_price())?;
            if json {
                print_json(&report)
            } else {
                print!("{}", render_energy(&report));
                Ok(())
            }
        }
        Command::Network { apps, json } => {
            let link = connection::read()?;
            let (_, snapshot) = measure(Duration::from_secs(1), 0);
            let interfaces = snapshot.network.map(|n| n.interfaces).unwrap_or_default();
            let now = if apps { net_apps::sample(Duration::from_secs(1)) } else { None };
            // No history yet only means there is nothing recorded to show.
            let recorded = if apps {
                open_history().ok().and_then(|s| s.network_usage(now_ms(), system::utc_offset_ms()).ok())
            } else {
                None
            };
            if json {
                print_json(
                    &serde_json::json!({ "connection": link, "interfaces": interfaces, "apps": now, "recorded": recorded }),
                )
            } else {
                print!("{}", render_network(&link, &interfaces));
                if apps {
                    print!("{}", render_network_apps(now.as_deref(), recorded.as_ref()));
                }
                Ok(())
            }
        }
        Command::Devices { json } => {
            let found = accessories::peripherals(&mut usb::Reader::default());
            if json {
                print_json(&found)
            } else {
                print!("{}", render_devices(&found));
                Ok(())
            }
        }
        Command::Awake { json } => {
            let found = awake::read()?;
            if json {
                print_json(&found)
            } else {
                print!("{}", render_awake(&found, now_ms()));
                Ok(())
            }
        }
        Command::History { metric, since, points, json } => {
            let store = open_history()?;
            let now = now_ms();
            let series = store.query(metric, now.saturating_sub(since), now, points as usize)?;
            if json {
                print_json(&to_json(&[series]))
            } else {
                print!("{}", render_series(&series));
                Ok(())
            }
        }
        Command::Export { metrics, from, to, format, range, points, output, force } => {
            let store = open_history()?;
            let (from, to) = resolve_range(&from, &to, now_ms()).map_err(anyhow::Error::msg)?;
            let series = metrics
                .iter()
                .map(|&m| store.query(m, from, to, points as usize))
                .collect::<Result<Vec<Series>, _>>()?;
            let text = match format {
                Format::Csv => to_csv(&series, range),
                Format::Json => serde_json::to_string_pretty(&to_json(&series))? + "\n",
            };
            write_output(output.as_deref(), &text, force)
        }
        Command::Record { interval } => record(interval),
        Command::Serve { port, network } => serve(port, network),
        Command::Disk { command } => crate::disk::run_disk(command),
        Command::Mcp { allow_disk_paths } => {
            // Standard output belongs to the protocol from here on, so nothing else may print to it.
            let runtime =
                tokio::runtime::Builder::new_multi_thread().enable_all().build().context("Could not start")?;
            runtime
                .block_on(macmetry_mcp::serve(
                    macmetry_store::history_path(),
                    allow_disk_paths.then(macmetry_store::scans_path),
                ))
                .map_err(|e| anyhow::anyhow!("The MCP server stopped: {e}"))
        }
        Command::Metrics => {
            for m in Metric::ALL {
                println!("{:<22} {:<28} {:?}", m.key(), m.label(), m.unit());
            }
            Ok(())
        }
    }
}

fn open_history() -> Result<Store> {
    Ok(Store::open_read_only(&macmetry_store::history_path())?)
}

/// Writes to a file, or to the terminal when there is no path. An existing file is never replaced unless asked.
fn write_output(path: Option<&Path>, text: &str, force: bool) -> Result<()> {
    let Some(path) = path else {
        print!("{text}");
        return Ok(());
    };
    if path.is_dir() {
        bail!("{} is a folder; give a file name.", path.display());
    }
    if path.exists() && !force {
        bail!("{} already exists. Use --force to replace it.", path.display());
    }
    std::fs::write(path, text).with_context(|| format!("Could not write {}", path.display()))?;
    eprintln!("Wrote {}", path.display());
    Ok(())
}

fn watch(interval: f64, count: Option<u32>, processes: usize) -> Result<()> {
    let mut sampler = Sampler::new();
    let stop = AtomicBool::new(false);
    let interactive = std::io::stdout().is_terminal();
    let mut shown = 0u32;
    run(&mut sampler, Duration::from_secs_f64(interval), 1, &stop, |snapshot| {
        let mut out = std::io::stdout().lock();
        if interactive {
            // Home the cursor and clear below, so the picture redraws in place.
            let _ = write!(out, "\x1b[H\x1b[J");
        }
        let _ = write!(out, "{}", render_snapshot(&snapshot, processes));
        let _ = writeln!(out, "\n  every {interval} s · Ctrl-C to leave");
        let _ = out.flush();
        shown += 1;
        if count.is_some_and(|c| shown >= c) {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    Ok(())
}

fn record(interval: f64) -> Result<()> {
    let store = Store::open_default()?;
    eprintln!("Recording to {} every {interval} s. Press Ctrl-C to stop.", store.path().display());
    let mut sampler = Sampler::new();
    store.note_boot(sampler.system().boot_time_ms)?;
    let mut watcher = Watcher::default();
    let stop = AtomicBool::new(false);
    let (mut recorded, mut last_maintenance) = (0u64, now_ms());
    let mut last_drives: Option<Instant> = None;
    // The app's switch for remembering apps is honoured here too.
    let mut apps = app_recording_allowed().then(AppRecorder::new);
    let mut traffic = apps.as_ref().and_then(|_| match NetMonitor::new() {
        Ok(monitor) => Some(TrafficRecorder::new(Arc::new(monitor))),
        Err(e) => {
            eprintln!("macmetry: {e}");
            None
        }
    });
    run(&mut sampler, Duration::from_secs_f64(interval), 1_000_000, &stop, |snapshot| {
        if let Err(e) = store.record(&snapshot) {
            eprintln!("macmetry: {e}");
            return;
        }
        recorded += 1;
        for event in watcher.observe(&snapshot) {
            if let Err(e) = store.record_event(&event) {
                eprintln!("macmetry: {e}");
            }
        }
        if let Some(busiest) = apps.as_mut().and_then(AppRecorder::due)
            && let Err(e) = store.record_apps(snapshot.timestamp_ms, &busiest)
        {
            eprintln!("macmetry: {e}");
        }
        if let Some(moved) = traffic.as_mut().and_then(TrafficRecorder::due)
            && let Err(e) = store.record_network(snapshot.timestamp_ms, utc_offset_ms(), &moved)
        {
            eprintln!("macmetry: {e}");
        }
        if last_drives.is_none_or(|at| at.elapsed() >= HEALTH_EVERY) {
            last_drives = Some(Instant::now());
            match smart::health() {
                Ok(drives) => {
                    if let Err(e) = store.record_drives(snapshot.timestamp_ms, &drives) {
                        eprintln!("macmetry: {e}");
                    }
                }
                Err(e) => eprintln!("macmetry: could not read the drives: {e}"),
            }
        }
        if snapshot.timestamp_ms.saturating_sub(last_maintenance) >= 60_000 {
            last_maintenance = snapshot.timestamp_ms;
            if let Err(e) = store.maintain(snapshot.timestamp_ms) {
                eprintln!("macmetry: {e}");
            }
        }
        if recorded % 60 == 0 {
            eprintln!("{recorded} samples recorded");
        }
    });
    Ok(())
}
