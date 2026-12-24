//! Prints what each app moves over the network, for as many seconds as asked: `cargo run --example net_apps -- 5`.

use macmetry_sys::net_apps::NetMonitor;
use std::time::Duration;

fn main() {
    let seconds = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(5);
    let monitor = NetMonitor::new().expect("network statistics");
    monitor.apps().expect("a first reading");
    std::thread::sleep(Duration::from_secs(seconds));
    for app in monitor.apps().expect("a reading") {
        println!("{:>12} in {:>12} out {:>4} open  {}", app.rx_bytes, app.tx_bytes, app.connections, app.name);
    }
}
