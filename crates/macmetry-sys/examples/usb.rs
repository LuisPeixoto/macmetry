//! Lists the USB devices and the ones held back by their port: `cargo run --example usb`.

use macmetry_core::peripherals::slow_ports;

fn main() {
    let devices = macmetry_sys::usb::devices().expect("the USB devices");
    for d in &devices {
        println!(
            "{:>7?} of {:>7?}  hub={} behind={}  {}",
            d.speed_mbps,
            d.supports_mbps,
            d.hub,
            d.parent.is_some(),
            d.name
        );
    }
    for slow in slow_ports(&devices) {
        println!("slow: {} (hub: {:?})", slow.device.name, slow.hub.map(|h| &h.name));
    }
}
