//! What fills a disk. [`scan`] walks a folder or a volume into a [`Tree`] that the app, the command line and the MCP
//! server read one level at a time.

#![cfg(target_os = "macos")]

mod apps;
mod bulk;
mod category;
mod growth;
mod insights;
mod remove;
mod scan;
mod tree;
mod view;

pub use apps::{
    Arch, InstalledApp, Keep, Leftover, LeftoverKind, OWN_ID, add_last_used, app_folders, arch_of, leftovers,
    list_apps, read_app, removal, size_of,
};
pub use bulk::{Kind, Meta, read_folder};
pub use category::Category;
pub use growth::{GrownFolder, Growth, History};
pub use insights::{
    Copy, DuplicateGroup, FileFilter, FileHit, Found, Rule, Suggestion, check_duplicates, cleanup, duplicates, files,
    same_content,
};
pub use remove::{Mode, Outcome, Plan, PlanItem, Refusal, Remover, Rules};
pub use scan::{Progress, ScanError, ScanOptions, scan};
pub use tree::{Entry, EntryKind, FileEntry, Folder, Tree, VolumeSpace};
pub use view::{Hit, MapNode};
