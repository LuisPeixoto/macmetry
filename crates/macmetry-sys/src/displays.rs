//! The connected displays, as `system_profiler` describes them. Only the name, size, refresh rate and connection are
//! kept: the report also holds serial numbers.

use crate::error::{Result, SysError};
use serde::Serialize;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Display {
    pub name: String,
    /// The pixels of the panel, for example `6400 x 2700`.
    pub pixels: Option<String>,
    pub refresh_hz: Option<f64>,
    pub connection: Option<String>,
    pub main: bool,
}

/// Reads the JSON of `system_profiler -json SPDisplaysDataType`. Pure, so it is tested with a sample.
pub fn displays_from(json: &[u8]) -> Result<Vec<Display>> {
    let report: serde_json::Value =
        serde_json::from_slice(json).map_err(|e| SysError::parse("the display report", e.to_string()))?;
    let cards = report["SPDisplaysDataType"].as_array().map(Vec::as_slice).unwrap_or_default();
    let displays =
        cards.iter().flat_map(|card| card["spdisplays_ndrvs"].as_array().map(Vec::as_slice).unwrap_or_default());
    Ok(displays
        .filter_map(|d| {
            let text = |key: &str| d[key].as_str().map(str::to_string);
            // "3200 x 1350 @ 200.00Hz"
            let refresh_hz = d["_spdisplays_resolution"]
                .as_str()
                .and_then(|r| r.split_once('@'))
                .and_then(|(_, hz)| hz.trim().trim_end_matches("Hz").parse().ok())
                .filter(|hz: &f64| *hz > 0.0);
            let connection = d["spdisplays_connection_type"].as_str().and_then(|c| match c {
                "spdisplays_internal" => Some("internal".to_string()),
                "spdisplays_displayport_dongletype_dp" => Some("DisplayPort".to_string()),
                "spdisplays_displayport_dongletype_hdmi" => Some("HDMI".to_string()),
                _ => None,
            });
            Some(Display {
                name: text("_name")?,
                pixels: text("_spdisplays_pixels"),
                refresh_hz,
                connection,
                main: d["spdisplays_main"] == "spdisplays_yes",
            })
        })
        .collect())
}

pub fn read() -> Result<Vec<Display>> {
    let output = Command::new("/usr/sbin/system_profiler")
        .args(["-json", "-timeout", "10", "SPDisplaysDataType"])
        .output()
        .map_err(|e| SysError::parse("the display report", e.to_string()))?;
    displays_from(&output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_describes_a_display_and_nothing_else() {
        let json = br#"{"SPDisplaysDataType":[{"spdisplays_ndrvs":[
            {"_name":"A","_spdisplays_pixels":"6400 x 2700","_spdisplays_resolution":"3200 x 1350 @ 200.00Hz",
             "spdisplays_connection_type":"spdisplays_displayport_dongletype_dp","spdisplays_main":"spdisplays_yes",
             "_spdisplays_display-serial-number2":"SECRET"},
            {"_name":"B","_spdisplays_resolution":"2560 x 1080"}]},{"_name":"a card with no display"}]}"#;
        let displays = displays_from(json).unwrap();
        assert_eq!(displays.len(), 2);
        assert_eq!(displays[0].refresh_hz, Some(200.0));
        assert_eq!(displays[0].connection.as_deref(), Some("DisplayPort"));
        assert!(displays[0].main);
        assert_eq!((displays[1].refresh_hz, displays[1].connection.clone(), displays[1].main), (None, None, false));
        assert!(!serde_json::to_string(&displays).unwrap().contains("SECRET"));
        assert!(displays_from(b"not json").is_err());
    }
}
