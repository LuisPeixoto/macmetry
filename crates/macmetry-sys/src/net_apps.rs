//! What each app moves over the network, from the private `NetworkStatistics` framework that `nettop` and Activity
//! Monitor use. It needs no administrator rights and covers the connections of every user.
//!
//! The functions are looked up at run time, so a macOS version that drops one only switches this off. The kernel tells
//! of every connection that opens and closes, with its final counts, so a short one between two readings still counts.

use crate::cf::{CFTypeRef, Owned};
use crate::error::{Result, SysError};
use crate::ioreport::symbol;
use crate::process::{APPS_EVERY, executable_path};
use crate::value::Value;
use block2::{Block, RcBlock};
use macmetry_core::AppSpeed;
use macmetry_core::app_of;
use macmetry_core::traffic::speeds;
use macmetry_core::traffic::{AppTraffic, Connection, moved};
use parking_lot::Mutex;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_char, c_void};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant};

type Manager = *mut c_void;
type Source = *mut c_void;
type Queue = *mut c_void;
type AddedBlock = Block<dyn Fn(Source, *mut c_void)>;
type DictBlock = Block<dyn Fn(CFTypeRef)>;
type DoneBlock = Block<dyn Fn()>;

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: *const c_void) -> Queue;
    fn dispatch_release(object: *mut c_void);
}

/// The functions this module uses.
struct Api {
    create: unsafe extern "C" fn(CFTypeRef, Queue, &AddedBlock) -> Manager,
    destroy: unsafe extern "C" fn(Manager),
    add_tcp: unsafe extern "C" fn(Manager),
    add_udp: unsafe extern "C" fn(Manager),
    on_description: unsafe extern "C" fn(Source, &DictBlock),
    on_counts: unsafe extern "C" fn(Source, &DictBlock),
    on_removed: unsafe extern "C" fn(Source, &DoneBlock),
    query: unsafe extern "C" fn(Manager, &DoneBlock),
    query_descriptions: unsafe extern "C" fn(Manager, &DoneBlock),
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let path = c"/System/Library/PrivateFrameworks/NetworkStatistics.framework/NetworkStatistics";
        // SAFETY: a valid C string path; the library stays loaded for the life of the process.
        let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW) };
        if handle.is_null() {
            return None;
        }
        // SAFETY: each field has the signature its symbol is called with by `nettop`; a missing one yields `None`.
        unsafe {
            Some(Api {
                create: symbol(handle, c"NStatManagerCreate")?,
                destroy: symbol(handle, c"NStatManagerDestroy")?,
                add_tcp: symbol(handle, c"NStatManagerAddAllTCP")?,
                add_udp: symbol(handle, c"NStatManagerAddAllUDP")?,
                on_description: symbol(handle, c"NStatSourceSetDescriptionBlock")?,
                on_counts: symbol(handle, c"NStatSourceSetCountsBlock")?,
                on_removed: symbol(handle, c"NStatSourceSetRemovedBlock")?,
                query: symbol(handle, c"NStatManagerQueryAllSources")?,
                query_descriptions: symbol(handle, c"NStatManagerQueryAllSourcesDescriptions")?,
            })
        }
    })
    .as_ref()
}

/// Whether this macOS can say what each app moves.
pub fn available() -> bool {
    api().is_some()
}

/// Reads a `sockaddr`. `None` for anything that is not a whole IPv4 or IPv6 one.
fn socket_address(bytes: &[u8]) -> Option<(IpAddr, u16)> {
    let port = u16::from_be_bytes([*bytes.get(2)?, *bytes.get(3)?]);
    let ip = match i32::from(*bytes.get(1)?) {
        libc::AF_INET => IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes.get(4..8)?).ok()?)),
        libc::AF_INET6 => {
            let ip = Ipv6Addr::from(<[u8; 16]>::try_from(bytes.get(8..24)?).ok()?);
            ip.to_ipv4_mapped().map_or(IpAddr::V6(ip), IpAddr::V4)
        }
        _ => return None,
    };
    Some((ip, port))
}

type AppKey = (bool, String);

/// One connection the kernel told us about.
#[derive(Default)]
struct Entry {
    app: Option<AppKey>,
    loopback: Option<bool>,
    /// The counters at the last reading; `None` before the first.
    counted: Option<(u64, u64)>,
    /// Moved, but not yet given to an app because it is not known whose it is.
    pending: (u64, u64),
    protocol: String,
    remote: Option<(IpAddr, u16)>,
    listening: bool,
}

/// Adds up connections into apps. Separate from the framework so it can be tested with made-up readings.
struct Ledger {
    /// When watching began, in mach time. What a connection moved before that is not counted.
    since: u64,
    next: u64,
    open: HashMap<u64, Entry>,
    totals: BTreeMap<AppKey, (u64, u64)>,
}

impl Ledger {
    fn new(since: u64) -> Self {
        Self { since, next: 0, open: HashMap::new(), totals: BTreeMap::new() }
    }

    fn opened(&mut self) -> u64 {
        self.next += 1;
        self.open.insert(self.next, Entry::default());
        self.next
    }

    /// Takes in what the kernel says of connection `id`. `name_of` turns a process into its app.
    fn update(&mut self, id: u64, said: &Value, name_of: impl FnOnce(&Value) -> Option<AppKey>) {
        let Some(entry) = self.open.get_mut(&id) else { return };
        if entry.app.is_none() {
            entry.app = name_of(said);
        }
        if said.get("processID").is_some() {
            // The kernel names the kind of interface only when it is that kind: no `ifLoopback` means it is not.
            entry.loopback = Some(said.get("ifLoopback").and_then(Value::as_bool).unwrap_or(false));
        }
        if let Some(protocol) = said.get("provider").and_then(Value::as_str) {
            entry.protocol = protocol.to_string();
        }
        if let Some(address) = said.get("remoteAddress").and_then(Value::as_data) {
            entry.remote = socket_address(address).filter(|(ip, port)| !ip.is_unspecified() && *port != 0);
        }
        if let Some(state) = said.get("TCPState").and_then(Value::as_str) {
            entry.listening = matches!(state, "Listen" | "Closed");
        }
        let count = |key| said.get(key).and_then(Value::as_u64);
        if let (Some(rx), Some(tx)) = (count("rxBytes"), count("txBytes")) {
            // One opened since we started looking counts in full. One that was open before starts from what it has now;
            // the first thing said of those is zero, before the kernel has looked, and that is not a reading.
            let ours = count("startAbsoluteTime").is_some_and(|start| start >= self.since);
            let before = entry.counted.or_else(|| ours.then_some((0, 0)));
            if let Some((rx_before, tx_before)) = before {
                entry.pending.0 += rx.saturating_sub(rx_before);
                entry.pending.1 += tx.saturating_sub(tx_before);
                entry.counted = Some((rx.max(rx_before), tx.max(tx_before)));
            } else if rx + tx > 0 {
                entry.counted = Some((rx, tx));
            }
        }
        self.settle(id);
    }

    /// Gives what a connection moved to its app, once both are known. Loopback never leaves the Mac and is dropped.
    fn settle(&mut self, id: u64) {
        let Some(entry) = self.open.get_mut(&id) else { return };
        let (Some(app), Some(loopback)) = (&entry.app, entry.loopback) else { return };
        let (rx, tx) = std::mem::take(&mut entry.pending);
        if !loopback && rx + tx > 0 {
            let total = self.totals.entry(app.clone()).or_default();
            total.0 += rx;
            total.1 += tx;
        }
    }

    fn closed(&mut self, id: u64) {
        self.open.remove(&id);
    }

    fn live(&self) -> impl Iterator<Item = (&AppKey, &Entry, (IpAddr, u16))> {
        self.open.values().filter_map(|e| {
            let remote = e.remote.filter(|(ip, _)| !ip.is_loopback() && !e.listening && e.loopback != Some(true))?;
            Some((e.app.as_ref()?, e, remote))
        })
    }

    fn apps(&self) -> Vec<AppTraffic> {
        let mut all: BTreeMap<&AppKey, AppTraffic> = BTreeMap::new();
        for (key, &(rx_bytes, tx_bytes)) in &self.totals {
            all.entry(key).or_default().rx_bytes = rx_bytes;
            all.entry(key).or_default().tx_bytes = tx_bytes;
        }
        for (key, _, _) in self.live() {
            all.entry(key).or_default().connections += 1;
        }
        all.into_iter().map(|(key, a)| AppTraffic { is_app: key.0, name: key.1.clone(), ..a }).collect()
    }

    fn connections(&self, name: &str) -> Vec<Connection> {
        let mut out: Vec<Connection> = self
            .live()
            .filter(|(key, _, _)| key.1 == name)
            .map(|(_, e, (ip, port))| Connection { protocol: e.protocol.clone(), address: ip.to_string(), port })
            .collect();
        out.sort();
        out
    }
}

/// The app a connection is for. A system process can open one on behalf of an app; then it is the app's.
fn app_behind(said: &Value) -> Option<AppKey> {
    let pid = |key| said.get(key).and_then(Value::as_i64).and_then(|p| i32::try_from(p).ok()).filter(|&p| p > 0);
    let path = pid("epid").and_then(executable_path).or_else(|| pid("processID").and_then(executable_path));
    if let Some(path) = path {
        if let Some(app) = app_of(&path) {
            return Some((true, app.to_string()));
        }
        if let Some(name) = path.rsplit('/').next().filter(|n| !n.is_empty()) {
            return Some((false, name.to_string()));
        }
    }
    said.get("processName").and_then(Value::as_str).filter(|n| !n.is_empty()).map(|n| (false, n.to_string()))
}

/// Watches the connections of this Mac for as long as it lives.
pub struct NetMonitor {
    api: &'static Api,
    manager: Manager,
    queue: Queue,
    ledger: Arc<Mutex<Ledger>>,
}

// SAFETY: the framework runs every callback on the queue given to it and its calls may come from any thread; the state
// the callbacks share is behind a mutex.
unsafe impl Send for NetMonitor {}
// SAFETY: as above; every method only asks a question or reads what is behind the mutex.
unsafe impl Sync for NetMonitor {}

/// How long the kernel may take to answer.
const ANSWER: Duration = Duration::from_secs(2);

impl NetMonitor {
    pub fn new() -> Result<Self> {
        const WHAT: SysError = SysError::Unsupported("Network use per app");
        let api = api().ok_or(WHAT)?;
        let ledger = Arc::new(Mutex::new(Ledger::new(crate::mach::now())));
        // SAFETY: a valid C string and no attributes, which means a serial queue.
        let queue = unsafe { dispatch_queue_create(c"macmetry.network".as_ptr(), std::ptr::null()) };
        if queue.is_null() {
            return Err(WHAT);
        }
        let shared = Arc::clone(&ledger);
        let added = RcBlock::new(move |source: Source, _: *mut c_void| {
            if source.is_null() {
                return;
            }
            let id = shared.lock().opened();
            let heard = Arc::clone(&shared);
            let said = RcBlock::new(move |dictionary: CFTypeRef| {
                // SAFETY: the framework passes a dictionary that is valid during the call, or null.
                if let Some(dictionary) = unsafe { Owned::retain(dictionary) } {
                    heard.lock().update(id, &dictionary.to_value(), app_behind);
                }
            });
            let gone = Arc::clone(&shared);
            let removed = RcBlock::new(move || gone.lock().closed(id));
            // SAFETY: `source` is valid during this callback, and the framework copies the blocks it is given.
            unsafe {
                (api.on_description)(source, &said);
                (api.on_counts)(source, &said);
                (api.on_removed)(source, &removed);
            }
        });
        // SAFETY: the default allocator, a valid queue, and a block the framework copies.
        let manager = unsafe { (api.create)(std::ptr::null(), queue, &added) };
        if manager.is_null() {
            // SAFETY: the queue was created above and nothing else uses it.
            unsafe { dispatch_release(queue) };
            return Err(WHAT);
        }
        // SAFETY: `manager` was just created.
        unsafe {
            (api.add_tcp)(manager);
            (api.add_udp)(manager);
        }
        Ok(Self { api, manager, queue, ledger })
    }

    fn ask(&self, question: unsafe extern "C" fn(Manager, &DoneBlock)) -> Result<()> {
        let (tell, told) = mpsc::channel();
        let done = RcBlock::new(move || {
            let _ = tell.send(());
        });
        // SAFETY: the manager lives as long as `self`, and the framework copies the block.
        unsafe { question(self.manager, &done) };
        told.recv_timeout(ANSWER).map_err(|_| SysError::parse("the network counters", "no answer from the system"))
    }

    fn refresh(&self) -> Result<()> {
        // Descriptions first: they say whose each connection is.
        self.ask(self.api.query_descriptions)?;
        self.ask(self.api.query)
    }

    /// What each app moved since this monitor started, and its open connections.
    pub fn apps(&self) -> Result<Vec<AppTraffic>> {
        self.refresh()?;
        Ok(self.ledger.lock().apps())
    }

    /// The connections the app called `name` has open.
    pub fn connections(&self, name: &str) -> Result<Vec<Connection>> {
        self.refresh()?;
        Ok(self.ledger.lock().connections(name))
    }
}

impl Drop for NetMonitor {
    fn drop(&mut self) {
        // SAFETY: both were created by `new` and are released once. Callbacks still queued keep what they use alive.
        unsafe {
            (self.api.destroy)(self.manager);
            dispatch_release(self.queue);
        }
    }
}

/// Turns the monitor's running totals into what moved since the last look.
pub struct TrafficMeter {
    last: Vec<AppTraffic>,
    at: Instant,
}

impl Default for TrafficMeter {
    fn default() -> Self {
        Self { last: Vec::new(), at: Instant::now() }
    }
}

impl TrafficMeter {
    /// What each app moved since the last call, and how long that was.
    pub fn read(&mut self, monitor: &NetMonitor) -> Result<(Vec<AppTraffic>, Duration)> {
        let now = monitor.apps()?;
        let since = moved(&self.last, &now);
        self.last = now;
        let elapsed = self.at.elapsed();
        self.at = Instant::now();
        Ok((since, elapsed))
    }
}

/// What each app moves over `wait`, for a command that reads once; `None` where macOS cannot say.
pub fn sample(wait: Duration) -> Option<Vec<AppSpeed>> {
    let monitor = NetMonitor::new().ok()?;
    let mut meter = TrafficMeter::default();
    // Connections already open say their counts a moment after the watch starts.
    std::thread::sleep(Duration::from_millis(500));
    meter.read(&monitor).ok()?;
    std::thread::sleep(wait);
    let (moved, elapsed) = meter.read(&monitor).ok()?;
    Some(speeds(&moved, u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)))
}

/// Reads what each app moved once a minute, for the history.
pub struct TrafficRecorder {
    monitor: Arc<NetMonitor>,
    meter: TrafficMeter,
}

impl TrafficRecorder {
    /// Starts from what `monitor` has counted so far, so nothing is recorded twice.
    pub fn new(monitor: Arc<NetMonitor>) -> Self {
        let mut meter = TrafficMeter::default();
        if let Err(e) = meter.read(&monitor) {
            tracing::warn!("network per app: {e}");
        }
        Self { monitor, meter }
    }

    /// What moved, when a minute has passed since the last time.
    pub fn due(&mut self) -> Option<Vec<AppTraffic>> {
        if self.meter.at.elapsed() < APPS_EVERY {
            return None;
        }
        match self.meter.read(&self.monitor) {
            Ok((since, _)) => Some(since),
            Err(e) => {
                // Not again before another minute: a system that does not answer must not hold up every reading.
                self.meter.at = Instant::now();
                tracing::warn!("network per app: {e}");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(entries: &[(&str, Value)]) -> Value {
        Value::Dict(entries.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
    }

    fn counts(start: i64, rx: i64, tx: i64) -> Value {
        said(&[
            ("startAbsoluteTime", Value::Int(start)),
            ("rxBytes", Value::Int(rx)),
            ("txBytes", Value::Int(tx)),
            ("processID", Value::Int(7)),
        ])
    }

    fn mail(_: &Value) -> Option<AppKey> {
        Some((true, "Mail".into()))
    }

    fn totals(ledger: &Ledger) -> Vec<(u64, u64)> {
        ledger.apps().iter().map(|a| (a.rx_bytes, a.tx_bytes)).collect()
    }

    #[test]
    fn a_connection_open_before_counts_only_from_now() {
        let mut ledger = Ledger::new(1_000);
        let id = ledger.opened();
        ledger.update(id, &counts(10, 0, 0), mail);
        ledger.update(id, &counts(10, 5_000, 700), mail);
        assert!(totals(&ledger).is_empty());
        ledger.update(id, &counts(10, 5_300, 750), mail);
        assert_eq!(totals(&ledger), [(300, 50)]);
    }

    #[test]
    fn a_connection_that_closed_stays_in_the_total() {
        let mut ledger = Ledger::new(1_000);
        let id = ledger.opened();
        ledger.update(id, &counts(2_000, 400, 40), mail);
        ledger.closed(id);
        assert_eq!(totals(&ledger), [(400, 40)]);
        let again = ledger.opened();
        ledger.update(again, &counts(3_000, 5, 1), mail);
        assert_eq!(totals(&ledger), [(405, 41)], "a new one adds to it and never takes away");
    }

    #[test]
    fn counters_that_go_back_move_nothing() {
        let mut ledger = Ledger::new(0);
        let id = ledger.opened();
        ledger.update(id, &counts(1, 400, 40), mail);
        ledger.update(id, &counts(1, 100, 10), mail);
        ledger.update(id, &counts(1, 410, 40), mail);
        assert_eq!(totals(&ledger), [(410, 40)]);
    }

    #[test]
    fn bytes_wait_until_their_app_is_known() {
        let mut ledger = Ledger::new(0);
        let id = ledger.opened();
        ledger.update(id, &counts(1, 400, 40), |_| None);
        assert!(totals(&ledger).is_empty());
        ledger.update(id, &counts(1, 400, 40), mail);
        assert_eq!(totals(&ledger), [(400, 40)]);
    }

    fn address(ip: [u8; 4], port: u16) -> Value {
        let mut bytes = vec![16, libc::AF_INET as u8];
        bytes.extend(port.to_be_bytes());
        bytes.extend(ip);
        bytes.extend([0; 8]);
        Value::Data(bytes)
    }

    #[test]
    fn loopback_and_listeners_are_not_connections() {
        let mut ledger = Ledger::new(0);
        let mut add = |loopback, state: &str, remote| {
            let id = ledger.opened();
            let mut all = counts(1, 10, 10);
            if let Value::Dict(map) = &mut all {
                if loopback {
                    map.insert("ifLoopback".into(), Value::Bool(true));
                }
                map.insert("TCPState".into(), Value::Str(state.into()));
                map.insert("provider".into(), Value::Str("TCP".into()));
                map.insert("remoteAddress".into(), remote);
            }
            ledger.update(id, &all, mail);
        };
        add(true, "Established", address([192, 168, 0, 2], 80));
        add(false, "Listen", address([0, 0, 0, 0], 0));
        add(false, "Established", address([1, 2, 3, 4], 443));
        assert_eq!(ledger.apps()[0].connections, 1);
        assert_eq!(ledger.apps()[0].rx_bytes, 20, "loopback bytes never left the Mac");
        let expected = Connection { protocol: "TCP".into(), address: "1.2.3.4".into(), port: 443 };
        assert_eq!(ledger.connections("Mail"), [expected]);
        assert!(ledger.connections("Other").is_empty());
    }

    #[test]
    fn a_broken_address_is_none() {
        assert_eq!(socket_address(&[]), None);
        assert_eq!(socket_address(&[16, libc::AF_INET as u8, 1, 187, 1, 2]), None);
        assert_eq!(socket_address(&[28, libc::AF_INET6 as u8, 1, 187, 0, 0]), None);
        assert_eq!(socket_address(&[16, 99, 1, 187, 1, 2, 3, 4]), None);
    }
}
