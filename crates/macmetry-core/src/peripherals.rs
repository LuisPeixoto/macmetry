//! What is plugged into this Mac, and whether a USB device runs slower than it could.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct UsbDevice {
    /// Tells devices apart while the system runs; only used to say which hub one is behind.
    pub id: u64,
    pub name: String,
    pub vendor: Option<String>,
    /// The speed it is connected at, in Mb/s.
    pub speed_mbps: Option<f64>,
    /// The fastest it says it can go, in Mb/s. `None` when it does not say.
    pub supports_mbps: Option<f64>,
    pub hub: bool,
    /// The hub it is plugged into; `None` when it is in one of the Mac's own ports.
    pub parent: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ThunderboltDevice {
    pub name: String,
    pub vendor: Option<String>,
}

/// A wireless accessory that says how full its battery is, as a whole or part by part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Accessory {
    pub name: String,
    pub percent: Option<u8>,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
}

impl Accessory {
    pub fn has_level(&self) -> bool {
        [self.percent, self.left, self.right, self.case].iter().any(Option::is_some)
    }
}

/// One device held back, as a screen or a tool says it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slow {
    pub name: String,
    pub speed_mbps: f64,
    pub supports_mbps: f64,
    /// The hub that is too slow for it, when one is.
    pub hub: Option<String>,
}

/// Everything plugged in or paired that macOS says something about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Peripherals {
    pub usb: Vec<UsbDevice>,
    pub thunderbolt: Vec<ThunderboltDevice>,
    pub accessories: Vec<Accessory>,
    pub slow: Vec<Slow>,
}

impl Peripherals {
    pub fn new(usb: Vec<UsbDevice>, thunderbolt: Vec<ThunderboltDevice>, accessories: Vec<Accessory>) -> Self {
        let slow = slow_ports(&usb)
            .into_iter()
            .filter_map(|s| {
                Some(Slow {
                    name: s.device.name.clone(),
                    speed_mbps: s.device.speed_mbps?,
                    supports_mbps: s.device.supports_mbps?,
                    hub: s.hub.map(|h| h.name.clone()),
                })
            })
            .collect();
        Self { usb, thunderbolt, accessories, slow }
    }
}

/// A device running slower than it can.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlowPort<'a> {
    pub device: &'a UsbDevice,
    /// The hub between it and the Mac that is too slow for it, when one is.
    pub hub: Option<&'a UsbDevice>,
}

/// The devices held back by where they are plugged. A hub is never listed: a USB 3 hub shows up as two devices, and
/// the USB 2 half of it says it can go faster than it ever will.
pub fn slow_ports(devices: &[UsbDevice]) -> Vec<SlowPort<'_>> {
    let by_id = |id: u64| devices.iter().find(|d| d.id == id);
    devices
        .iter()
        .filter(|d| !d.hub)
        .filter_map(|device| {
            let (speed, supports) = (device.speed_mbps?, device.supports_mbps?);
            if supports <= speed {
                return None;
            }
            // The nearest hub that is too slow. A depth limit keeps a loop in bad data from never ending.
            let hub = std::iter::successors(device.parent.and_then(by_id), |h| h.parent.and_then(by_id))
                .take(8)
                .find(|h| h.speed_mbps.is_some_and(|s| s < supports));
            Some(SlowPort { device, hub })
        })
        .collect()
}

/// The fastest a device says it can go, from its Binary device Object Store: the descriptor in which a USB 2.01 or
/// later device lists what it can do. `None` when it lists no SuperSpeed ability, or the bytes do not make sense.
pub fn bos_speed_mbps(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 5 || bytes[0] < 5 || bytes[1] != 0x0f {
        return None;
    }
    let total = usize::from(u16::from_le_bytes([bytes[2], bytes[3]])).min(bytes.len());
    let mut rest = bytes.get(usize::from(bytes[0])..total)?;
    let mut best: Option<f64> = None;
    while rest.len() >= 3 {
        let length = usize::from(rest[0]);
        if length < 3 || length > rest.len() {
            break;
        }
        let (capability, tail) = rest.split_at(length);
        rest = tail;
        if capability[1] != 0x10 {
            continue;
        }
        let found = match capability[2] {
            // SuperSpeed: bit 3 of the supported speeds is 5 Gb/s.
            0x03 => capability.get(4).filter(|&&speeds| speeds & 0x08 != 0).map(|_| 5000.0),
            // SuperSpeedPlus: one speed for each attribute after the twelfth byte.
            0x0a => capability.get(12..).and_then(|attributes| {
                attributes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&bytes| {
                        let a = u32::from_le_bytes(bytes);
                        let bits = f64::from(a >> 16) * 1000f64.powi(((a >> 4) & 3) as i32);
                        bits / 1e6
                    })
                    .filter(|&mbps| (5000.0..=200_000.0).contains(&mbps))
                    .reduce(f64::max)
            }),
            _ => None,
        };
        best = best.into_iter().chain(found).reduce(f64::max);
    }
    best
}

/// A name a device gave itself, made safe to show: one line, no control or direction-changing characters, not too long.
pub fn device_name(raw: &str) -> String {
    let hidden = |c: char| {
        c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let clean: String = raw.chars().filter(|&c| !hidden(c)).take(80).collect();
    clean.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: u64, speed: f64, supports: Option<f64>, hub: bool, parent: Option<u64>) -> UsbDevice {
        UsbDevice { id, speed_mbps: Some(speed), supports_mbps: supports, hub, parent, ..Default::default() }
    }

    /// A BOS with the USB 2 extension every such device has, then `more`.
    fn bos(more: &[u8]) -> Vec<u8> {
        let mut out = vec![5, 0x0f, 0, 0, 2, 7, 0x10, 0x02, 0, 0, 0, 0];
        out.extend(more);
        out[2] = out.len() as u8;
        out
    }

    const SUPER: [u8; 10] = [10, 0x10, 0x03, 0, 0x0e, 0, 1, 0x0a, 0xff, 0x07];

    #[test]
    fn reads_the_speeds_a_device_lists() {
        assert_eq!(bos_speed_mbps(&bos(&SUPER)), Some(5000.0));
        // Two attributes of 10 Gb/s: exponent 3, mantissa 10.
        let mut plus = vec![20, 0x10, 0x0a, 0, 1, 0, 0, 0, 0, 0x11, 0, 0, 0x30, 0, 10, 0, 0xb0, 0, 10, 0];
        assert_eq!(bos_speed_mbps(&bos(&plus)), Some(10_000.0));
        plus.splice(0..0, SUPER);
        assert_eq!(bos_speed_mbps(&bos(&plus)), Some(10_000.0), "the faster one counts");
    }

    #[test]
    fn a_usb_2_device_with_a_bos_promises_nothing_faster() {
        assert_eq!(bos_speed_mbps(&bos(&[])), None);
        let mut without_bit = SUPER;
        without_bit[4] = 0x06;
        assert_eq!(bos_speed_mbps(&bos(&without_bit)), None);
    }

    #[test]
    fn broken_descriptors_are_ignored_without_reading_past_them() {
        for bad in [&[][..], &[5, 0x0f], &[5, 0x01, 5, 0, 0], &[200, 0x0f, 9, 0, 1], &[5, 0x0f, 255, 255, 9]] {
            assert_eq!(bos_speed_mbps(bad), None, "{bad:?}");
        }
        assert_eq!(bos_speed_mbps(&bos(&[0, 0x10, 0x03])), None, "a capability of no length");
        assert_eq!(bos_speed_mbps(&bos(&[40, 0x10, 0x03, 0, 0x08])), None, "longer than what is left");
        assert_eq!(bos_speed_mbps(&bos(&SUPER)[..14]), None, "cut short");
    }

    #[test]
    fn says_which_hub_holds_a_device_back() {
        let devices = [
            device(1, 480.0, None, true, None),
            device(2, 480.0, Some(5000.0), false, Some(1)),
            device(3, 480.0, Some(5000.0), false, None),
            device(4, 5000.0, Some(5000.0), false, None),
            device(5, 12.0, None, false, Some(1)),
            device(6, 480.0, Some(5000.0), true, None),
        ];
        let slow = slow_ports(&devices);
        assert_eq!(
            slow.iter().map(|s| (s.device.id, s.hub.map(|h| h.id))).collect::<Vec<_>>(),
            [(2, Some(1)), (3, None)]
        );
    }

    #[test]
    fn a_hub_that_is_its_own_parent_does_not_hang() {
        let devices = [device(1, 5000.0, None, true, Some(1)), device(2, 480.0, Some(5000.0), false, Some(1))];
        assert_eq!(slow_ports(&devices)[0].hub, None);
    }

    #[test]
    fn a_hostile_name_is_made_harmless() {
        assert_eq!(device_name("  Disk\u{1b}[2J\n\u{202e}gpj.exe  "), "Disk[2Jgpj.exe");
        assert_eq!(device_name(&"x".repeat(500)).len(), 80);
        assert_eq!(device_name("\u{0}"), "");
    }
}
