//! What is being read and written, one operation at a time.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOp {
    Read,
    Write,
}

/// Whether an operation reached the physical disk, or was answered by the file cache in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IoSource {
    Disk,
    Cache,
}

/// One read or write of a file, as the system's trace reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEvent {
    /// Time of day, `HH:MM:SS.microseconds`.
    pub time: String,
    /// The process name. The trace truncates long names.
    pub process: String,
    pub op: FileOp,
    pub source: IoSource,
    pub bytes: u64,
    pub path: String,
}

/// A part of macOS whose process name says little. The interface and the command line each explain it in their words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    Spotlight,
    TimeMachine,
    Photos,
    Icloud,
    Kernel,
    Security,
    FileEvents,
    SoftwareUpdate,
    MediaAnalysis,
}

impl Service {
    /// The service a process belongs to, by its executable name.
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "mds" | "mds_stores" | "mdworker" | "mdworker_shared" | "mdbulkimport" | "corespotlightd" => {
                Self::Spotlight
            }
            "backupd" | "backupd-helper" => Self::TimeMachine,
            "photoanalysisd" | "photolibraryd" => Self::Photos,
            "bird" | "cloudd" | "fileproviderd" => Self::Icloud,
            "kernel_task" => Self::Kernel,
            "XProtectService" | "XprotectService" | "syspolicyd" | "XProtectRemediator" => Self::Security,
            "fseventsd" => Self::FileEvents,
            "softwareupdated" => Self::SoftwareUpdate,
            "mediaanalysisd" => Self::MediaAnalysis,
            _ => return None,
        })
    }

    pub fn english(self) -> &'static str {
        match self {
            Self::Spotlight => "Spotlight, indexing",
            Self::TimeMachine => "Time Machine, backing up",
            Self::Photos => "Photos, analysing the library",
            Self::Icloud => "iCloud, syncing",
            Self::Kernel => "macOS kernel",
            Self::Security => "macOS antivirus",
            Self::FileEvents => "macOS, tracking file changes",
            Self::SoftwareUpdate => "Software Update",
            Self::MediaAnalysis => "macOS, analysing media",
        }
    }
}

/// The processes of one app or project that use the disk, added together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskProcess {
    /// A name a person recognises: the app, the project, or the executable.
    pub title: String,
    /// The executable of the busiest process.
    pub name: String,
    /// The pid of the busiest process.
    pub pid: i32,
    pub processes: u32,
    pub service: Option<Service>,
    pub read_bps: f64,
    pub write_bps: f64,
    /// Files held open, which is not the same as being read at this moment.
    pub files: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_daemons_are_recognised() {
        assert_eq!(Service::of("mds_stores"), Some(Service::Spotlight));
        assert_eq!(Service::of("node"), None);
    }
}
