//! What fills a disk. [`scan`] walks a folder or a volume into a [`Tree`] that the app, the command line and the MCP
//! server read one level at a time.

#![cfg(target_os = "macos")]

mod bulk;
mod category;
mod remove;
mod scan;
mod tree;

pub use bulk::{Kind, Meta, read_folder};
pub use category::Category;
pub use remove::{Mode, Outcome, Plan, PlanItem, Refusal, Remover, Rules};
pub use scan::{Progress, ScanError, ScanOptions, scan};
pub use tree::{Entry, EntryKind, FileEntry, Folder, Tree, VolumeSpace};
