//! The macmetry data model: what is measured, how rates are derived from counters, how a number is named and read
//! back from a snapshot, and how the numbers are formatted. Nothing here talks to the operating system, so it builds
//! and tests on any host.

pub mod activity;
pub mod alerts;
pub mod apps;
pub mod baseline;
pub mod diagnosis;
pub mod drain;
pub mod exposition;
pub mod forecast;
pub mod health;
pub mod heat;
pub mod metric;
pub mod model;
pub mod peripherals;
pub mod processes;
pub mod rates;
pub mod report;
pub mod ring;
pub mod series;
pub mod timeline;
pub mod timespec;
pub mod traffic;
pub mod trend;
pub mod units;

pub use activity::{DiskProcess, FileEvent, FileOp, IoSource, Service};
pub use apps::{AppGroup, app_of, bundle_of, group_by_app, sort_groups};
pub use baseline::{Normal, normal_at};
pub use diagnosis::{Diagnosis, Evidence, Finding, FindingCode, Severity};
pub use drain::{BatteryMinute, Drain, Sleep, drain};
pub use forecast::{Forecast, ForecastKind};
pub use health::{DriveDay, DriveHealth, DriveSummary, Grade, HealthStatus};
pub use heat::{CoreHeat, HeatColumn};
pub use metric::{Metric, Unit};
pub use model::*;
pub use processes::{ProcessSort, busiest, sort_processes, top};
pub use ring::Ring;
pub use series::{Point, Series};
pub use timeline::{Happening, HappeningKind, Watcher};
pub use traffic::{AppSpeed, AppTraffic, Connection, NetworkLink, Wifi};
