//! Who uses the network: what each app moved, and the connections it has open.

use crate::model::InterfaceKind;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What one app moved over the network, with loopback traffic left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AppTraffic {
    /// The app's name, or the program's when it is not part of an app.
    pub name: String,
    pub is_app: bool,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    /// Connections open now.
    pub connections: u32,
}

/// The same, as speeds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AppSpeed {
    pub name: String,
    pub is_app: bool,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub connections: u32,
}

/// One open connection. It says who is being talked to, so it is only shown when asked for and never stored.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub struct Connection {
    /// `TCP` or `UDP`.
    pub protocol: String,
    pub address: String,
    pub port: u16,
}

/// How good the Wi-Fi connection is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Wifi {
    /// Signal strength; closer to zero is stronger.
    pub rssi_dbm: i32,
    pub noise_dbm: Option<i32>,
    pub channel: Option<u32>,
    pub band_ghz: Option<f64>,
    pub width_mhz: Option<u32>,
    /// The rate the radio is sending at.
    pub rate_mbps: Option<f64>,
}

/// How this Mac reaches the network now. It names the router and the DNS servers, so it stays on this Mac.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct NetworkLink {
    /// The interface the Mac uses to reach the rest of the world; `None` when it is not connected.
    pub interface: Option<String>,
    pub kind: Option<InterfaceKind>,
    /// The speed of that link in bits per second, where the driver says.
    pub link_bps: Option<u64>,
    pub router: Option<String>,
    pub dns: Vec<String>,
    /// The tunnels a VPN is using. The ones macOS keeps for itself are not VPNs.
    pub vpn: Vec<String>,
    /// Only while joined to a Wi-Fi network.
    pub wifi: Option<Wifi>,
}

/// What each app moved between two readings of its totals. An app whose totals went back (the monitor was restarted)
/// counts from zero again.
pub fn moved(before: &[AppTraffic], now: &[AppTraffic]) -> Vec<AppTraffic> {
    let earlier: HashMap<(bool, &str), &AppTraffic> = before.iter().map(|a| ((a.is_app, a.name.as_str()), a)).collect();
    now.iter()
        .map(|a| {
            let (rx, tx) = earlier.get(&(a.is_app, a.name.as_str())).map_or((0, 0), |b| (b.rx_bytes, b.tx_bytes));
            AppTraffic {
                rx_bytes: a.rx_bytes.checked_sub(rx).unwrap_or(a.rx_bytes),
                tx_bytes: a.tx_bytes.checked_sub(tx).unwrap_or(a.tx_bytes),
                ..a.clone()
            }
        })
        .collect()
}

/// Speeds from what was moved in `elapsed_ms`, busiest first. Apps with neither traffic nor a connection are left out.
pub fn speeds(moved: &[AppTraffic], elapsed_ms: u64) -> Vec<AppSpeed> {
    let seconds = elapsed_ms as f64 / 1000.0;
    let rate = |bytes: u64| if seconds > 0.0 { bytes as f64 / seconds } else { 0.0 };
    let mut out: Vec<AppSpeed> = moved
        .iter()
        .filter(|a| a.connections > 0 || a.rx_bytes + a.tx_bytes > 0)
        .map(|a| AppSpeed {
            name: a.name.clone(),
            is_app: a.is_app,
            rx_bps: rate(a.rx_bytes),
            tx_bps: rate(a.tx_bytes),
            connections: a.connections,
        })
        .collect();
    out.sort_by(|a, b| (b.rx_bps + b.tx_bps).total_cmp(&(a.rx_bps + a.tx_bps)).then_with(|| a.name.cmp(&b.name)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, rx: u64, tx: u64, connections: u32) -> AppTraffic {
        AppTraffic { name: name.into(), is_app: true, rx_bytes: rx, tx_bytes: tx, connections }
    }

    #[test]
    fn only_what_moved_in_between_counts() {
        let out = moved(&[app("Mail", 100, 10, 1)], &[app("Mail", 150, 10, 2), app("Chat", 7, 3, 1)]);
        assert_eq!(out, [app("Mail", 50, 0, 2), app("Chat", 7, 3, 1)]);
    }

    #[test]
    fn totals_that_went_back_are_not_negative() {
        assert_eq!(moved(&[app("Mail", 100, 10, 1)], &[app("Mail", 5, 1, 1)]), [app("Mail", 5, 1, 1)]);
    }

    #[test]
    fn speeds_are_per_second_and_the_busiest_leads() {
        let out = speeds(&[app("Quiet", 0, 0, 0), app("Idle", 0, 0, 2), app("Busy", 4_000, 1_000, 1)], 2_000);
        assert_eq!(out.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Busy", "Idle"]);
        assert_eq!((out[0].rx_bps, out[0].tx_bps), (2_000.0, 500.0));
        assert_eq!(speeds(&[app("Busy", 9, 9, 1)], 0)[0].rx_bps, 0.0, "no time has passed");
    }
}
