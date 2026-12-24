//! The installed apps and removing one with what it left, only to the Trash and only after the person confirms the
//! list. Everything about an app is read again here: the interface only says which one and which leftovers.

use macmetry_disk::{
    InstalledApp, Keep, Leftover, Mode, Outcome, Plan, Remover, Rules, add_last_used, app_folders, leftovers,
    list_apps, removal, size_of,
};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{State, async_runtime};

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// The pending plan and the bundle it removes.
pub struct AppsState(Arc<Mutex<(Remover, Option<String>)>>);

impl AppsState {
    pub fn new() -> Self {
        let rules = Rules::for_home(&home(), &macmetry_store::data_dir());
        Self(Arc::new(Mutex::new((Remover::new(rules), None))))
    }
}

/// Whether any process runs from inside this bundle: the app or one of its helpers.
fn is_running(bundle: &str) -> bool {
    let inside = format!("{bundle}/");
    macmetry_sys::process::read_all().is_ok_and(|all| {
        all.iter().any(|p| macmetry_sys::process::executable_path(p.pid).is_some_and(|path| path.starts_with(&inside)))
    })
}

/// The app at `path` among the installed ones, so nothing else can be asked about.
fn find(path: &str) -> Result<(InstalledApp, Vec<InstalledApp>), String> {
    let all = list_apps(&app_folders(&home()));
    let app = all.iter().find(|a| a.path == path).cloned().ok_or("That app is not installed any more.")?;
    Ok((app, all))
}

fn left_by(app: &InstalledApp, all: &[InstalledApp]) -> Vec<Leftover> {
    leftovers(app, all, &home(), Path::new("/Library"))
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apps_installed() -> Result<Vec<InstalledApp>, String> {
    blocking(|| {
        let mut apps = list_apps(&app_folders(&home()));
        add_last_used(&mut apps);
        apps
    })
    .await
}

#[tauri::command]
pub async fn apps_size(path: String) -> Result<Option<u64>, String> {
    blocking(move || find(&path).map(|(app, _)| size_of(Path::new(&app.path)))).await?
}

#[tauri::command]
pub async fn apps_leftovers(path: String) -> Result<Vec<Leftover>, String> {
    blocking(move || find(&path).map(|(app, all)| left_by(&app, &all))).await?
}

/// A list to confirm, or why there is none.
#[derive(Debug, Serialize)]
pub struct AppPlan {
    /// The app is open; it has to quit first.
    pub running: bool,
    pub keep: Option<Keep>,
    pub plan: Option<Plan>,
}

#[tauri::command]
pub async fn apps_plan(state: State<'_, AppsState>, path: String, chosen: Vec<String>) -> Result<AppPlan, String> {
    let pending = state.0.clone();
    blocking(move || {
        let (app, all) = find(&path)?;
        let refused = |running, keep| Ok(AppPlan { running, keep, plan: None });
        let (paths, granted) = match removal(&app, &left_by(&app, &all), &chosen) {
            Ok(found) => found,
            Err(keep) => return refused(false, Some(keep)),
        };
        if is_running(&app.path) {
            return refused(true, None);
        }
        let mut pending = pending.lock();
        let plan = pending.0.plan_trash(&paths, granted)?;
        pending.1 = Some(app.path);
        Ok(AppPlan { running: false, keep: None, plan: Some(plan) })
    })
    .await?
}

/// Moves what the confirmed plan lists to the Trash.
#[tauri::command]
pub async fn apps_execute(state: State<'_, AppsState>, token: String) -> Result<Vec<Outcome>, String> {
    let pending = state.0.clone();
    blocking(move || {
        let mut pending = pending.lock();
        // It may have been opened while the question was on screen.
        if pending.1.take().is_none_or(|bundle| is_running(&bundle)) {
            return Err("The app was opened. Quit it and confirm the list again.".to_string());
        }
        pending.0.execute(&token, Mode::Trash)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_is_running_from_inside_a_folder() {
        // This test itself is a program running from inside its folder, whatever else the machine has open.
        let own = std::env::current_exe().unwrap();
        assert!(is_running(own.parent().unwrap().to_str().unwrap()));
        assert!(!is_running("/Applications/No Such App Anywhere.app"));
    }
}
