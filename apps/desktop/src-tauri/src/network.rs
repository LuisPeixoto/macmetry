//! The network screen's commands, and the one switch in front of the probe.

use macmetry_core::NetworkLink;
use macmetry_sys::probe;
use serde::Serialize;
use std::net::IpAddr;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(1);
/// The most DNS servers tried for one answer: a configured one may be unreachable, and the Mac goes on to the next.
const SERVERS: usize = 3;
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
        dns_ms: first_answer(&link.dns, |ip| probe::dns(ip, TIMEOUT)).map(ms),
    }
}

/// The time of the first server that answers, asking them in the order the Mac lists them.
fn first_answer(servers: &[String], ask: impl FnMut(IpAddr) -> Option<Duration>) -> Option<Duration> {
    servers.iter().filter_map(|s| reachable(s)).take(SERVERS).find_map(ask)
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
    fn goes_on_to_the_next_server_and_stops_at_an_answer() {
        let servers: Vec<String> =
            ["fe80::1", "2001:db8::1", "192.0.2.1", "192.0.2.2", "192.0.2.3"].map(String::from).into();
        let mut asked = Vec::new();
        let answered = first_answer(&servers, |ip| {
            asked.push(ip.to_string());
            (ip.to_string() == "192.0.2.1").then_some(TIMEOUT)
        });
        assert_eq!((answered, asked.join(" ")), (Some(TIMEOUT), "2001:db8::1 192.0.2.1".into()));
        let mut count = 0;
        assert_eq!(
            first_answer(&servers, |_| {
                count += 1;
                None
            }),
            None
        );
        assert_eq!(count, SERVERS);
    }

    #[test]
    fn leaves_out_addresses_that_need_an_interface() {
        assert!(reachable("192.168.2.1").is_some() && reachable("2804:1bd0::13").is_some());
        assert_eq!(reachable("fe80::1"), None);
        assert_eq!(reachable("fe80::1%en0"), None);
        assert_eq!(reachable("router.local"), None);
    }
}
