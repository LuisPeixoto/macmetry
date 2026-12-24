//! Announcing and finding macmetry on the local network with Bonjour, through `dns_sd`, which is part of the system.

use std::ffi::{CStr, CString, c_char, c_void};
use std::time::{Duration, Instant};

const SERVICE_TYPE: &CStr = c"_macmetry._tcp";
/// `kDNSServiceFlagsAdd`: a browse result that appeared, not one that left.
const ADDED: u32 = 0x2;
/// The most services looked at in one search.
const MAX_FOUND: usize = 64;

type Ref = *mut c_void;

type BrowseReply = unsafe extern "C" fn(Ref, u32, u32, i32, *const c_char, *const c_char, *const c_char, *mut c_void);
type ResolveReply =
    unsafe extern "C" fn(Ref, u32, u32, i32, *const c_char, *const c_char, u16, u16, *const u8, *mut c_void);

#[link(name = "System", kind = "dylib")]
unsafe extern "C" {
    fn DNSServiceRegister(
        service: *mut Ref,
        flags: u32,
        interface: u32,
        name: *const c_char,
        kind: *const c_char,
        domain: *const c_char,
        host: *const c_char,
        port: u16,
        txt_length: u16,
        txt: *const u8,
        callback: *const c_void,
        context: *mut c_void,
    ) -> i32;
    fn DNSServiceBrowse(
        service: *mut Ref,
        flags: u32,
        interface: u32,
        kind: *const c_char,
        domain: *const c_char,
        callback: BrowseReply,
        context: *mut c_void,
    ) -> i32;
    fn DNSServiceResolve(
        service: *mut Ref,
        flags: u32,
        interface: u32,
        name: *const c_char,
        kind: *const c_char,
        domain: *const c_char,
        callback: ResolveReply,
        context: *mut c_void,
    ) -> i32;
    fn DNSServiceRefSockFD(service: Ref) -> i32;
    fn DNSServiceProcessResult(service: Ref) -> i32;
    fn DNSServiceRefDeallocate(service: Ref);
}

/// A live request to the system's responder, ended when dropped.
struct Request(Ref);

// SAFETY: the reference is used by one thread at a time, which `&mut` and ownership see to.
unsafe impl Send for Request {}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: the reference came from a successful call and is released once.
        unsafe { DNSServiceRefDeallocate(self.0) }
    }
}

impl Request {
    /// Handles replies until `deadline` or until nothing more comes for `quiet`.
    fn pump(&self, deadline: Instant, quiet: Duration) {
        // SAFETY: the reference is live.
        let fd = unsafe { DNSServiceRefSockFD(self.0) };
        if fd < 0 {
            return;
        }
        loop {
            let left = deadline.saturating_duration_since(Instant::now()).min(quiet);
            let mut wait = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            // SAFETY: one valid pollfd and a count of one.
            let ready = unsafe { libc::poll(&mut wait, 1, i32::try_from(left.as_millis()).unwrap_or(0)) };
            // SAFETY: the reference is live, and there is something to read.
            if ready <= 0 || unsafe { DNSServiceProcessResult(self.0) } != 0 {
                return;
            }
        }
    }
}

/// This Mac's `.local` name, to be typed on another when Bonjour does not reach it.
pub fn host_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is as long as the length given.
    let rc = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    let name = CStr::from_bytes_until_nul(&buffer).ok()?.to_str().ok()?;
    (rc == 0 && !name.is_empty()).then(|| name.trim_end_matches('.').to_string())
}

/// This service announced on the network until it is dropped.
pub struct Announcement(#[expect(dead_code, reason = "held so the announcement lasts")] Request);

/// Announces macmetry as `name` on `port`, with the start of this Mac's public key.
pub fn announce(name: &str, port: u16, id: &str) -> Option<Announcement> {
    let name = CString::new(name.chars().take(60).collect::<String>()).ok()?;
    let entry = format!("id={}", id.chars().take(32).collect::<String>());
    let mut txt = vec![u8::try_from(entry.len()).ok()?];
    txt.extend(entry.as_bytes());
    let mut service: Ref = std::ptr::null_mut();
    // SAFETY: the strings and the record live through the call, which copies them; no callback is asked for.
    let error = unsafe {
        DNSServiceRegister(
            &mut service,
            0,
            0,
            name.as_ptr(),
            SERVICE_TYPE.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            port.to_be(),
            u16::try_from(txt.len()).ok()?,
            txt.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    (error == 0).then(|| Announcement(Request(service)))
}

/// A macmetry found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub id: String,
    /// Its `.local` host name.
    pub host: String,
    pub port: u16,
}

#[derive(Clone)]
struct Instance {
    name: CString,
    kind: CString,
    domain: CString,
    interface: u32,
}

/// # Safety
/// `text` must be null or a C string that lives through the call.
unsafe fn owned(text: *const c_char) -> Option<CString> {
    // SAFETY: not null, and a C string by the caller's promise.
    (!text.is_null()).then(|| unsafe { CStr::from_ptr(text) }.to_owned())
}

unsafe extern "C" fn browsed(
    _: Ref,
    flags: u32,
    interface: u32,
    error: i32,
    name: *const c_char,
    kind: *const c_char,
    domain: *const c_char,
    context: *mut c_void,
) {
    if error != 0 || flags & ADDED == 0 {
        return;
    }
    // SAFETY: `context` is the list `find` passed, alive while it pumps.
    let Some(list) = (unsafe { context.cast::<Vec<Instance>>().as_mut() }) else { return };
    // SAFETY: the responder passes C strings that live through the callback.
    let (Some(name), Some(kind), Some(domain)) =
        (unsafe { owned(name) }, unsafe { owned(kind) }, unsafe { owned(domain) })
    else {
        return;
    };
    // The same service is told once for each network interface.
    if list.len() < MAX_FOUND && !list.iter().any(|i| i.name == name) {
        list.push(Instance { name, kind, domain, interface });
    }
}

/// The `id` of a TXT record: length-prefixed `key=value` entries.
fn txt_id(record: &[u8]) -> Option<String> {
    let mut rest = record;
    while let Some((&length, after)) = rest.split_first() {
        let entry = after.get(..usize::from(length))?;
        if let Some(value) = entry.strip_prefix(b"id=") {
            let id = String::from_utf8(value.to_vec()).ok()?;
            return (!id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id);
        }
        rest = &after[usize::from(length)..];
    }
    None
}

#[derive(Default)]
struct Resolved {
    found: Option<(String, u16, String)>,
}

unsafe extern "C" fn resolved(
    _: Ref,
    _: u32,
    _: u32,
    error: i32,
    _: *const c_char,
    host: *const c_char,
    port: u16,
    txt_length: u16,
    txt: *const u8,
    context: *mut c_void,
) {
    if error != 0 || txt.is_null() {
        return;
    }
    // SAFETY: `context` is the slot `find` passed, alive while it pumps.
    let Some(slot) = (unsafe { context.cast::<Resolved>().as_mut() }) else { return };
    // SAFETY: the responder passes a C string and a record of the length it says.
    let (Some(host), record) =
        (unsafe { owned(host) }, unsafe { std::slice::from_raw_parts(txt, usize::from(txt_length)) })
    else {
        return;
    };
    let Some(id) = txt_id(record) else { return };
    let host = host.to_string_lossy().trim_end_matches('.').to_string();
    slot.found = Some((host, u16::from_be(port), id));
}

/// Looks for macmetry on the local network for up to `wait`.
pub fn find(wait: Duration) -> Vec<Found> {
    let mut instances: Vec<Instance> = Vec::new();
    let mut service: Ref = std::ptr::null_mut();
    // SAFETY: the context outlives the request, which is dropped at the end of this block.
    let error = unsafe {
        DNSServiceBrowse(
            &mut service,
            0,
            0,
            SERVICE_TYPE.as_ptr(),
            std::ptr::null(),
            browsed,
            (&raw mut instances).cast(),
        )
    };
    if error != 0 {
        return Vec::new();
    }
    Request(service).pump(Instant::now() + wait, wait);
    let mut found = Vec::new();
    for instance in instances {
        let mut slot = Resolved::default();
        let mut service: Ref = std::ptr::null_mut();
        // SAFETY: as above, and the strings live through the request.
        let error = unsafe {
            DNSServiceResolve(
                &mut service,
                0,
                instance.interface,
                instance.name.as_ptr(),
                instance.kind.as_ptr(),
                instance.domain.as_ptr(),
                resolved,
                (&raw mut slot).cast(),
            )
        };
        if error != 0 {
            continue;
        }
        let request = Request(service);
        let deadline = Instant::now() + Duration::from_secs(1);
        while slot.found.is_none() && Instant::now() < deadline {
            request.pump(deadline, Duration::from_millis(100));
        }
        drop(request);
        if let Some((host, port, id)) = slot.found.take() {
            found.push(Found { name: instance.name.to_string_lossy().into_owned(), id, host, port });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_identifier_of_a_record() {
        assert_eq!(txt_id(b"\x05a=b=c\x07id=0a1f").as_deref(), Some("0a1f"));
        assert_eq!(txt_id(b"\x08id=zz-00"), None, "not hexadecimal");
        assert_eq!(txt_id(b"\x20id=0a"), None, "shorter than it says");
        assert_eq!(txt_id(b""), None);
    }

    /// Announces and finds itself on the real network; run by hand.
    #[test]
    #[ignore]
    fn live_announce_and_find() {
        let announcement = announce("macmetry live test", 50000, "00ff00ff").expect("announced");
        let found = find(Duration::from_secs(2));
        assert!(found.iter().any(|f| f.id == "00ff00ff" && f.port == 50000), "{found:?}");
        drop(announcement);
    }
}
