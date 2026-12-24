//! A Noise XX channel over any stream. Both sides prove their long-lived key; which keys are welcome is decided by the
//! caller.

use crate::keys::Identity;
use crate::{FleetError, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use snow::{Builder, HandshakeState, TransportState};
use std::io::{Read, Write};

pub(crate) const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
/// The largest message, before encryption. Every message of the protocol is far smaller.
pub const MAX_MESSAGE: usize = 8 * 1024;
const TAG: usize = 16;
const MAX_FRAME: usize = MAX_MESSAGE + TAG;
/// Keeps this protocol's handshake apart from any other use of the same keys.
const PROLOGUE: &[u8] = b"macmetry fleet 1";

pub struct Channel<S> {
    stream: S,
    noise: TransportState,
    remote: [u8; 32],
    hash: [u8; 32],
}

fn write_frame(stream: &mut impl Write, bytes: &[u8]) -> Result<()> {
    let length = u16::try_from(bytes.len()).map_err(|_| FleetError::TooLarge)?;
    stream.write_all(&length.to_be_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()?;
    Ok(())
}

fn read_frame(stream: &mut impl Read) -> Result<Vec<u8>> {
    let mut length = [0u8; 2];
    stream.read_exact(&mut length)?;
    let length = usize::from(u16::from_be_bytes(length));
    // Checked before anything is allocated for it.
    if length > MAX_FRAME {
        return Err(FleetError::TooLarge);
    }
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn say(stream: &mut impl Write, noise: &mut HandshakeState) -> Result<()> {
    let mut out = [0u8; 256];
    let n = noise.write_message(&[], &mut out)?;
    write_frame(stream, &out[..n])
}

fn hear(stream: &mut impl Read, noise: &mut HandshakeState) -> Result<()> {
    let message = read_frame(stream)?;
    let mut out = [0u8; MAX_FRAME];
    noise.read_message(&message, &mut out)?;
    Ok(())
}

impl<S: Read + Write> Channel<S> {
    /// The side that opened the connection.
    pub fn connect(mut stream: S, identity: &Identity) -> Result<Self> {
        let mut noise = builder(identity)?.build_initiator()?;
        say(&mut stream, &mut noise)?;
        hear(&mut stream, &mut noise)?;
        say(&mut stream, &mut noise)?;
        Self::ready(stream, noise)
    }

    /// The side that accepted it.
    pub fn accept(mut stream: S, identity: &Identity) -> Result<Self> {
        let mut noise = builder(identity)?.build_responder()?;
        hear(&mut stream, &mut noise)?;
        say(&mut stream, &mut noise)?;
        hear(&mut stream, &mut noise)?;
        Self::ready(stream, noise)
    }

    fn ready(stream: S, noise: HandshakeState) -> Result<Self> {
        let remote = noise.get_remote_static().and_then(|k| k.try_into().ok()).ok_or(FleetError::Malformed)?;
        let hash = noise.get_handshake_hash().try_into().map_err(|_| FleetError::Malformed)?;
        Ok(Self { stream, noise: noise.into_transport_mode()?, remote, hash })
    }

    pub(crate) fn stream_mut(&mut self) -> &mut S {
        &mut self.stream
    }

    /// The long-lived key the other side proved it holds.
    pub fn remote_key(&self) -> [u8; 32] {
        self.remote
    }

    /// The same on both sides of one channel and different for every other.
    pub(crate) fn hash(&self) -> [u8; 32] {
        self.hash
    }

    pub fn send(&mut self, message: &impl Serialize) -> Result<()> {
        let plain = serde_json::to_vec(message).map_err(|_| FleetError::Malformed)?;
        if plain.len() > MAX_MESSAGE {
            return Err(FleetError::TooLarge);
        }
        let mut sealed = vec![0; plain.len() + TAG];
        let n = self.noise.write_message(&plain, &mut sealed)?;
        write_frame(&mut self.stream, &sealed[..n])
    }

    pub fn receive<T: DeserializeOwned>(&mut self) -> Result<T> {
        let sealed = read_frame(&mut self.stream)?;
        let mut plain = vec![0; sealed.len()];
        let n = self.noise.read_message(&sealed, &mut plain)?;
        serde_json::from_slice(&plain[..n]).map_err(|_| FleetError::Malformed)
    }
}

fn builder(identity: &Identity) -> Result<Builder<'_>> {
    let params = PATTERN.parse().map_err(|_| FleetError::Malformed)?;
    Ok(Builder::new(params).prologue(PROLOGUE)?.local_private_key(identity.private())?)
}
