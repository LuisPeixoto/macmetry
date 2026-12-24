//! The USB devices plugged in, from the IORegistry, and what each says it can do.
//!
//! The one thing asked of a device itself is its Binary device Object Store, with the standard "get descriptor"
//! request every host sends when a device is plugged in. It reads and changes nothing, and the device is not opened,
//! so whoever is using it keeps it. Serial numbers are never read.

use crate::error::Result;
use crate::iokit::{self, Service};
use crate::value::Value;
use macmetry_core::peripherals::{UsbDevice, bos_speed_mbps, device_name};
use std::collections::{HashMap, HashSet};

/// `tIOUSBHostConnectionSpeed`, in Mb/s.
fn speed_mbps(code: i64) -> Option<f64> {
    match code {
        1 => Some(12.0),
        2 => Some(1.5),
        3 => Some(480.0),
        4 => Some(5000.0),
        5 => Some(10_000.0),
        6 => Some(20_000.0),
        _ => None,
    }
}

fn device(id: u64, properties: &Value) -> UsbDevice {
    let text = |key: &str| properties.get(key).and_then(Value::as_str).map(device_name).filter(|s| !s.is_empty());
    let number = |key: &str| properties.get(key).and_then(Value::as_i64);
    UsbDevice {
        id,
        name: text("USB Product Name").unwrap_or_default(),
        vendor: text("USB Vendor Name"),
        speed_mbps: number("USBSpeed").and_then(speed_mbps),
        supports_mbps: None,
        hub: number("bDeviceClass") == Some(9),
        parent: None,
    }
}

/// The nearest entry above this one that is one of `devices`: the hub it is plugged into.
fn hub_above(service: &Service, devices: &HashSet<u64>) -> Option<u64> {
    let mut at = service.parent()?;
    for _ in 0..16 {
        if let Some(id) = at.entry_id().filter(|id| devices.contains(id)) {
            return Some(id);
        }
        at = at.parent()?;
    }
    None
}

/// Reads the bus, asking each device what it supports only the first time it is seen.
#[derive(Debug, Default)]
pub struct Reader {
    /// By registry id, which macOS never gives to a second device.
    asked: HashMap<u64, Option<f64>>,
}

impl Reader {
    /// Every USB device plugged in, hubs included.
    pub fn devices(&mut self) -> Result<Vec<UsbDevice>> {
        let found = read(&mut self.asked)?;
        self.asked.retain(|id, _| found.iter().any(|d| d.id == *id));
        Ok(found)
    }
}

/// Every USB device plugged in, hubs included, asking each one afresh.
pub fn devices() -> Result<Vec<UsbDevice>> {
    read(&mut HashMap::new())
}

fn read(asked: &mut HashMap<u64, Option<f64>>) -> Result<Vec<UsbDevice>> {
    let services = iokit::services("IOUSBHostDevice")?;
    let ids: HashSet<u64> = services.iter().filter_map(Service::entry_id).collect();
    let mut out = Vec::new();
    for service in &services {
        // A device unplugged while this runs has nothing left to say.
        let (Some(id), Ok(properties)) = (service.entry_id(), service.properties()) else { continue };
        let mut found = device(id, &properties);
        found.parent = hub_above(service, &ids);
        // Only USB 2.01 and later have the descriptor.
        if properties.get("bcdUSB").and_then(Value::as_i64).is_some_and(|v| v >= 0x0201) {
            found.supports_mbps =
                *asked.entry(id).or_insert_with(|| plugin::bos(service).as_deref().and_then(bos_speed_mbps));
        }
        // What it is doing now it can plainly do.
        if let (Some(now), Some(said)) = (found.speed_mbps, found.supports_mbps) {
            found.supports_mbps = Some(said.max(now));
        }
        out.push(found);
    }
    Ok(out)
}

/// The one call on a device's plug-in interface that a descriptor request needs.
mod plugin {
    use crate::com::{Interface, Unknown, Uuid};
    use crate::iokit::Service;
    use std::ffi::c_void;

    const DEVICE_USER_CLIENT: Uuid =
        Uuid([0x9d, 0xc7, 0xb7, 0x80, 0x9e, 0xc0, 0x11, 0xd4, 0xa5, 0x4f, 0x00, 0x0a, 0x27, 0x05, 0x28, 0x61]);
    /// `IOUSBDeviceInterface182`, the first with a request that gives up after a while.
    const DEVICE_182: Uuid =
        Uuid([0x15, 0x2f, 0xc4, 0x96, 0x48, 0x91, 0x11, 0xd5, 0x9d, 0x52, 0x00, 0x0a, 0x27, 0x80, 0x1e, 0x86]);

    #[repr(C)]
    struct Request {
        request_type: u8,
        request: u8,
        value: u16,
        index: u16,
        length: u16,
        data: *mut c_void,
        done: u32,
        no_data_timeout_ms: u32,
        completion_timeout_ms: u32,
    }

    /// `IOUSBDeviceInterface182` up to `DeviceRequestTO`, its function number 30 in `IOUSBLib.h` counting the reserved
    /// one as 0. What comes between would open, reset or configure the device, so it is opaque and cannot be called.
    #[repr(C)]
    struct DeviceMethods {
        unknown: Unknown,
        unused: [*const c_void; 26],
        request: unsafe extern "C" fn(*mut c_void, *mut Request) -> i32,
    }

    /// Asks for `buf.len()` bytes of the BOS and returns how many came.
    fn get_bos(device: &Interface<DeviceMethods>, buf: &mut [u8]) -> Option<usize> {
        let mut request = Request {
            // From the device, a standard request, about the device itself.
            request_type: 0x80,
            // GET_DESCRIPTOR, of type BOS.
            request: 6,
            value: 0x0f00,
            index: 0,
            length: u16::try_from(buf.len()).ok()?,
            data: buf.as_mut_ptr().cast(),
            done: 0,
            no_data_timeout_ms: 500,
            completion_timeout_ms: 500,
        };
        // SAFETY: `data` is valid for `length` bytes until the call returns.
        let rc = unsafe { (device.table().request)(device.this(), &mut request) };
        (rc == 0).then(|| (request.done as usize).min(buf.len()))
    }

    /// The device's whole BOS, or `None` when it has none or will not be asked.
    pub fn bos(service: &Service) -> Option<Vec<u8>> {
        let device = Interface::<DeviceMethods>::open(service, DEVICE_USER_CLIENT, DEVICE_182).ok()?;
        let mut head = [0u8; 5];
        if get_bos(&device, &mut head)? < 5 {
            return None;
        }
        // The header says how long the whole is; no real one comes close to the limit.
        let total = usize::from(u16::from_le_bytes([head[2], head[3]])).min(1024);
        let mut all = vec![0u8; total];
        let got = get_bos(&device, &mut all)?;
        all.truncate(got);
        Some(all)
    }

    #[cfg(test)]
    #[test]
    fn the_request_is_in_the_slot_the_header_gives() {
        assert_eq!(std::mem::offset_of!(DeviceMethods, request), 30 * std::mem::size_of::<usize>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_device_from_its_properties() {
        let properties = Value::Dict(
            [
                ("USB Product Name".to_string(), Value::Str("Flash\nDrive".into())),
                ("USBSpeed".to_string(), Value::Int(3)),
                ("bDeviceClass".to_string(), Value::Int(9)),
            ]
            .into_iter()
            .collect(),
        );
        let found = device(7, &properties);
        assert_eq!(
            (found.name.as_str(), found.vendor, found.speed_mbps, found.hub),
            ("FlashDrive", None, Some(480.0), true)
        );
        assert_eq!(speed_mbps(0), None);
    }

    #[test]
    fn reading_the_bus_works_with_or_without_devices() {
        let found = devices().unwrap();
        for device in &found {
            assert!(device.parent.is_none_or(|p| found.iter().any(|d| d.id == p)));
        }
    }
}
