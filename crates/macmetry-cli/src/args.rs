//! The command line's arguments. Everything is checked here, before any collector runs.

use clap::{Parser, Subcommand, ValueEnum};
use macmetry_core::timespec::{parse_duration, parse_time};
use macmetry_core::{Metric, ProcessSort};
use macmetry_disk::Category;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "macmetry",
    version,
    about = "Performance metrics for your Mac: CPU, memory, disk, network, GPU, sensors, power, battery and processes."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SortBy {
    Cpu,
    Memory,
    DiskRead,
    DiskWrite,
    Wakeups,
    Threads,
    CpuTime,
    Name,
}

impl From<SortBy> for ProcessSort {
    fn from(sort: SortBy) -> Self {
        match sort {
            SortBy::Cpu => ProcessSort::Cpu,
            SortBy::Memory => ProcessSort::Memory,
            SortBy::DiskRead => ProcessSort::DiskRead,
            SortBy::DiskWrite => ProcessSort::DiskWrite,
            SortBy::Wakeups => ProcessSort::Wakeups,
            SortBy::Threads => ProcessSort::Threads,
            SortBy::CpuTime => ProcessSort::CpuTime,
            SortBy::Name => ProcessSort::Name,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Format {
    Csv,
    Json,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Describe this Mac: model, chip, cores, memory and macOS.
    Info {
        #[arg(long)]
        json: bool,
    },
    /// Measure everything once and print it.
    Snapshot {
        #[arg(long)]
        json: bool,
        /// How long to measure before reporting, in milliseconds. Rates need some time to be meaningful.
        #[arg(long, default_value_t = 1000, value_parser = clap::value_parser!(u64).range(200..=10_000))]
        wait_ms: u64,
        /// How many of the busiest processes to include.
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(0..=200))]
        processes: u32,
    },
    /// A live view that refreshes in place. Press Ctrl-C to leave.
    Watch {
        /// Seconds between refreshes.
        #[arg(long, default_value_t = 1.0, value_parser = parse_interval)]
        interval: f64,
        /// Stop after this many refreshes.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        count: Option<u32>,
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(0..=200))]
        processes: u32,
    },
    /// The busiest processes.
    Top {
        #[arg(long, value_enum, default_value_t = SortBy::Cpu)]
        sort: SortBy,
        #[arg(long, default_value_t = 15, value_parser = clap::value_parser!(u32).range(1..=500))]
        limit: u32,
        /// Only processes whose name contains this text.
        #[arg(long)]
        filter: Option<String>,
        /// Add each app's processes together.
        #[arg(long)]
        by_app: bool,
        #[arg(long)]
        json: bool,
    },
    /// What apps used over time, from the recorded history.
    Apps {
        #[command(subcommand)]
        command: AppsCommand,
    },
    /// What opens with the Mac: login items, agents and daemons. Reads only.
    Startup {
        #[arg(long)]
        json: bool,
    },
    /// Temperatures and fans.
    Sensors {
        #[arg(long)]
        json: bool,
    },
    /// The battery: charge, health, cycles and power.
    Battery {
        #[arg(long)]
        json: bool,
    },
    /// The energy used per day, and its cost when the app has a price, from the recorded history.
    Energy {
        /// How many days, today included.
        #[arg(long, default_value_t = 7, value_parser = clap::value_parser!(u32).range(1..=31))]
        days: u32,
        #[arg(long)]
        json: bool,
    },
    /// How this Mac is connected and what moves over it.
    Network {
        /// Also list what each app moves now, and today and this month from the recorded history.
        #[arg(long)]
        apps: bool,
        #[arg(long)]
        json: bool,
    },
    /// USB and Thunderbolt devices, the ones on a slow connection, and accessory batteries.
    Devices {
        #[arg(long)]
        json: bool,
    },
    /// What keeps this Mac or its display awake now.
    Awake {
        #[arg(long)]
        json: bool,
    },
    /// A chart of one metric from the recorded history.
    History {
        #[arg(long, value_parser = parse_metric)]
        metric: Metric,
        /// How far back to look: 30s, 15m, 6h or 7d.
        #[arg(long, default_value = "1h", value_parser = parse_duration)]
        since: u64,
        #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(2..=2000))]
        points: u32,
        #[arg(long)]
        json: bool,
    },
    /// Write recorded history to a CSV or JSON file.
    Export {
        /// A metric key, repeatable (see `macmetry metrics`).
        #[arg(long = "metric", required = true, value_parser = parse_metric)]
        metrics: Vec<Metric>,
        /// Start: `-6h`, `now` or a timestamp such as 2024-02-29T10:00:00Z.
        #[arg(long, default_value = "-1h", allow_hyphen_values = true)]
        from: String,
        #[arg(long, default_value = "now", allow_hyphen_values = true)]
        to: String,
        #[arg(long, value_enum, default_value_t = Format::Csv)]
        format: Format,
        /// Add the lowest and highest value of each point to the CSV.
        #[arg(long)]
        range: bool,
        #[arg(long, default_value_t = 1000, value_parser = clap::value_parser!(u32).range(2..=10_000))]
        points: u32,
        /// The file to write; the result goes to the terminal when omitted.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Replace the file if it exists.
        #[arg(long)]
        force: bool,
    },
    /// Say why this Mac may be slow now, with the evidence.
    Why {
        #[arg(long)]
        json: bool,
    },
    /// What happened: restarts, sleeps, heat, alerts, crashes and processor spikes.
    Events {
        /// How far back to look: 15m, 6h or 7d.
        #[arg(long, default_value = "24h", value_parser = parse_duration)]
        since: u64,
        #[arg(long)]
        json: bool,
    },
    /// The last days beside the ones before them, from the recorded history.
    Compare {
        /// How many days on each side.
        #[arg(long, default_value_t = 7, value_parser = clap::value_parser!(u32).range(1..=15))]
        days: u32,
        #[arg(long)]
        json: bool,
    },
    /// A health report as an HTML page, without serial numbers, paths or addresses.
    Report {
        /// The file to write; the page goes to the terminal when omitted.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Replace the file if it exists.
        #[arg(long)]
        force: bool,
    },
    /// Record the history from the terminal, without the app. Press Ctrl-C to stop.
    Record {
        #[arg(long, default_value_t = 1.0, value_parser = parse_interval)]
        interval: f64,
    },
    /// Serve the readings to Prometheus at /metrics. Press Ctrl-C to stop.
    Serve {
        #[arg(long, default_value_t = 9464, value_parser = clap::value_parser!(u16).range(1024..))]
        port: u16,
        /// Let other machines read it. Needs a token in the MACMETRY_TOKEN environment variable.
        #[arg(long)]
        network: bool,
    },
    /// List the metric keys that history and export understand.
    Metrics,
    /// What fills a disk, and who is using it. Everything here only reads.
    Disk {
        #[command(subcommand)]
        command: DiskCommand,
    },
    /// Start the MCP server on standard input and output, so an AI assistant can read how this Mac is doing.
    /// Every tool only reads.
    Mcp {
        /// Also offer the disk tools, which tell the assistant the names and paths of your files and folders.
        #[arg(long)]
        allow_disk_paths: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum AppsCommand {
    /// The installed apps, when each was last opened and what it left in the Library. Reads only.
    Installed {
        /// Measure each app on disk, which takes a while.
        #[arg(long)]
        sizes: bool,
        /// Show what this app left behind, instead of the list.
        #[arg(long, value_name = "APP", conflicts_with = "sizes")]
        leftovers: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Each app's totals, or one app over time.
    History {
        /// How far back to look: 15m, 6h or 7d.
        #[arg(long, default_value = "24h", value_parser = parse_duration)]
        since: u64,
        /// Show this app over time instead of the totals of all.
        #[arg(long)]
        app: Option<String>,
        #[arg(long, default_value_t = 15, value_parser = clap::value_parser!(u32).range(1..=200))]
        limit: u32,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum DiskCommand {
    /// Whether the drives are healthy, from what each one reports about itself (SMART).
    Health {
        #[arg(long)]
        json: bool,
    },
    /// The biggest things in a folder or a volume.
    Scan {
        #[arg(default_value = "/")]
        path: PathBuf,
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=500))]
        limit: u32,
        #[arg(long)]
        json: bool,
    },
    /// The largest files.
    Largest {
        /// Defaults to your home folder.
        path: Option<PathBuf>,
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=1000))]
        limit: u32,
        /// Only files of at least this many megabytes.
        #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u64).range(1..))]
        min_mb: u64,
        /// Only files not changed for this many days.
        #[arg(long)]
        older_than: Option<u32>,
        /// apps, developer, video, photos, documents, caches, other or system.
        #[arg(long = "type", value_parser = parse_category)]
        category: Option<Category>,
        #[arg(long)]
        json: bool,
    },
    /// Files with identical contents. Reads a lot of the disk.
    Duplicates {
        /// Defaults to your home folder.
        path: Option<PathBuf>,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..))]
        min_mb: u64,
        #[arg(long)]
        json: bool,
    },
    /// Things in your home folder that can be made again.
    Cleanup {
        #[arg(long)]
        json: bool,
    },
    /// What grew between the last two scans the app made.
    Growth {
        #[arg(default_value = "/")]
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Your processes that are reading or writing now, with the files they hold open.
    Activity {
        /// How long to measure, in seconds.
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u64).range(1..=60))]
        seconds: u64,
        #[arg(long)]
        json: bool,
    },
}

fn parse_category(key: &str) -> Result<Category, String> {
    Category::from_key(key).ok_or_else(|| {
        let keys: Vec<&str> = Category::ALL.iter().map(|c| c.key()).collect();
        format!("`{key}` is not a type. Choose one of: {}", keys.join(", "))
    })
}

fn parse_interval(text: &str) -> Result<f64, String> {
    let seconds: f64 = text.parse().map_err(|_| format!("`{text}` is not a number of seconds."))?;
    if (0.5..=60.0).contains(&seconds) {
        Ok(seconds)
    } else {
        Err("The interval must be between 0.5 and 60 seconds.".into())
    }
}

pub fn parse_metric(key: &str) -> Result<Metric, String> {
    Metric::from_key(key).ok_or_else(|| {
        let keys: Vec<&str> = Metric::ALL.iter().map(|m| m.key()).collect();
        format!("`{key}` is not a metric. Choose one of: {}", keys.join(", "))
    })
}

/// Resolves the `--from` and `--to` of an export into a range.
pub fn resolve_range(from: &str, to: &str, now_ms: u64) -> Result<(u64, u64), String> {
    let (from, to) = (parse_time(from, now_ms)?, parse_time(to, now_ms)?);
    if from >= to {
        return Err("The start of the range must be before its end.".into());
    }
    Ok((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_definition_is_consistent() {
        Cli::command().debug_assert();
    }

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("macmetry").chain(args.iter().copied()))
    }

    #[test]
    fn accepts_the_documented_forms() {
        assert!(parse(&["info", "--json"]).is_ok());
        assert!(parse(&["snapshot", "--wait-ms", "500", "--processes", "10"]).is_ok());
        assert!(parse(&["watch", "--interval", "2.5", "--count", "3"]).is_ok());
        assert!(parse(&["top", "--sort", "memory", "--limit", "20", "--filter", "chrome"]).is_ok());
        assert!(parse(&["history", "--metric", "cpu.total", "--since", "6h"]).is_ok());
        assert!(
            parse(&["export", "--metric", "cpu.total", "--metric", "temp.max", "--format", "json", "-o", "x.json"])
                .is_ok()
        );
        assert!(parse(&["record", "--interval", "5"]).is_ok());
        assert!(parse(&["metrics"]).is_ok());
        assert!(parse(&["mcp"]).is_ok());
        assert!(parse(&["top", "--by-app", "--sort", "wakeups"]).is_ok());
        assert!(parse(&["apps", "history", "--since", "7d", "--app", "Safari"]).is_ok());
    }

    #[test]
    fn a_relative_time_may_start_with_a_dash() {
        // `-6h` must be read as a value, not as an option.
        let cli = parse(&["export", "--metric", "cpu.total", "--from", "-6h", "--to", "-1h"]).expect("parses");
        let Command::Export { from, to, .. } = cli.command else { panic!("not an export") };
        assert_eq!((from.as_str(), to.as_str()), ("-6h", "-1h"));
    }

    #[test]
    fn refuses_values_out_of_range_before_doing_anything() {
        assert!(parse(&["watch", "--interval", "0.1"]).is_err());
        assert!(parse(&["watch", "--interval", "1000"]).is_err());
        assert!(parse(&["watch", "--count", "0"]).is_err());
        assert!(parse(&["top", "--limit", "0"]).is_err());
        assert!(parse(&["top", "--limit", "100000"]).is_err());
        assert!(parse(&["snapshot", "--wait-ms", "5"]).is_err());
        assert!(parse(&["history", "--metric", "cpu.total", "--since", "90d"]).is_err());
        assert!(parse(&["history", "--metric", "cpu.total", "--points", "1"]).is_err());
    }

    #[test]
    fn an_unknown_metric_lists_the_valid_ones() {
        let err = parse(&["history", "--metric", "cpu"]).unwrap_err().to_string();
        assert!(err.contains("not a metric") && err.contains("cpu.total") && err.contains("battery.percent"));
        assert!(parse(&["export"]).is_err(), "export needs at least one metric");
    }

    #[test]
    fn resolves_ranges() {
        let now = 1_700_000_000_000;
        assert_eq!(resolve_range("-1h", "now", now), Ok((now - 3_600_000, now)));
        assert!(resolve_range("now", "-1h", now).unwrap_err().contains("before"));
        assert!(resolve_range("junk", "now", now).is_err());
    }
}
