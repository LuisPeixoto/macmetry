//! Where macmetry keeps its data.

use std::path::PathBuf;

/// The environment variable that moves everything macmetry writes, so tests and demos never touch real data.
pub const HOME_ENV: &str = "MACMETRY_HOME";

/// The folder for macmetry's own files: `$MACMETRY_HOME`, or `~/Library/Application Support/macmetry`.
pub fn data_dir() -> PathBuf {
    if let Some(home) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(home);
    }
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("macmetry")
}

/// The history database.
pub fn history_path() -> PathBuf {
    data_dir().join("history.sqlite")
}

/// The desktop app's settings file.
pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

/// Whether the person let macmetry remember what each app uses. The desktop app's switch is the one place to say no,
/// so the command line honours it too.
pub fn app_recording_allowed() -> bool {
    allows_app_recording(std::fs::read_to_string(settings_path()).ok().as_deref())
}

fn allows_app_recording(settings: Option<&str>) -> bool {
    let value: Option<serde_json::Value> = settings.and_then(|s| serde_json::from_str(s).ok());
    value.and_then(|v| v.get("record_apps").and_then(serde_json::Value::as_bool)).unwrap_or(true)
}

/// The database of what each disk scan found, to say what grew.
pub fn scans_path() -> PathBuf {
    data_dir().join("scans.sqlite")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_recorded_unless_the_setting_says_no() {
        assert!(allows_app_recording(None), "no settings file means the default");
        assert!(allows_app_recording(Some("{}")));
        assert!(allows_app_recording(Some("not json")));
        assert!(!allows_app_recording(Some(r#"{"record_apps": false}"#)));
    }
}
