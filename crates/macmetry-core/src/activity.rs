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
