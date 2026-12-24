//! Collectors for macOS: small FFI wrappers over the kernel, IOKit and the private reporting frameworks, plus pure
//! parsers that are tested with fixtures captured from real Macs.
//!
//! The layers, from the bottom up:
//!
//! - [`value`]: a property-list-shaped tree. Parsers read this, and fixtures are loaded into it.
//! - `sysctl`, `cf` and `iokit` (macOS only): the only places that touch raw system interfaces.
//! - One module per area (added as the collectors land), each with a pure parser and a thin reader.

pub mod error;
pub mod value;

#[cfg(target_os = "macos")]
pub mod accessories;
#[cfg(target_os = "macos")]
pub mod awake;
#[cfg(target_os = "macos")]
pub mod battery;
pub mod bonjour;
#[cfg(target_os = "macos")]
pub mod cf;
#[cfg(target_os = "macos")]
mod com;
#[cfg(target_os = "macos")]
mod command;
#[cfg(target_os = "macos")]
pub mod connection;
#[cfg(target_os = "macos")]
pub mod cpu;
#[cfg(target_os = "macos")]
pub mod disk;
#[cfg(target_os = "macos")]
pub mod disk_activity;
#[cfg(target_os = "macos")]
pub mod display;
#[cfg(target_os = "macos")]
pub mod displays;
#[cfg(target_os = "macos")]
pub mod fs_trace;
#[cfg(target_os = "macos")]
pub mod gpu;
#[cfg(target_os = "macos")]
pub mod hid;
#[cfg(target_os = "macos")]
pub mod iokit;
#[cfg(target_os = "macos")]
pub mod ioreport;
#[cfg(target_os = "macos")]
pub mod mach;
#[cfg(target_os = "macos")]
pub mod memory;
#[cfg(target_os = "macos")]
pub mod net_apps;
#[cfg(target_os = "macos")]
pub mod network;
#[cfg(target_os = "macos")]
pub mod open_files;
#[cfg(target_os = "macos")]
pub mod probe;
#[cfg(target_os = "macos")]
pub mod process;
#[cfg(target_os = "macos")]
pub mod quit;
#[cfg(target_os = "macos")]
pub mod reports;
#[cfg(target_os = "macos")]
pub mod sampler;
#[cfg(target_os = "macos")]
pub mod sensors;
#[cfg(target_os = "macos")]
pub mod signature;
#[cfg(target_os = "macos")]
pub mod smart;
#[cfg(target_os = "macos")]
pub mod smc;
#[cfg(target_os = "macos")]
pub mod space;
pub mod startup;
#[cfg(target_os = "macos")]
pub mod sysctl;
#[cfg(target_os = "macos")]
pub mod system;
#[cfg(target_os = "macos")]
pub mod thermal;
#[cfg(target_os = "macos")]
pub mod usb;
#[cfg(target_os = "macos")]
pub mod wifi;

pub use error::{Result, SysError};
pub use value::Value;
