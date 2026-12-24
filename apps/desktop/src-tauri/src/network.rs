//! The network screen's commands, and the one switch in front of the probe.

use macmetry_core::NetworkLink;
use macmetry_sys::probe;
use serde::Serialize;
use std::net::IpAddr;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(1);
/// However often the screen asks, nothing is sent more often than this.
const EVERY: Duration = Duration::from_secs(5);

/// How long the router and the DNS server took; `None` for one that did not answer or is not known.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Default)]
pub struct Latency {
    pub router_ms: Option<f64>,
    pub dns_ms: Option<f64>,
}

/// The last answer, kept so two windows do not send twice as much.
#[derive(Default)]
pub struct Prober {
    last: Option<(Instant, Latency)>,
}

/// An address that can be reached without saying through which interface, which a link-local one cannot.
fn reachable(text: &str) -> Option<IpAddr> {
    text.parse().ok().filter(|ip| !matches!(ip, IpAddr::V6(v6) if v6.segments()[0] & 0xffc0 == 0xfe80))
}

fn measure(link: &NetworkLink) -> Latency {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    Latency {
        router_ms: link.router.as_deref().and_then(reachable).and_then(|ip| probe::ping(ip, TIMEOUT)).map(ms),
        dns_ms: link.dns.iter().find_map(|s| reachable(s)).and_then(|ip| probe::dns(ip, TIMEOUT)).map(ms),
    }
}

impl Prober {
    /// Nothing, without looking at the network at all, unless the person turned the probe on.
    pub fn run(&mut self, enabled: bool, probe: impl FnOnce() -> Latency) -> Option<Latency> {
        if !enabled {
            self.last = None;
            return None;
        }
        if let Some((at, latency)) = self.last
            && at.elapsed() < EVERY
        {
            return Some(latency);
        }
        let latency = probe();
        self.last = Some((Instant::now(), latency));
        Some(latency)
    }
}

/// The probe of the connection in use.
pub fn latency() -> Latency {
    macmetry_sys::connection::read().map(|link| measure(&link)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probe_that_is_off_sends_nothing() {
        let mut prober = Prober::default();
        assert_eq!(prober.run(false, || panic!("nothing may be sent")), None);
    }

    #[test]
    fn asks_again_only_after_a_while() {
        let mut prober = Prober::default();
        let first = Latency { router_ms: Some(1.0), dns_ms: None };
        assert_eq!(prober.run(true, || first), Some(first));
        assert_eq!(prober.run(true, || panic!("too soon")), Some(first));
        assert_eq!(prober.run(false, || panic!("off")), None);
        assert_eq!(prober.run(true, Latency::default), Some(Latency::default()), "off forgets the answer");
    }

    #[test]
    fn leaves_out_addresses_that_need_an_interface() {
        assert!(reachable("192.168.2.1").is_some() && reachable("2804:1bd0::13").is_some());
        assert_eq!(reachable("fe80::1"), None);
        assert_eq!(reachable("fe80::1%en0"), None);
        assert_eq!(reachable("router.local"), None);
    }
}
