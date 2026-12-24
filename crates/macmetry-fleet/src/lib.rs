//! The protocol between Macs a person paired: an encrypted channel, a pairing both people confirm, and one request,
//! for a short report of how the other Mac is doing. There is no message that asks a Mac to do anything.

mod channel;
mod keys;
mod otlp;
mod pair;
mod prometheus;
mod report;
mod secrets;
mod service;

pub use channel::{Channel, MAX_MESSAGE};
pub use keys::{Identity, MAX_PEERS, Peer, Registry};
pub use otlp::{otlp_send, otlp_url};
pub use pair::{Hello, Offer, PROTOCOL, answer, offer, verdict};
pub use prometheus::{Listen, MetricsServer, PROMETHEUS_PORT};
pub use report::{DriveState, Report, clean_name, reports_csv};
pub use secrets::{Secrets, parse_header, random_token};
pub use service::{PAIRING, PORT, Pairing, Service};

#[derive(Debug, thiserror::Error)]
pub enum FleetError {
    #[error("The connection failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("The encrypted channel failed.")]
    Noise(#[from] snow::Error),
    #[error("The other Mac sent something that is not understood.")]
    Malformed,
    #[error("The message is larger than allowed.")]
    TooLarge,
    #[error("The other Mac did not keep to the pairing steps.")]
    Cheated,
    #[error("{0}")]
    Keys(String),
}

pub type Result<T> = std::result::Result<T, FleetError>;

/// Lower case hexadecimal.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}
