//! The quality of the Wi-Fi connection, from CoreWLAN. The network's name is left out: macOS gives it only to a
//! program that may know where the Mac is, and macmetry does not ask for that.

use macmetry_core::Wifi;
use objc2::msg_send;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Bool};

#[link(name = "CoreWLAN", kind = "framework")]
unsafe extern "C" {}

/// The numbers as the framework gives them: 0 where it has nothing to say.
#[derive(Debug, Clone, Copy, Default)]
struct Raw {
    powered: bool,
    rssi: isize,
    noise: isize,
    rate_mbps: f64,
    channel: isize,
    band: isize,
    width: isize,
}

/// `None` unless the radio is on and joined to a network: a signal is never exactly 0 dBm.
fn from_raw(raw: Raw) -> Option<Wifi> {
    if !raw.powered || !(-120..0).contains(&raw.rssi) {
        return None;
    }
    Some(Wifi {
        rssi_dbm: raw.rssi as i32,
        noise_dbm: (-120..0).contains(&raw.noise).then_some(raw.noise as i32),
        channel: u32::try_from(raw.channel).ok().filter(|&c| c > 0),
        // `CWChannelBand` and `CWChannelWidth`.
        band_ghz: match raw.band {
            1 => Some(2.4),
            2 => Some(5.0),
            3 => Some(6.0),
            _ => None,
        },
        width_mhz: match raw.width {
            1 => Some(20),
            2 => Some(40),
            3 => Some(80),
            4 => Some(160),
            _ => None,
        },
        rate_mbps: (raw.rate_mbps.is_finite() && raw.rate_mbps > 0.0).then_some(raw.rate_mbps),
    })
}

fn raw() -> Option<Raw> {
    let class = AnyClass::get(c"CWWiFiClient")?;
    // SAFETY: each message below is sent to an object of the class that declares it in CoreWLAN, with the return type
    // that header gives. `interface` and `wlanChannel` may answer nil, which `Option` takes.
    unsafe {
        let client: Option<Retained<AnyObject>> = msg_send![class, sharedWiFiClient];
        let interface: Option<Retained<AnyObject>> = msg_send![&*client?, interface];
        let interface = interface?;
        let powered: Bool = msg_send![&*interface, powerOn];
        let channel: Option<Retained<AnyObject>> = msg_send![&*interface, wlanChannel];
        let mut out = Raw {
            powered: powered.as_bool(),
            rssi: msg_send![&*interface, rssiValue],
            noise: msg_send![&*interface, noiseMeasurement],
            rate_mbps: msg_send![&*interface, transmitRate],
            ..Default::default()
        };
        if let Some(channel) = channel {
            out.channel = msg_send![&*channel, channelNumber];
            out.band = msg_send![&*channel, channelBand];
            out.width = msg_send![&*channel, channelWidth];
        }
        Some(out)
    }
}

/// The Wi-Fi connection now, or `None` on a Mac without Wi-Fi or one that is not joined to a network.
pub fn read() -> Option<Wifi> {
    autoreleasepool(|_| raw().and_then(from_raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOINED: Raw = Raw { powered: true, rssi: -58, noise: -92, rate_mbps: 866.0, channel: 149, band: 2, width: 3 };

    #[test]
    fn a_joined_radio_says_how_good_it_is() {
        let wifi = from_raw(JOINED).unwrap();
        assert_eq!((wifi.rssi_dbm, wifi.noise_dbm, wifi.channel), (-58, Some(-92), Some(149)));
        assert_eq!((wifi.band_ghz, wifi.width_mhz, wifi.rate_mbps), (Some(5.0), Some(80), Some(866.0)));
    }

    #[test]
    fn nothing_is_made_up_when_there_is_no_network() {
        assert_eq!(from_raw(Raw { rssi: 0, ..JOINED }), None);
        assert_eq!(from_raw(Raw { powered: false, ..JOINED }), None);
        assert_eq!(from_raw(Raw::default()), None);
        let partial = from_raw(Raw { noise: 0, rate_mbps: 0.0, channel: 0, band: 9, width: 0, ..JOINED }).unwrap();
        assert_eq!(partial, Wifi { rssi_dbm: -58, ..Default::default() });
    }
}
