//! What is keeping the Mac or its display from sleeping, from the power assertions that `pmset -g assertions` lists.
//! Reading them needs no privileges and changes nothing.

use crate::cf::{CFTypeRef, Owned};
use crate::error::{Result, SysError};
use crate::process::executable_path;
use crate::value::Value;
use macmetry_core::{AwakeKind, KeepingAwake, app_of};
use std::collections::BTreeMap;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMCopyAssertionsByProcess(by_pid: *mut CFTypeRef) -> i32;
}

/// Which sleep an assertion type holds off. Every other type (user activity, disk idle, external media and the
/// system's own bookkeeping) does not keep the Mac awake by itself.
fn kind_of(assertion_type: &str) -> Option<AwakeKind> {
    match assertion_type {
        "PreventUserIdleSystemSleep" | "PreventSystemSleep" | "NoIdleSleepAssertion" => Some(AwakeKind::System),
        "PreventUserIdleDisplaySleep" | "NoDisplaySleepAssertion" => Some(AwakeKind::Display),
        _ => None,
    }
}

/// Groups assertions by app. `by_pid` is the dictionary macOS returns, keyed by the process that holds each
/// assertion, and `path_of` says where a process runs from. Pure, so it is tested with made-up assertions.
///
/// A service often holds an assertion for an app (the audio server does for whatever is playing), so the process it
/// is held on behalf of is named when there is one.
pub fn keeping_awake_from(by_pid: &[(Value, Value)], path_of: impl Fn(i32) -> Option<String>) -> Vec<KeepingAwake> {
    let pid_of = |v: &Value| v.as_i64().and_then(|p| i32::try_from(p).ok()).filter(|&p| p > 0);
    let mut apps: BTreeMap<(bool, String), KeepingAwake> = BTreeMap::new();
    for (holder, assertions) in by_pid {
        let Some(holder) = pid_of(holder) else { continue };
        for assertion in assertions.as_array().unwrap_or_default() {
            let text = |key: &str| assertion.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
            if assertion.get("AssertLevel").and_then(Value::as_i64) == Some(0) {
                continue;
            }
            let Some(kind) = text("AssertionTrueType").or_else(|| text("AssertType")).and_then(kind_of) else {
                continue;
            };
            let behalf = assertion
                .get("AssertionOnBehalfOfPID")
                .and_then(pid_of)
                .and_then(|pid| path_of(pid).map(|path| (pid, path)));
            let (pid, path) = match behalf {
                Some((pid, path)) => (pid, Some(path)),
                None => (holder, path_of(holder)),
            };
            let (is_app, name) = match path.as_deref() {
                Some(path) => match app_of(path) {
                    Some(app) => (true, app.to_string()),
                    None => (false, path.rsplit('/').next().unwrap_or(path).to_string()),
                },
                None => (false, text("Process Name").map_or_else(|| format!("pid {pid}"), str::to_string)),
            };
            let since_ms = assertion
                .get("AssertStartWhen")
                .and_then(Value::as_f64)
                .filter(|s| *s > 0.0)
                .map(|s| (s * 1000.0) as u64);
            let reason = text("AssertName").map(str::to_string);
            let entry = apps.entry((is_app, name.clone())).or_insert_with(|| KeepingAwake {
                app: name,
                is_app,
                pid,
                kinds: Vec::new(),
                since_ms,
                reason: reason.clone(),
            });
            if !entry.kinds.contains(&kind) {
                entry.kinds.push(kind);
            }
            // The oldest assertion says how long the app has been at it, and why it started.
            if since_ms.is_some_and(|new| entry.since_ms.is_none_or(|old| new < old)) {
                (entry.since_ms, entry.pid, entry.reason) = (since_ms, pid, reason);
            }
        }
    }
    let mut out: Vec<KeepingAwake> = apps.into_values().collect();
    for entry in &mut out {
        entry.kinds.sort();
    }
    out.sort_by(|a, b| {
        a.since_ms.unwrap_or(u64::MAX).cmp(&b.since_ms.unwrap_or(u64::MAX)).then_with(|| a.app.cmp(&b.app))
    });
    out
}

/// What keeps this Mac awake now; empty when nothing does.
pub fn read() -> Result<Vec<KeepingAwake>> {
    let mut found: CFTypeRef = std::ptr::null();
    // SAFETY: `found` is a valid out pointer.
    let rc = unsafe { IOPMCopyAssertionsByProcess(&mut found) };
    if rc != 0 {
        return Err(SysError::Unsupported("The list of power assertions"));
    }
    // SAFETY: a new object the caller owns, or null when nothing holds an assertion.
    let Some(found) = (unsafe { Owned::from_create(found) }) else { return Ok(Vec::new()) };
    Ok(keeping_awake_from(&found.entries(), executable_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assertion(kind: &str, name: &str, since: f64) -> BTreeMap<String, Value> {
        BTreeMap::from([
            ("AssertType".to_string(), Value::Str(kind.into())),
            ("AssertLevel".to_string(), Value::Int(255)),
            ("AssertName".to_string(), Value::Str(name.into())),
            ("AssertStartWhen".to_string(), Value::Float(since)),
            ("Process Name".to_string(), Value::Str("holder".into())),
        ])
    }

    fn held(pid: i64, list: Vec<BTreeMap<String, Value>>) -> (Value, Value) {
        (Value::Int(pid), Value::Array(list.into_iter().map(Value::Dict).collect()))
    }

    fn paths(pid: i32) -> Option<String> {
        match pid {
            10 => Some("/usr/sbin/coreaudiod".into()),
            20 => Some("/Applications/Player.app/Contents/MacOS/Player".into()),
            30 => Some("/usr/bin/caffeinate".into()),
            _ => None,
        }
    }

    #[test]
    fn only_what_holds_off_sleep_is_listed_oldest_first() {
        let all = [
            held(
                30,
                vec![
                    assertion("PreventUserIdleDisplaySleep", "second", 200.0),
                    assertion("PreventSystemSleep", "first", 100.0),
                    assertion("PreventDiskIdle", "disk", 1.0),
                ],
            ),
            held(40, vec![assertion("UserIsActive", "typing", 1.0), assertion("ExternalMedia", "usb", 1.0)]),
            held(50, vec![assertion("NoIdleSleepAssertion", "old name", 50.0)]),
        ];
        let out = keeping_awake_from(&all, paths);
        assert_eq!(out.iter().map(|a| a.app.as_str()).collect::<Vec<_>>(), ["holder", "caffeinate"]);
        assert_eq!(out[1].kinds, [AwakeKind::System, AwakeKind::Display]);
        assert_eq!((out[1].since_ms, out[1].reason.as_deref()), (Some(100_000), Some("first")));
        assert!(!out[1].is_app);
    }

    #[test]
    fn a_service_holding_it_for_an_app_names_the_app() {
        let mut playing = assertion("PreventUserIdleSystemSleep", "audio out", 10.0);
        playing.insert("AssertionOnBehalfOfPID".into(), Value::Int(20));
        let mut gone = assertion("PreventUserIdleSystemSleep", "audio out", 20.0);
        gone.insert("AssertionOnBehalfOfPID".into(), Value::Int(99));
        let out = keeping_awake_from(&[held(10, vec![playing, gone])], paths);
        assert_eq!(
            out.iter().map(|a| (a.app.as_str(), a.pid)).collect::<Vec<_>>(),
            [("Player", 20), ("coreaudiod", 10)]
        );
        assert!(out[0].is_app);
    }

    #[test]
    fn released_assertions_and_nonsense_are_ignored() {
        let mut off = assertion("PreventUserIdleSystemSleep", "released", 1.0);
        off.insert("AssertLevel".into(), Value::Int(0));
        let all = [
            held(30, vec![off]),
            held(-1, vec![assertion("PreventSystemSleep", "x", 1.0)]),
            (Value::Null, Value::Null),
        ];
        assert!(keeping_awake_from(&all, paths).is_empty());
    }

    #[test]
    fn this_mac_answers() {
        for app in read().unwrap() {
            assert!(!app.app.is_empty() && !app.kinds.is_empty());
        }
    }
}
