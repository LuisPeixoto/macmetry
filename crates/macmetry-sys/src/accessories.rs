//! Thunderbolt devices and the batteries of wireless accessories.
//!
//! Battery levels come from two places: the registry, for Apple's keyboards, mice and trackpads, and
//! `system_profiler`, for Bluetooth devices. Both also hold addresses and serial numbers; neither is ever read out.

use crate::command;
use crate::error::Result;
use crate::iokit;
use crate::usb;
use crate::value::Value;
use macmetry_core::peripherals::{Accessory, Peripherals, ThunderboltDevice, device_name};
use serde_json::Value as Json;
use std::time::Duration;

/// The batteries in a `system_profiler -json SPBluetoothDataType` report, of connected devices only.
fn bluetooth_from(report: &str) -> Vec<Accessory> {
    let Ok(report) = serde_json::from_str::<Json>(report) else { return Vec::new() };
    let connected = report["SPBluetoothDataType"].as_array().into_iter().flatten().flat_map(|controller| {
        controller["device_connected"].as_array().into_iter().flatten().filter_map(Json::as_object).flatten()
    });
    connected
        .filter_map(|(name, device)| {
            let level = |key: &str| {
                let text = device[key].as_str()?.trim_end_matches('%');
                text.trim().parse::<u8>().ok().filter(|&p| p <= 100)
            };
            let found = Accessory {
                name: device_name(name),
                percent: level("device_batteryLevelMain"),
                left: level("device_batteryLevelLeft"),
                right: level("device_batteryLevelRight"),
                case: level("device_batteryLevelCase"),
            };
            found.has_level().then_some(found)
        })
        .collect()
}

fn registry_battery(properties: &Value) -> Option<Accessory> {
    let percent = properties.get("BatteryPercent")?.as_i64().filter(|p| (0..=100).contains(p))?;
    let name = device_name(properties.get("Product")?.as_str()?);
    Some(Accessory { name, percent: u8::try_from(percent).ok(), ..Default::default() })
}

/// The accessories that say how full their battery is. Takes up to a few seconds.
pub fn batteries() -> Vec<Accessory> {
    let mut out: Vec<Accessory> = iokit::services("AppleDeviceManagementHIDEventService")
        .unwrap_or_default()
        .iter()
        .filter_map(|s| registry_battery(&s.properties().ok()?))
        .collect();
    let report = command::output(
        "/usr/sbin/system_profiler",
        &["-json", "SPBluetoothDataType"],
        Duration::from_secs(10),
        1 << 20,
    );
    out.extend(report.map(|r| bluetooth_from(&r)).unwrap_or_default());
    merge(out)
}

/// One line per accessory: the same one can be in both places.
fn merge(found: Vec<Accessory>) -> Vec<Accessory> {
    let mut out: Vec<Accessory> = Vec::new();
    for accessory in found {
        match out.iter_mut().find(|a| a.name == accessory.name) {
            Some(same) => {
                same.percent = same.percent.or(accessory.percent);
                same.left = same.left.or(accessory.left);
                same.right = same.right.or(accessory.right);
                same.case = same.case.or(accessory.case);
            }
            None => out.push(accessory),
        }
    }
    out
}

/// A switch in the registry; the Mac's own, at depth 0, is not a device.
fn thunderbolt_from(properties: &Value) -> Option<ThunderboltDevice> {
    properties.get("Depth")?.as_i64().filter(|&d| d > 0)?;
    let text = |key: &str| properties.get(key).and_then(Value::as_str).map(device_name).filter(|s| !s.is_empty());
    Some(ThunderboltDevice { name: text("Device Model Name")?, vendor: text("Device Vendor Name") })
}

/// Everything at once. A source that cannot be read is left empty.
pub fn peripherals(usb: &mut usb::Reader) -> Peripherals {
    Peripherals::new(usb.devices().unwrap_or_default(), thunderbolt().unwrap_or_default(), batteries())
}

/// The Thunderbolt devices plugged in.
pub fn thunderbolt() -> Result<Vec<ThunderboltDevice>> {
    Ok(iokit::services("IOThunderboltSwitch")?.iter().filter_map(|s| thunderbolt_from(&s.properties().ok()?)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = r#"{"SPBluetoothDataType":[{
        "controller_properties":{"controller_address":"00:11:22:33:44:55"},
        "device_connected":[
            {"Headphones":{"device_address":"AA:BB","device_batteryLevelLeft":"85%","device_batteryLevelRight":"80 %","device_batteryLevelCase":"101%"}},
            {"Speaker":{"device_address":"CC:DD"}},
            {"Mouse\u001b[2J":{"device_batteryLevelMain":"40%"}}],
        "device_not_connected":[{"Old keyboard":{"device_batteryLevelMain":"10%"}}]}]}"#;

    #[test]
    fn reads_the_batteries_of_connected_devices_and_no_address() {
        let found = bluetooth_from(REPORT);
        assert_eq!(found.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Headphones", "Mouse[2J"]);
        assert_eq!((found[0].left, found[0].right, found[0].case, found[0].percent), (Some(85), Some(80), None, None));
        let out = serde_json::to_string(&found).unwrap();
        assert!(!out.contains("AA:BB") && !out.contains("00:11"), "{out}");
    }

    #[test]
    fn a_report_of_another_shape_gives_nothing() {
        for bad in ["", "[]", "{}", r#"{"SPBluetoothDataType":[{"device_connected":"none"}]}"#] {
            assert_eq!(bluetooth_from(bad), Vec::new(), "{bad}");
        }
    }

    #[test]
    fn the_same_accessory_from_both_places_is_one() {
        let apple = Accessory { name: "Magic Mouse".into(), percent: Some(62), ..Default::default() };
        let other = Accessory { name: "Buds".into(), left: Some(1), ..Default::default() };
        assert_eq!(merge(vec![apple.clone(), other.clone(), apple.clone()]), [apple, other]);
    }

    fn dict(entries: &[(&str, Value)]) -> Value {
        Value::Dict(entries.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
    }

    #[test]
    fn the_macs_own_thunderbolt_switch_is_not_a_device() {
        let dock = [("Depth", Value::Int(1)), ("Device Model Name", Value::Str("Dock".into()))];
        assert_eq!(thunderbolt_from(&dict(&dock)).unwrap().name, "Dock");
        assert_eq!(
            thunderbolt_from(&dict(&[("Depth", Value::Int(0)), ("Device Model Name", Value::Str("Mac".into()))])),
            None
        );
        assert_eq!(thunderbolt_from(&dict(&[])), None);
    }

    #[test]
    fn reading_works_with_or_without_accessories() {
        assert!(thunderbolt().is_ok());
        let _ = batteries();
    }
}
