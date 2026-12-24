//! How this Mac reaches the network: the interface in use, its router and DNS servers, and whether a VPN is up. All
//! of it is what `scutil` shows any program, read from the same dynamic store. Nothing is sent to find it out.

use crate::cf::{CFTypeRef, Owned};
use crate::error::{Result, SysError};
use crate::network::{config_types, interface_name, kind_of, read_raw};
use crate::value::Value;
use macmetry_core::NetworkLink;
use std::ffi::c_void;
use std::net::IpAddr;

#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    fn SCDynamicStoreCreate(
        allocator: CFTypeRef,
        name: CFTypeRef,
        callout: *const c_void,
        context: *const c_void,
    ) -> CFTypeRef;
    fn SCDynamicStoreCopyValue(store: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn SCDynamicStoreCopyKeyList(store: CFTypeRef, pattern: CFTypeRef) -> CFTypeRef;
}

/// Names of the interfaces tunnels use.
const TUNNELS: &[&str] = &["utun", "ppp", "ipsec", "tun", "tap"];

/// What one network service of the dynamic store says.
#[derive(Debug, Clone, Default)]
struct Service {
    ipv4: Option<Value>,
    ipv6: Option<Value>,
    dns: Option<Value>,
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// The tunnel a service is a VPN on, if it is one. macOS keeps several tunnels for itself, and those carry only a
/// link-local address; a VPN's has an address of its own or names DNS servers.
fn vpn_interface(service: &Service) -> Option<String> {
    let name = |v: &Option<Value>| v.as_ref()?.get("InterfaceName")?.as_str().map(str::to_string);
    let interface = name(&service.ipv4).or_else(|| name(&service.ipv6))?;
    if !TUNNELS.iter().any(|t| interface.starts_with(t)) {
        return None;
    }
    let has_ipv4 = service.ipv4.as_ref().is_some_and(|v| !strings(v.get("Addresses")).is_empty());
    let routable = service.ipv6.as_ref().is_some_and(|v| {
        strings(v.get("Addresses")).iter().any(|a| {
            let address = a.split('%').next().unwrap_or(a);
            matches!(address.parse(), Ok(IpAddr::V6(ip)) if ip.segments()[0] & 0xffc0 != 0xfe80)
        })
    });
    let names_dns = service.dns.as_ref().is_some_and(|v| !strings(v.get("ServerAddresses")).is_empty());
    (has_ipv4 || routable || names_dns).then_some(interface)
}

/// The interface in use and its router, from the global state of one address family.
fn primary(global: Option<&Value>) -> (Option<String>, Option<String>) {
    let get = |key| global.and_then(|v| v.get(key)).and_then(Value::as_str).map(str::to_string);
    (get("PrimaryInterface"), get("Router"))
}

/// Puts the pieces together. Pure, so it is tested with made-up state.
fn link_from(ipv4: Option<&Value>, ipv6: Option<&Value>, dns: Option<&Value>, services: &[Service]) -> NetworkLink {
    let (interface4, router4) = primary(ipv4);
    let (interface6, router6) = primary(ipv6);
    let mut vpn: Vec<String> = services.iter().filter_map(vpn_interface).collect();
    vpn.sort();
    vpn.dedup();
    let mut servers = strings(dns.and_then(|v| v.get("ServerAddresses")));
    servers.dedup();
    NetworkLink {
        interface: interface4.or(interface6),
        router: router4.or(router6),
        dns: servers,
        vpn,
        ..Default::default()
    }
}

struct DynamicStore(Owned);

impl DynamicStore {
    fn open() -> Result<Self> {
        let name = Owned::string("macmetry").ok_or_else(|| SysError::parse("the network state", "bad name"))?;
        // SAFETY: the default allocator, a valid name, and no callback.
        let store =
            unsafe { SCDynamicStoreCreate(std::ptr::null(), name.as_ptr(), std::ptr::null(), std::ptr::null()) };
        // SAFETY: a `Create` function: the caller owns the result, or it is null.
        unsafe { Owned::from_create(store) }.map(Self).ok_or_else(|| SysError::os("SCDynamicStoreCreate"))
    }

    fn value(&self, key: &str) -> Option<Value> {
        let key = Owned::string(key)?;
        // SAFETY: both objects are valid; the result is owned by the caller or null.
        let found = unsafe { Owned::from_create(SCDynamicStoreCopyValue(self.0.as_ptr(), key.as_ptr())) };
        found.map(|v| v.to_value())
    }

    /// The keys that match a regular expression.
    fn keys(&self, pattern: &str) -> Vec<String> {
        let Some(pattern) = Owned::string(pattern) else { return Vec::new() };
        // SAFETY: both objects are valid; the result is owned by the caller or null.
        let found = unsafe { Owned::from_create(SCDynamicStoreCopyKeyList(self.0.as_ptr(), pattern.as_ptr())) };
        let keys = found.map(|v| v.to_value()).unwrap_or_default();
        strings(Some(&keys))
    }

    fn services(&self) -> Vec<Service> {
        let mut ids: Vec<String> = self
            .keys("State:/Network/Service/[^/]+/IPv[46]")
            .iter()
            .filter_map(|k| k.rsplit_once('/').map(|(service, _)| service.to_string()))
            .collect();
        ids.sort();
        ids.dedup();
        ids.iter()
            .map(|id| Service {
                ipv4: self.value(&format!("{id}/IPv4")),
                ipv6: self.value(&format!("{id}/IPv6")),
                dns: self.value(&format!("{id}/DNS")),
            })
            .collect()
    }
}

/// How this Mac is connected now.
pub fn read() -> Result<NetworkLink> {
    let store = DynamicStore::open()?;
    let mut link = link_from(
        store.value("State:/Network/Global/IPv4").as_ref(),
        store.value("State:/Network/Global/IPv6").as_ref(),
        store.value("State:/Network/Global/DNS").as_ref(),
        &store.services(),
    );
    if let Some(name) = &link.interface
        && let Some(raw) = read_raw()?.into_iter().find(|i| interface_name(i.index).as_ref() == Some(name))
    {
        link.kind = Some(kind_of(name, raw.flags, config_types().get(name).map(String::as_str)));
        link.link_bps = Some(raw.baudrate).filter(|&b| b > 0);
    }
    link.wifi = crate::wifi::read();
    Ok(link)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(entries: &[(&str, Value)]) -> Value {
        Value::Dict(entries.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
    }

    fn text(s: &str) -> Value {
        Value::Str(s.into())
    }

    fn list(all: &[&str]) -> Value {
        Value::Array(all.iter().map(|s| text(s)).collect())
    }

    fn addressed(interface: &str, addresses: &[&str]) -> Value {
        dict(&[("InterfaceName", text(interface)), ("Addresses", list(addresses))])
    }

    #[test]
    fn the_tunnels_macos_keeps_for_itself_are_no_vpn() {
        let system = Service { ipv6: Some(addressed("utun0", &["fe80::1%utun0"])), ..Default::default() };
        assert_eq!(vpn_interface(&system), None);
        let cable = Service { ipv4: Some(addressed("en0", &["192.168.2.5"])), ..Default::default() };
        assert_eq!(vpn_interface(&cable), None);
        assert_eq!(vpn_interface(&Service::default()), None);
    }

    #[test]
    fn a_tunnel_with_an_address_or_dns_of_its_own_is_a_vpn() {
        let four = Service { ipv4: Some(addressed("utun4", &["10.0.0.2"])), ..Default::default() };
        assert_eq!(vpn_interface(&four), Some("utun4".into()));
        let six = Service { ipv6: Some(addressed("ipsec0", &["fe80::1", "fd00::2"])), ..Default::default() };
        assert_eq!(vpn_interface(&six), Some("ipsec0".into()));
        let resolving = Service {
            ipv6: Some(addressed("utun5", &["fe80::1"])),
            dns: Some(dict(&[("ServerAddresses", list(&["100.100.100.100"]))])),
            ..Default::default()
        };
        assert_eq!(vpn_interface(&resolving), Some("utun5".into()));
    }

    #[test]
    fn prefers_ipv4_and_falls_back_to_ipv6() {
        let global = |i, r| dict(&[("PrimaryInterface", text(i)), ("Router", text(r))]);
        let dns = dict(&[("ServerAddresses", list(&["192.168.2.1"]))]);
        let link = link_from(Some(&global("en0", "192.168.2.1")), Some(&global("en1", "fe80::1")), Some(&dns), &[]);
        assert_eq!((link.interface.as_deref(), link.router.as_deref()), (Some("en0"), Some("192.168.2.1")));
        assert_eq!(link.dns, ["192.168.2.1"]);
        let six = link_from(None, Some(&global("en1", "fe80::1")), None, &[]);
        assert_eq!((six.interface.as_deref(), six.router.as_deref()), (Some("en1"), Some("fe80::1")));
        assert_eq!(link_from(None, None, None, &[]), NetworkLink::default(), "not connected");
    }
}
