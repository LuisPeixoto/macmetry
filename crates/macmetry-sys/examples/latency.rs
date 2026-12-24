//! Times the router and the first DNS server of this Mac: `cargo run --example latency`. It sends one packet to each.

use macmetry_sys::{connection, probe};
use std::time::Duration;

fn main() {
    let link = connection::read().expect("the network state");
    let wait = Duration::from_secs(1);
    if let Some(router) = link.router.and_then(|r| r.parse().ok()) {
        println!("router {:?}", probe::ping(router, wait));
    }
    for server in link.dns.iter().filter_map(|s| s.parse().ok()) {
        println!("dns {:?}", probe::dns(server, wait));
    }
}
