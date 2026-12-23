//! SMART data of the physical drives, read through the plug-ins macOS ships for it (`NVMeSMARTLib` and
//! `SMARTLib`). No password is needed.
//!
//! **Read only.** The interfaces also offer self-tests, settings and log writes. Those methods are declared as opaque
//! pointers, so this code cannot call them.
//!
//! The parsers take bytes and are tested with data captured from real drives.

use crate::disk::{self, FsEntry};
use crate::error::{Result, SysError};
use crate::iokit::{self, Service};
use crate::value::Value;
use macmetry_core::health::{DriveHealth, Flags, HealthAttribute, HealthStatus, drive_id};

const NVME_LOG: usize = 512;
const ATA_PAGE: usize = 512;
/// The attribute table of an ATA SMART page: 30 entries of 12 bytes after a 2 byte revision.
const ATA_ENTRIES: usize = 30;

/// The NVMe SMART / Health Information log (log page 02h). Counters the specification stores in 128 bits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NvmeLog {
    /// Bit 0 spare below threshold, 1 temperature, 2 reliability degraded, 3 read only, 4 volatile backup failed.
    pub critical_warning: u8,
    /// Kelvin; 0 when the drive does not report it.
    pub temperature_k: u16,
    pub available_spare_pct: u8,
    pub spare_threshold_pct: u8,
    /// Can exceed 100 when a drive is used past its rating.
    pub percentage_used: u8,
    /// In units of 1000 blocks of 512 bytes.
    pub data_units_read: u128,
    pub data_units_written: u128,
    pub host_reads: u128,
    pub host_writes: u128,
    pub busy_minutes: u128,
    pub power_cycles: u128,
    pub power_on_hours: u128,
    pub unsafe_shutdowns: u128,
    pub media_errors: u128,
    pub error_log_entries: u128,
}

pub fn parse_nvme_log(data: &[u8]) -> Result<NvmeLog> {
    if data.len() < NVME_LOG {
        return Err(SysError::parse("the NVMe health log", format!("{} bytes instead of {NVME_LOG}", data.len())));
    }
    let wide = |at: usize| u128::from_le_bytes(data[at..at + 16].try_into().expect("16 bytes"));
    Ok(NvmeLog {
        critical_warning: data[0],
        temperature_k: u16::from_le_bytes([data[1], data[2]]),
        available_spare_pct: data[3],
        spare_threshold_pct: data[4],
        percentage_used: data[5],
        data_units_read: wide(32),
        data_units_written: wide(48),
        host_reads: wide(64),
        host_writes: wide(80),
        busy_minutes: wide(96),
        power_cycles: wide(112),
        power_on_hours: wide(128),
        unsafe_shutdowns: wide(144),
        media_errors: wide(160),
        error_log_entries: wide(176),
    })
}

/// One ATA SMART attribute. What `id` means beyond a few common numbers depends on the maker.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AtaAttribute {
    pub id: u8,
    pub flags: u16,
    pub current: u8,
    pub worst: u8,
    /// The maker's threshold; `None` when the drive gave no threshold page.
    pub threshold: Option<u8>,
    /// The 6 raw bytes as a little-endian number.
    pub raw: u64,
}

/// A page is valid when its bytes add up to zero.
fn checksum_ok(page: &[u8]) -> bool {
    page.iter().fold(0u8, |sum, b| sum.wrapping_add(*b)) == 0
}

/// Reads the attribute table of an ATA SMART data page, adding thresholds when there is a threshold page.
pub fn parse_ata(data: &[u8], thresholds: Option<&[u8]>) -> Result<Vec<AtaAttribute>> {
    if data.len() < ATA_PAGE {
        return Err(SysError::parse("the SMART data page", format!("{} bytes instead of {ATA_PAGE}", data.len())));
    }
    if !checksum_ok(&data[..ATA_PAGE]) {
        return Err(SysError::parse("the SMART data page", "its checksum is wrong"));
    }
    let entries = |page: &[u8]| -> Vec<[u8; 12]> {
        (0..ATA_ENTRIES).map(|i| page[2 + i * 12..14 + i * 12].try_into().expect("12 bytes")).collect()
    };
    // A bad or short threshold page costs only the thresholds.
    let limits = thresholds.filter(|p| p.len() >= ATA_PAGE && checksum_ok(&p[..ATA_PAGE])).map(entries);
    Ok(entries(data)
        .into_iter()
        .filter(|e| e[0] != 0)
        .map(|e| AtaAttribute {
            id: e[0],
            flags: u16::from_le_bytes([e[1], e[2]]),
            current: e[3],
            worst: e[4],
            threshold: limits.as_ref().and_then(|l| l.iter().find(|t| t[0] == e[0]).map(|t| t[1])),
            raw: u64::from_le_bytes([e[5], e[6], e[7], e[8], e[9], e[10], 0, 0]),
        })
        .collect())
}

/// What the drive said about itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Reading {
    Nvme(NvmeLog),
    Ata {
        attributes: Vec<AtaAttribute>,
        /// The drive's own verdict: a threshold was crossed. `None` when it could not be asked.
        failing: Option<bool>,
    },
    /// macOS offers no SMART data for this drive (most USB enclosures).
    #[default]
    Unsupported,
    /// The drive should answer and did not.
    Failed(String),
}

/// One physical drive.
#[derive(Clone, Default, PartialEq)]
pub struct Drive {
    /// For example `disk0`.
    pub bsd_name: String,
    pub model: String,
    pub firmware: String,
    /// Used only to recognise the same drive again. Never shown, stored or sent: see [`Drive::serial`].
    serial: String,
    /// `PCI-Express`, `SATA`, `USB`...
    pub link: String,
    pub internal: bool,
    pub solid_state: Option<bool>,
    pub size: u64,
    /// The disk, partition and APFS volume names found below the drive, to match mounted volumes.
    pub devices: Vec<String>,
    pub reading: Reading,
}

impl Drive {
    /// The serial number, only to derive an opaque identity from it.
    pub fn serial(&self) -> &str {
        &self.serial
    }
}

impl std::fmt::Debug for Drive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drive")
            .field("bsd_name", &self.bsd_name)
            .field("model", &self.model)
            .field("link", &self.link)
            .field("internal", &self.internal)
            .field("size", &self.size)
            .field("reading", &self.reading)
            .finish_non_exhaustive()
    }
}

fn text(dictionary: Option<&Value>, key: &str) -> String {
    dictionary.and_then(|d| d.get(key)).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

/// Fills a [`Drive`] from the properties of its `IOBlockStorageDevice`. Disk images return `None`.
pub fn drive_from(device: &Value) -> Option<Drive> {
    let protocol = device.get("Protocol Characteristics");
    let about = device.get("Device Characteristics");
    let link = text(protocol, "Physical Interconnect");
    if link == "Virtual Interface" {
        return None;
    }
    Some(Drive {
        model: text(about, "Product Name"),
        firmware: text(about, "Product Revision Level"),
        serial: text(about, "Serial Number"),
        internal: text(protocol, "Physical Interconnect Location") == "Internal",
        solid_state: match text(about, "Medium Type").as_str() {
            "Solid State" => Some(true),
            "Rotational" => Some(false),
            _ => None,
        },
        link,
        ..Drive::default()
    })
}

/// How deep the walk below a drive goes, and how many entries it visits.
const MAX_DEPTH: usize = 12;
const MAX_ENTRIES: usize = 512;

/// Collects the BSD names below a drive, and the size of its whole-disk media.
fn walk(entry: &Service, depth: usize, seen: &mut usize, drive: &mut Drive) {
    if depth > MAX_DEPTH {
        return;
    }
    for child in entry.children() {
        *seen += 1;
        if *seen > MAX_ENTRIES {
            return;
        }
        if let Ok(props) = child.properties()
            && let Some(name) = props.get("BSD Name").and_then(Value::as_str)
        {
            if drive.bsd_name.is_empty() && props.get("Whole").and_then(Value::as_bool) == Some(true) {
                drive.bsd_name = name.to_string();
                drive.size = props.get("Size").and_then(Value::as_u64).unwrap_or(0);
            }
            drive.devices.push(name.to_string());
        }
        walk(&child, depth + 1, seen, drive);
    }
}

fn is_true(props: &Value, key: &str) -> bool {
    props.get(key).and_then(Value::as_bool) == Some(true)
}

/// Every physical drive, with what it reports. Drives that cannot report are listed too.
pub fn read_drives() -> Result<Vec<Drive>> {
    let mut drives = Vec::new();
    for device in iokit::services("IOBlockStorageDevice")? {
        let Ok(props) = device.properties() else { continue };
        let Some(mut drive) = drive_from(&props) else { continue };
        walk(&device, 0, &mut 0, &mut drive);
        if drive.bsd_name.is_empty() {
            continue;
        }
        drive.reading = match read_pages(&device, &props) {
            None => Reading::Unsupported,
            Some(pages) => pages.and_then(|p| p.parse()).unwrap_or_else(|e| Reading::Failed(e.to_string())),
        };
        drives.push(drive);
    }
    drives.sort_by(|a, b| a.bsd_name.cmp(&b.bsd_name));
    Ok(drives)
}

/// The pages as the drive sent them.
// A short-lived value on the stack, a few per reading: boxing would only add an allocation.
#[allow(clippy::large_enum_variant)]
enum Pages {
    Nvme([u8; NVME_LOG]),
    Ata { data: [u8; ATA_PAGE], thresholds: Option<[u8; ATA_PAGE]>, failing: Option<bool> },
}

impl Pages {
    fn parse(self) -> Result<Reading> {
        Ok(match self {
            Self::Nvme(log) => Reading::Nvme(parse_nvme_log(&log)?),
            Self::Ata { data, thresholds, failing } => {
                Reading::Ata { attributes: parse_ata(&data, thresholds.as_ref().map(|t| &t[..]))?, failing }
            }
        })
    }
}

/// `None` when the drive offers no SMART.
fn read_pages(device: &Service, props: &Value) -> Option<Result<Pages>> {
    if is_true(props, "NVMe SMART Capable") {
        Some(plugin::nvme(device))
    } else if is_true(props, "SMART Capable") {
        Some(plugin::ata(device))
    } else {
        None
    }
}

/// The attribute table ends here in an ATA page; what follows belongs to the maker and could identify a drive.
const ATA_TABLE_END: usize = 362;

/// Removes everything after the attribute table and repairs the checksum.
pub fn scrub_ata(mut page: [u8; ATA_PAGE]) -> [u8; ATA_PAGE] {
    page[ATA_TABLE_END..].fill(0);
    page[ATA_PAGE - 1] = page.iter().fold(0u8, |s, b| s.wrapping_add(*b)).wrapping_neg();
    page
}

/// The pages of every drive that has them, without identifiers, to be saved as test fixtures.
pub fn capture() -> Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    for device in iokit::services("IOBlockStorageDevice")? {
        let Ok(props) = device.properties() else { continue };
        let Some(mut drive) = drive_from(&props) else { continue };
        walk(&device, 0, &mut 0, &mut drive);
        match read_pages(&device, &props).transpose()? {
            Some(Pages::Nvme(log)) => out.push((format!("{}-nvme.bin", drive.bsd_name), log.to_vec())),
            Some(Pages::Ata { data, thresholds, .. }) => {
                out.push((format!("{}-ata-data.bin", drive.bsd_name), scrub_ata(data).to_vec()));
                if let Some(t) = thresholds {
                    out.push((format!("{}-ata-thresholds.bin", drive.bsd_name), scrub_ata(t).to_vec()));
                }
            }
            None => {}
        }
    }
    out.sort();
    Ok(out)
}

/// Bytes in one NVMe "data unit".
const DATA_UNIT: u128 = 1000 * 512;

fn saturate(value: u128) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn line(key: &str, raw: impl ToString) -> HealthAttribute {
    HealthAttribute { key: key.into(), raw: raw.to_string(), ..Default::default() }
}

fn fill_nvme(health: &mut DriveHealth, log: &NvmeLog) -> Flags {
    health.percentage_used = Some(log.percentage_used);
    health.spare_pct = Some(log.available_spare_pct);
    health.spare_threshold_pct = Some(log.spare_threshold_pct);
    health.temperature_c = (log.temperature_k > 0).then(|| f64::from(log.temperature_k) - 273.0);
    health.written_bytes = Some(saturate(log.data_units_written.saturating_mul(DATA_UNIT)));
    health.read_bytes = Some(saturate(log.data_units_read.saturating_mul(DATA_UNIT)));
    health.power_on_hours = Some(saturate(log.power_on_hours));
    health.power_cycles = Some(saturate(log.power_cycles));
    health.unsafe_shutdowns = Some(saturate(log.unsafe_shutdowns));
    health.media_errors = Some(saturate(log.media_errors));
    health.attributes = vec![
        line("critical_warning", format!("{:#04x}", log.critical_warning)),
        line("temperature_k", log.temperature_k),
        line("spare", format!("{}%", log.available_spare_pct)),
        line("spare_threshold", format!("{}%", log.spare_threshold_pct)),
        line("percentage_used", format!("{}%", log.percentage_used)),
        line("data_units_read", log.data_units_read),
        line("data_units_written", log.data_units_written),
        line("host_reads", log.host_reads),
        line("host_writes", log.host_writes),
        line("busy_minutes", log.busy_minutes),
        line("power_cycles", log.power_cycles),
        line("power_on_hours", log.power_on_hours),
        line("unsafe_shutdowns", log.unsafe_shutdowns),
        line("media_errors", log.media_errors),
        line("error_log_entries", log.error_log_entries),
    ];
    let warning = |bit: u8| log.critical_warning & (1 << bit) != 0;
    Flags {
        // The spare bit matters on its own only when the numbers do not already say it.
        failing: warning(0) && log.available_spare_pct >= log.spare_threshold_pct,
        degraded: warning(2) || warning(4),
        read_only: warning(3),
        attribute_crossed: false,
    }
}

/// The names of the ATA numbers that drive makers agree on. Everything else is `unknown`.
fn ata_key(id: u8) -> &'static str {
    match id {
        5 => "reallocated",
        9 => "power_on_hours",
        12 => "power_cycles",
        174 | 192 => "unsafe_shutdowns",
        194 => "temperature",
        197 => "pending",
        198 => "uncorrectable",
        241 => "total_written",
        242 => "total_read",
        _ => "unknown",
    }
}

fn fill_ata(health: &mut DriveHealth, attributes: &[AtaAttribute], failing: Option<bool>) -> Flags {
    let raw = |ids: &[u8]| ids.iter().find_map(|id| attributes.iter().find(|a| a.id == *id)).map(|a| a.raw);
    // Counters can pack more than one number; the count is in the low 32 bits.
    let count = |ids: &[u8]| raw(ids).map(|v| v & 0xFFFF_FFFF);
    health.power_on_hours = count(&[9]);
    health.power_cycles = count(&[12]);
    health.unsafe_shutdowns = count(&[174, 192]);
    health.reallocated_sectors = count(&[5]);
    health.pending_sectors = count(&[197]);
    health.media_errors = count(&[198]);
    health.temperature_c = raw(&[194]).map(|v| (v & 0xFF) as f64).filter(|c| (1.0..120.0).contains(c));
    // Wear, spare and totals written are left out: their attribute numbers and units differ from maker to maker.
    health.attributes = attributes
        .iter()
        .map(|a| HealthAttribute {
            id: Some(a.id),
            key: ata_key(a.id).into(),
            current: Some(a.current),
            worst: Some(a.worst),
            threshold: a.threshold,
            raw: a.raw.to_string(),
        })
        .collect();
    Flags {
        failing: failing == Some(true),
        // Bit 0 marks an attribute that predicts failure when it reaches its threshold.
        attribute_crossed: attributes
            .iter()
            .any(|a| a.flags & 1 != 0 && a.threshold.is_some_and(|t| t > 0 && a.current <= t)),
        ..Flags::default()
    }
}

/// The names of the mounted volumes that live on a drive.
pub fn volumes_on(drive: &Drive, mounted: &[FsEntry], root_name: &str) -> Vec<String> {
    disk::volumes_from(mounted, root_name)
        .into_iter()
        .filter(|v| {
            mounted
                .iter()
                .find(|e| e.on == v.mount_point)
                .and_then(|e| e.from.strip_prefix("/dev/"))
                .is_some_and(|from| drive.devices.iter().any(|d| d == from))
        })
        .map(|v| v.name)
        .collect()
}

/// Turns what a drive reported into its health, with a verdict.
pub fn health_of(drive: &Drive, volumes: Vec<String>) -> DriveHealth {
    let mut health = DriveHealth {
        id: drive_id(&drive.model, drive.serial(), drive.size),
        bsd_name: drive.bsd_name.clone(),
        model: drive.model.clone(),
        firmware: drive.firmware.clone(),
        link: drive.link.clone(),
        internal: drive.internal,
        solid_state: drive.solid_state,
        size: drive.size,
        volumes,
        ..DriveHealth::default()
    };
    let flags = match &drive.reading {
        Reading::Nvme(log) => {
            health.status = HealthStatus::Read;
            fill_nvme(&mut health, log)
        }
        Reading::Ata { attributes, failing } => {
            health.status = HealthStatus::Read;
            fill_ata(&mut health, attributes, *failing)
        }
        Reading::Unsupported => Flags::default(),
        Reading::Failed(message) => {
            health.status = HealthStatus::Failed(message.clone());
            Flags::default()
        }
    };
    health.judge(flags);
    health
}

/// The health of every physical drive.
pub fn health() -> Result<Vec<DriveHealth>> {
    let mounted = disk::read_filesystems()?;
    let root = disk::startup_volume_name();
    Ok(read_drives()?.iter().map(|d| health_of(d, volumes_on(d, &mounted, &root))).collect())
}

mod plugin {
    //! The `IOCFPlugIn` side: create the plug-in for a service, ask it for the SMART interface, read.

    use super::{ATA_PAGE, NVME_LOG, Pages};
    use crate::cf::{CFTypeRef, Owned};
    use crate::error::{Result, SysError};
    use crate::iokit::Service;
    use std::ffi::c_void;

    /// `CFUUIDBytes`, passed by value to `QueryInterface`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Uuid([u8; 16]);

    const PLUGIN_INTERFACE: Uuid =
        Uuid([0xC2, 0x44, 0xE8, 0x58, 0x10, 0x9C, 0x11, 0xD4, 0x91, 0xD4, 0x00, 0x50, 0xE4, 0xC6, 0x42, 0x6F]);
    const NVME_CLIENT: Uuid =
        Uuid([0xAA, 0x0F, 0xA6, 0xF9, 0xC2, 0xD6, 0x45, 0x7F, 0xB1, 0x0B, 0x59, 0xA1, 0x32, 0x53, 0x29, 0x2F]);
    const NVME_INTERFACE: Uuid =
        Uuid([0xCC, 0xD1, 0xDB, 0x19, 0xFD, 0x9A, 0x4D, 0xAF, 0xBF, 0x95, 0x12, 0x45, 0x4B, 0x23, 0x0A, 0xB6]);
    const ATA_CLIENT: Uuid =
        Uuid([0x24, 0x51, 0x4B, 0x7A, 0x28, 0x04, 0x11, 0xD6, 0x8A, 0x02, 0x00, 0x30, 0x65, 0x70, 0x48, 0x66]);
    const ATA_INTERFACE: Uuid =
        Uuid([0x08, 0xAB, 0xE2, 0x1C, 0x20, 0xD4, 0x11, 0xD6, 0x8D, 0xF6, 0x00, 0x03, 0x93, 0x5A, 0x76, 0xB2]);

    /// The start of every COM-style interface.
    #[repr(C)]
    struct Unknown {
        reserved: *const c_void,
        query_interface: unsafe extern "C" fn(*mut c_void, Uuid, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "C" fn(*mut c_void) -> u32,
        release: unsafe extern "C" fn(*mut c_void) -> u32,
    }

    /// `IONVMeSMARTInterface`, up to the one method used.
    #[repr(C)]
    struct NvmeMethods {
        unknown: Unknown,
        version: u16,
        revision: u16,
        read_data: unsafe extern "C" fn(*mut c_void, *mut u8) -> i32,
    }

    /// `IOATASMARTInterface`. Methods that change the drive are opaque so they cannot be called.
    #[repr(C)]
    struct AtaMethods {
        unknown: Unknown,
        version: u16,
        revision: u16,
        enable_operations: *const c_void,
        enable_autosave: *const c_void,
        return_status: unsafe extern "C" fn(*mut c_void, *mut u8) -> i32,
        execute_offline: *const c_void,
        read_data: unsafe extern "C" fn(*mut c_void, *mut u8) -> i32,
        validate_data: *const c_void,
        read_thresholds: unsafe extern "C" fn(*mut c_void, *mut u8) -> i32,
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOCreatePlugInInterfaceForService(
            service: u32,
            plugin_type: CFTypeRef,
            interface_type: CFTypeRef,
            interface: *mut *mut *mut Unknown,
            score: *mut i32,
        ) -> i32;
        fn IODestroyPlugInInterface(interface: *mut *mut Unknown) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFUUIDCreateFromUUIDBytes(alloc: CFTypeRef, bytes: Uuid) -> CFTypeRef;
    }

    fn uuid(bytes: Uuid) -> Result<Owned> {
        // SAFETY: a null allocator means the default one; the result follows the Create rule.
        unsafe { Owned::from_create(CFUUIDCreateFromUUIDBytes(std::ptr::null(), bytes)) }
            .ok_or_else(|| SysError::parse("a plug-in identifier", "it could not be created"))
    }

    /// A SMART interface and the plug-in that made it, both released on drop.
    struct Interface<M> {
        plugin: *mut *mut Unknown,
        methods: *mut *mut M,
    }

    impl<M> Interface<M> {
        fn open(service: &Service, client: Uuid, interface: Uuid) -> Result<Self> {
            let (client, base, wanted) = (uuid(client)?, uuid(PLUGIN_INTERFACE)?, interface);
            let mut plugin: *mut *mut Unknown = std::ptr::null_mut();
            let mut score = 0i32;
            // SAFETY: the service is alive, both identifiers are CFUUIDs and the out pointers are valid.
            let rc = unsafe {
                IOCreatePlugInInterfaceForService(
                    service.raw(),
                    client.as_ptr(),
                    base.as_ptr(),
                    &mut plugin,
                    &mut score,
                )
            };
            if rc != 0 || plugin.is_null() {
                return Err(SysError::kern("IOCreatePlugInInterfaceForService", rc));
            }
            let mut found: *mut c_void = std::ptr::null_mut();
            // SAFETY: `plugin` is a live interface whose table starts with `Unknown`.
            let result = unsafe { ((**plugin).query_interface)(plugin.cast(), wanted, &mut found) };
            if result != 0 || found.is_null() {
                // SAFETY: the plug-in was created above and is destroyed once.
                unsafe { IODestroyPlugInInterface(plugin) };
                return Err(SysError::kern("QueryInterface", result));
            }
            Ok(Self { plugin, methods: found.cast() })
        }

        fn table(&self) -> &M {
            // SAFETY: `methods` points at the interface's table, alive until drop.
            unsafe { &**self.methods }
        }

        fn this(&self) -> *mut c_void {
            self.methods.cast()
        }
    }

    impl<M> Drop for Interface<M> {
        fn drop(&mut self) {
            // SAFETY: every interface table starts with `Unknown`; each pointer is released exactly once.
            unsafe {
                let unknown = self.methods.cast::<*mut Unknown>();
                ((**unknown).release)(self.this());
                IODestroyPlugInInterface(self.plugin);
            }
        }
    }

    pub(super) fn nvme(service: &Service) -> Result<Pages> {
        let smart = Interface::<NvmeMethods>::open(service, NVME_CLIENT, NVME_INTERFACE)?;
        let mut data = [0u8; NVME_LOG];
        // SAFETY: `data` is the 512 bytes of `NVMeSMARTData`.
        let rc = unsafe { (smart.table().read_data)(smart.this(), data.as_mut_ptr()) };
        if rc != 0 {
            return Err(SysError::kern("SMARTReadData", rc));
        }
        Ok(Pages::Nvme(data))
    }

    pub(super) fn ata(service: &Service) -> Result<Pages> {
        let smart = Interface::<AtaMethods>::open(service, ATA_CLIENT, ATA_INTERFACE)?;
        let (mut data, mut limits) = ([0u8; ATA_PAGE], [0u8; ATA_PAGE]);
        // SAFETY: `data` is the 512 bytes of `ATASMARTData`.
        let rc = unsafe { (smart.table().read_data)(smart.this(), data.as_mut_ptr()) };
        if rc != 0 {
            return Err(SysError::kern("SMARTReadData", rc));
        }
        // SAFETY: `limits` is the 512 bytes of `ATASMARTDataThresholds`.
        let has_limits = unsafe { (smart.table().read_thresholds)(smart.this(), limits.as_mut_ptr()) } == 0;
        let mut exceeded = 0u8;
        // SAFETY: `exceeded` is a `Boolean`.
        let asked = unsafe { (smart.table().return_status)(smart.this(), &mut exceeded) } == 0;
        Ok(Pages::Ata { data, thresholds: has_limits.then_some(limits), failing: asked.then_some(exceeded != 0) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nvme_bytes() -> [u8; NVME_LOG] {
        let mut d = [0u8; NVME_LOG];
        d[0] = 1;
        d[1..3].copy_from_slice(&311u16.to_le_bytes());
        d[3] = 9;
        d[4] = 10;
        d[5] = 104;
        d[48..64].copy_from_slice(&61_328_125u128.to_le_bytes());
        d[160..176].copy_from_slice(&41u128.to_le_bytes());
        d
    }

    #[test]
    fn reads_the_nvme_log_fields_at_their_offsets() {
        let log = parse_nvme_log(&nvme_bytes()).unwrap();
        assert_eq!((log.critical_warning, log.temperature_k, log.percentage_used), (1, 311, 104));
        assert_eq!((log.available_spare_pct, log.spare_threshold_pct), (9, 10));
        assert_eq!((log.data_units_written, log.media_errors, log.data_units_read), (61_328_125, 41, 0));
    }

    #[test]
    fn a_short_nvme_log_is_refused() {
        assert!(parse_nvme_log(&[0; 511]).is_err());
    }

    /// A page with the given 12 byte entries and a correct checksum.
    fn page(entries: &[[u8; 12]]) -> [u8; ATA_PAGE] {
        let mut p = [0u8; ATA_PAGE];
        for (i, e) in entries.iter().enumerate() {
            p[2 + i * 12..14 + i * 12].copy_from_slice(e);
        }
        p[511] = p.iter().fold(0u8, |s, b| s.wrapping_add(*b)).wrapping_neg();
        p
    }

    #[test]
    fn reads_ata_attributes_and_matches_thresholds_by_id() {
        let data =
            page(&[[9, 0x32, 0, 97, 96, 0xB2, 0x36, 0, 0, 0, 0, 0], [5, 0x33, 0, 100, 100, 0, 0, 0, 0, 0, 0, 0]]);
        let limits = page(&[[5, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]]);
        let found = parse_ata(&data, Some(&limits)).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].id, found[0].current, found[0].worst, found[0].raw), (9, 97, 96, 14_002));
        assert_eq!(found[0].threshold, None);
        assert_eq!(found[1].threshold, Some(10));
    }

    #[test]
    fn a_corrupt_page_is_refused_and_corrupt_thresholds_are_left_out() {
        let good = page(&[[5, 0, 0, 100, 100, 0, 0, 0, 0, 0, 0, 0]]);
        let mut bad = good;
        bad[20] ^= 1;
        assert!(parse_ata(&bad, None).is_err());
        assert!(parse_ata(&good[..100], None).is_err());
        assert_eq!(parse_ata(&good, Some(&bad)).unwrap()[0].threshold, None);
    }

    #[test]
    fn reads_pages_captured_from_real_drives() {
        let one = parse_nvme_log(include_bytes!("../tests/fixtures/intel-macpro7-1/smart/disk0-nvme.bin")).unwrap();
        assert_eq!((one.percentage_used, one.available_spare_pct, one.media_errors), (8, 100, 0));
        let other = parse_nvme_log(include_bytes!("../tests/fixtures/intel-macpro7-1/smart/disk1-nvme.bin")).unwrap();
        assert_eq!(other.media_errors, 8);
        let table = parse_ata(
            include_bytes!("../tests/fixtures/intel-macpro7-1/smart/disk3-ata-data.bin"),
            Some(include_bytes!("../tests/fixtures/intel-macpro7-1/smart/disk3-ata-thresholds.bin")),
        )
        .unwrap();
        let hours = table.iter().find(|a| a.id == 9).unwrap();
        assert!(hours.raw > 13_000 && hours.threshold == Some(50));
    }

    fn captured(name: &str) -> Drive {
        let reading = match name {
            "disk1" => Reading::Nvme(
                parse_nvme_log(include_bytes!("../tests/fixtures/intel-macpro7-1/smart/disk1-nvme.bin")).unwrap(),
            ),
            _ => Reading::Ata {
                attributes: parse_ata(
                    include_bytes!("../tests/fixtures/intel-macpro7-1/smart/disk3-ata-data.bin"),
                    Some(include_bytes!("../tests/fixtures/intel-macpro7-1/smart/disk3-ata-thresholds.bin")),
                )
                .unwrap(),
                failing: Some(false),
            },
        };
        Drive { bsd_name: name.into(), model: "Example".into(), serial: "S1".into(), reading, ..Drive::default() }
    }

    #[test]
    fn a_real_nvme_drive_with_media_errors_asks_for_attention() {
        let h = health_of(&captured("disk1"), vec![]);
        assert_eq!((h.grade, h.percentage_used, h.spare_pct), (macmetry_core::Grade::Attention, Some(5), Some(100)));
        assert_eq!(h.written_bytes, Some(49_781_512 * 512_000));
        assert_eq!(h.temperature_c, Some(41.0));
    }

    #[test]
    fn a_sata_drive_leaves_unknown_numbers_out() {
        let h = health_of(&captured("disk3"), vec![]);
        assert_eq!(h.grade, macmetry_core::Grade::Good);
        assert_eq!((h.percentage_used, h.written_bytes, h.spare_pct), (None, None, None));
        assert_eq!((h.temperature_c, h.reallocated_sectors), (Some(40.0), Some(0)));
        assert!(h.attributes.iter().any(|a| a.key == "unknown"));
        assert!(!serde_json::to_string(&h).unwrap().contains("S1"));
    }

    #[test]
    fn volumes_are_matched_by_the_device_they_mount() {
        let entry = |from: &str, on: &str| FsEntry {
            from: from.into(),
            on: on.into(),
            fs_type: "apfs".into(),
            block_size: 4096,
            blocks: 10,
            available: 5,
            flags: libc::MNT_LOCAL as u32,
        };
        let mounted = [entry("/dev/disk2s4s1", "/"), entry("/dev/disk9s1", "/Volumes/Other")];
        let drive = Drive { devices: vec!["disk0".into(), "disk2s4s1".into()], ..Drive::default() };
        assert_eq!(volumes_on(&drive, &mounted, "Mac"), ["Mac"]);
    }

    #[test]
    fn scrubbing_keeps_the_table_and_a_valid_checksum() {
        let mut raw = page(&[[9, 0, 0, 100, 100, 7, 0, 0, 0, 0, 0, 0]]);
        raw[400] = 0x41;
        let clean = scrub_ata(raw);
        assert_eq!(clean[400], 0);
        assert_eq!(parse_ata(&clean, None).unwrap()[0].raw, 7);
    }

    #[test]
    fn disk_images_are_not_drives_and_the_serial_stays_hidden() {
        let device = |link: &str| {
            Value::from_plist_bytes(
                format!(
                    r#"<plist version="1.0"><dict><key>Protocol Characteristics</key><dict><key>Physical Interconnect</key><string>{link}</string><key>Physical Interconnect Location</key><string>Internal</string></dict><key>Device Characteristics</key><dict><key>Product Name</key><string>Example SSD </string><key>Serial Number</key><string>ABC123</string><key>Medium Type</key><string>Solid State</string></dict></dict></plist>"#
                )
                .as_bytes(),
            )
            .unwrap()
        };
        assert!(drive_from(&device("Virtual Interface")).is_none());
        let drive = drive_from(&device("SATA")).unwrap();
        assert_eq!((drive.model.as_str(), drive.internal, drive.solid_state), ("Example SSD", true, Some(true)));
        assert!(!format!("{drive:?}").contains("ABC123"));
    }

    #[test]
    #[ignore = "needs real drives: tools/live-tests.sh"]
    fn every_internal_drive_answers_without_a_password() {
        let drives = read_drives().unwrap();
        assert!(drives.iter().any(|d| d.internal), "a Mac has an internal drive");
        for d in drives.iter().filter(|d| d.internal) {
            assert!(matches!(d.reading, Reading::Nvme(_) | Reading::Ata { .. }), "{d:?}");
        }
    }
}
