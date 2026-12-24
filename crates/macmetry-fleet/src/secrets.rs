//! The two secrets of the exporters, in one file only its owner can read: the token Prometheus must show and the
//! header the OpenTelemetry collector asks for.

use crate::{FleetError, Result, hex};
use serde::{Deserialize, Serialize};
use snow::resolvers::{CryptoResolver, DefaultResolver};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    token: Option<String>,
    /// `Name: value`.
    header: Option<String>,
}

pub struct Secrets {
    path: PathBuf,
    file: File,
}

/// 32 random bytes in hexadecimal.
pub fn random_token() -> Result<String> {
    let mut rng = DefaultResolver.resolve_rng().ok_or(FleetError::Malformed)?;
    let mut bytes = [0u8; 32];
    rng.try_fill_bytes(&mut bytes)?;
    Ok(hex(&bytes))
}

/// `Name: value` with a name of HTTP and a value on one line.
pub fn parse_header(text: &str) -> Option<(&str, &str)> {
    let (name, value) = text.split_once(':')?;
    let value = value.trim();
    let name_ok = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let value_ok = !value.is_empty() && value.len() <= 4096 && value.bytes().all(|b| (0x20..0x7f).contains(&b));
    (name_ok && value_ok).then_some((name, value))
}

impl Secrets {
    /// Reads the file; a missing or unreadable one holds nothing.
    pub fn open(path: &Path) -> Self {
        let file = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if path.exists() {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Self { path: path.to_path_buf(), file }
    }

    fn save(&self) -> Result<()> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let part = self.path.with_extension("json.tmp");
        let _ = std::fs::remove_file(&part);
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part)?;
        out.write_all(&serde_json::to_vec(&self.file).map_err(|_| FleetError::Malformed)?)?;
        out.sync_all()?;
        std::fs::rename(part, &self.path)?;
        Ok(())
    }

    /// The token, made the first time it is asked for.
    pub fn token(&mut self) -> Result<String> {
        if let Some(token) = &self.file.token {
            return Ok(token.clone());
        }
        let token = random_token()?;
        self.file.token = Some(token.clone());
        self.save()?;
        Ok(token)
    }

    pub fn header(&self) -> Option<&str> {
        self.file.header.as_deref()
    }

    /// Keeps or forgets the header of the collector.
    pub fn set_header(&mut self, header: Option<&str>) -> Result<()> {
        let header = header.map(str::trim).filter(|h| !h.is_empty());
        if header.is_some_and(|h| parse_header(h).is_none()) {
            return Err(FleetError::Keys("Write the header as `Name: value`, on one line.".into()));
        }
        self.file.header = header.map(str::to_string);
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_private_file_and_the_same_token() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("exporters.json");
        let mut secrets = Secrets::open(&path);
        assert_eq!(secrets.header(), None);
        let token = secrets.token().unwrap();
        assert_eq!(token.len(), 64);
        secrets.set_header(Some("Authorization: Bearer abc")).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let mut again = Secrets::open(&path);
        assert_eq!((again.token().unwrap(), again.header()), (token, Some("Authorization: Bearer abc")));
        again.set_header(Some("  ")).unwrap();
        assert_eq!(Secrets::open(&path).header(), None);
    }

    #[test]
    fn a_header_cannot_carry_another() {
        for bad in ["x", "A B: c", "A: c\r\nHost: evil", ": c", "A:"] {
            assert_eq!(parse_header(bad), None, "{bad:?}");
        }
    }
}
