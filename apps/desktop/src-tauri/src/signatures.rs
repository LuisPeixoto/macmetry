//! Who signed the program behind each process, for the process details.

use macmetry_sys::signature::{Signer, signer_of};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;
use tauri::{State, async_runtime};

/// Programs whose signature is remembered. When full, the cache starts again.
const MAX_CACHED: usize = 500;
/// The most processes one request may ask about. Checking a large program takes a moment.
const MAX_PIDS: usize = 64;

/// A signature by program path and modification time, so an update is checked again.
type Cache = HashMap<(PathBuf, Option<SystemTime>), Option<Signer>>;

#[derive(Clone, Default)]
pub struct SignatureCache(Arc<Mutex<Cache>>);

fn signature(cache: &SignatureCache, pid: i32) -> Option<Signer> {
    let path = PathBuf::from(macmetry_sys::process::executable_path(pid)?);
    let key = (path.clone(), std::fs::metadata(&path).and_then(|m| m.modified()).ok());
    if let Some(known) = cache.0.lock().get(&key) {
        return known.clone();
    }
    // Checked without the lock held, so one large program does not hold up the others.
    let found = signer_of(&path);
    let mut map = cache.0.lock();
    if map.len() >= MAX_CACHED {
        map.clear();
    }
    map.insert(key, found.clone());
    found
}

/// For each process, who signed it, or `null` when that cannot be read (another user's process, or it has exited).
#[tauri::command]
pub async fn process_signatures(
    cache: State<'_, SignatureCache>,
    pids: Vec<i32>,
) -> Result<HashMap<i32, Option<Signer>>, String> {
    let cache = cache.inner().clone();
    async_runtime::spawn_blocking(move || {
        pids.into_iter().take(MAX_PIDS).map(|pid| (pid, signature(&cache, pid))).collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_program_is_checked_once() {
        let cache = SignatureCache::default();
        let me = std::process::id() as i32;
        let first = signature(&cache, me);
        assert!(first.is_some());
        assert_eq!(signature(&cache, me), first);
        assert_eq!(cache.0.lock().len(), 1);
    }

    #[test]
    fn a_process_that_does_not_exist_has_no_signature() {
        assert_eq!(signature(&SignatureCache::default(), i32::MAX), None);
    }
}
