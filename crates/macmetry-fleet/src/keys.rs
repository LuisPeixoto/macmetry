//! This Mac's long-lived key and the Macs it was paired with, in one file only its owner can read.

use crate::channel::PATTERN;
use crate::report::clean_name;
use crate::{FleetError, Result, hex, unhex};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The most Macs that can be paired.
pub const MAX_PEERS: usize = 32;

#[derive(Clone)]
pub struct Identity {
    private: [u8; 32],
    public: [u8; 32],
}

impl Identity {
    pub fn generate() -> Result<Self> {
        let params = PATTERN.parse().map_err(|_| FleetError::Malformed)?;
        let pair = snow::Builder::new(params).generate_keypair()?;
        let take = |k: Vec<u8>| <[u8; 32]>::try_from(k).map_err(|_| FleetError::Malformed);
        Ok(Self { private: take(pair.private)?, public: take(pair.public)? })
    }

    pub fn public(&self) -> [u8; 32] {
        self.public
    }

    pub(crate) fn private(&self) -> &[u8; 32] {
        &self.private
    }
}

/// The key never shows in logs.
impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identity({}…)", &hex(&self.public)[..8])
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    /// Its public key, in hexadecimal.
    pub key: String,
    pub name: String,
    /// Where it was last reached, as `host:port`.
    pub address: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct File {
    private: String,
    public: String,
    #[serde(default)]
    peers: Vec<Peer>,
}

/// The file in memory. Every change is written before it counts.
#[derive(Debug)]
pub struct Registry {
    path: PathBuf,
    pub identity: Identity,
    peers: Vec<Peer>,
}

impl Registry {
    /// Reads the file, or makes a new identity when there is none. A file that cannot be read is an error and is left
    /// alone: replacing it would silently change who this Mac is.
    pub fn open(path: &Path) -> Result<Self> {
        let bad = |why: &str| FleetError::Keys(format!("The file of paired Macs {why}."));
        match std::fs::read(path) {
            Ok(bytes) => {
                let file: File = serde_json::from_slice(&bytes).map_err(|_| bad("is damaged"))?;
                let identity = Identity {
                    private: unhex(&file.private).ok_or_else(|| bad("is damaged"))?,
                    public: unhex(&file.public).ok_or_else(|| bad("is damaged"))?,
                };
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
                let peers = file.peers.into_iter().filter(|p| unhex::<32>(&p.key).is_some()).take(MAX_PEERS).collect();
                Ok(Self { path: path.to_path_buf(), identity, peers })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let registry = Self { path: path.to_path_buf(), identity: Identity::generate()?, peers: Vec::new() };
                registry.save(&registry.peers)?;
                Ok(registry)
            }
            Err(e) => Err(e.into()),
        }
    }

    fn save(&self, peers: &[Peer]) -> Result<()> {
        let file =
            File { private: hex(&self.identity.private), public: hex(&self.identity.public), peers: peers.to_vec() };
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = self.path.with_extension("json.tmp");
        // Readable by its owner from the moment it exists.
        let _ = std::fs::remove_file(&part);
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part)?;
        out.write_all(&serde_json::to_vec_pretty(&file).map_err(|_| FleetError::Malformed)?)?;
        out.sync_all()?;
        std::fs::rename(part, &self.path)?;
        Ok(())
    }

    pub fn peers(&self) -> &[Peer] {
        &self.peers
    }

    /// The paired Mac that holds this key.
    pub fn peer(&self, key: &[u8; 32]) -> Option<&Peer> {
        let key = hex(key);
        self.peers.iter().find(|p| p.key == key)
    }

    /// Remembers a Mac both people confirmed. Pairing again replaces what was kept for that key.
    pub fn pair(&mut self, key: [u8; 32], name: &str, address: Option<String>) -> Result<()> {
        let key = hex(&key);
        let mut peers: Vec<Peer> = self.peers.iter().filter(|p| p.key != key).cloned().collect();
        if peers.len() >= MAX_PEERS {
            return Err(FleetError::Keys(format!("At most {MAX_PEERS} Macs can be paired.")));
        }
        peers.push(Peer { key, name: clean_name(name), address });
        self.save(&peers)?;
        self.peers = peers;
        Ok(())
    }

    pub fn unpair(&mut self, key: &str) -> Result<()> {
        let peers: Vec<Peer> = self.peers.iter().filter(|p| p.key != key).cloned().collect();
        self.save(&peers)?;
        self.peers = peers;
        Ok(())
    }

    /// Notes where a paired Mac was reached.
    pub fn seen_at(&mut self, key: &str, address: &str) -> Result<()> {
        let mut peers = self.peers.clone();
        let Some(peer) = peers.iter_mut().find(|p| p.key == key) else { return Ok(()) };
        if peer.address.as_deref() == Some(address) {
            return Ok(());
        }
        peer.address = Some(address.to_string());
        self.save(&peers)?;
        self.peers = peers;
        Ok(())
    }
}
