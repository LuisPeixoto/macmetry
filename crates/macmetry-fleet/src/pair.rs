//! Pairing two Macs. Both show the same six digits and both people say yes.
//!
//! The digits come from the channel itself and one random number from each side. The side that opened the channel
//! commits to its number before it sees the other's, so someone in the middle cannot try keys until two channels show
//! the same digits: each attempt is one chance in a million.

use crate::channel::{Channel, PATTERN};
use crate::report::clean_name;
use crate::{FleetError, Result, hex, unhex};
use serde::{Deserialize, Serialize};
use snow::params::HashChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};
use std::io::{Read, Write};

pub const PROTOCOL: u8 = 1;

/// The first message on a channel: what it was opened for.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "want")]
pub enum Hello {
    Report { protocol: u8 },
    Pair { protocol: u8, commit: String, name: String },
}

#[derive(Serialize, Deserialize)]
struct Nonce {
    nonce: String,
    name: String,
}

#[derive(Serialize, Deserialize)]
struct Reveal {
    nonce: String,
}

#[derive(Serialize, Deserialize)]
struct Verdict {
    accept: bool,
}

/// What to show the person before they say yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub code: String,
    pub peer_name: String,
    pub peer_key: [u8; 32],
}

fn digest(parts: &[&[u8]]) -> Result<[u8; 32]> {
    let resolver = DefaultResolver;
    let mut hash = resolver.resolve_hash(&HashChoice::Blake2s).ok_or(FleetError::Malformed)?;
    hash.reset();
    for part in parts {
        hash.input(part);
    }
    let mut out = [0u8; 64];
    hash.result(&mut out);
    out[..32].try_into().map_err(|_| FleetError::Malformed)
}

fn random() -> Result<[u8; 32]> {
    let mut rng = DefaultResolver.resolve_rng().ok_or(FleetError::Malformed)?;
    let mut bytes = [0u8; 32];
    rng.try_fill_bytes(&mut bytes)?;
    Ok(bytes)
}

fn code(channel_hash: [u8; 32], opened: &[u8; 32], accepted: &[u8; 32]) -> Result<String> {
    let mixed = digest(&[PATTERN.as_bytes(), b"pair", &channel_hash, opened, accepted])?;
    let number = u64::from_be_bytes(mixed[..8].try_into().map_err(|_| FleetError::Malformed)?);
    Ok(format!("{:06}", number % 1_000_000))
}

/// Pairs from the side that opened the channel.
pub fn offer<S: Read + Write>(channel: &mut Channel<S>, name: &str) -> Result<Offer> {
    let mine = random()?;
    let commit = hex(&digest(&[b"commit", &mine])?);
    channel.send(&Hello::Pair { protocol: PROTOCOL, commit, name: clean_name(name) })?;
    let theirs: Nonce = channel.receive()?;
    let their_number = unhex::<32>(&theirs.nonce).ok_or(FleetError::Malformed)?;
    channel.send(&Reveal { nonce: hex(&mine) })?;
    Ok(Offer {
        code: code(channel.hash(), &mine, &their_number)?,
        peer_name: clean_name(&theirs.name),
        peer_key: channel.remote_key(),
    })
}

/// Pairs from the side that accepted it, after it read a [`Hello::Pair`] with this commitment and name.
pub fn answer<S: Read + Write>(channel: &mut Channel<S>, name: &str, commit: &str, peer_name: &str) -> Result<Offer> {
    let commit = unhex::<32>(commit).ok_or(FleetError::Malformed)?;
    let mine = random()?;
    channel.send(&Nonce { nonce: hex(&mine), name: clean_name(name) })?;
    let reveal: Reveal = channel.receive()?;
    let theirs = unhex::<32>(&reveal.nonce).ok_or(FleetError::Malformed)?;
    if digest(&[b"commit", &theirs])? != commit {
        return Err(FleetError::Cheated);
    }
    Ok(Offer {
        code: code(channel.hash(), &theirs, &mine)?,
        peer_name: clean_name(peer_name),
        peer_key: channel.remote_key(),
    })
}

/// Tells the other side what the person said and hears what theirs said. `true` only when both said yes.
pub fn verdict<S: Read + Write>(channel: &mut Channel<S>, accept: bool) -> Result<bool> {
    channel.send(&Verdict { accept })?;
    let theirs: Verdict = channel.receive()?;
    Ok(accept && theirs.accept)
}
