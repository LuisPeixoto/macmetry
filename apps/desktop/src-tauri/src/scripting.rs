//! AppleScript: the readings by name, a sentence about how the Mac is doing, and a question, never an order, to quit
//! an app. The words are declared in `macmetry.sdef`; a script needs the person's permission to send them.

use crate::state::AppState;
use macmetry_core::apps::group_by_app;
use macmetry_core::diagnosis::{Diagnosis, Finding, FindingCode};
use macmetry_core::{Metric, Snapshot};
use macmetry_store::diagnose_now;
use macmetry_sys::system::utc_offset_ms;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{ClassType, define_class};
use objc2_foundation::{NSAppleEventDescriptor, NSNumber, NSScriptCommand, NSString};
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

static APP: OnceLock<AppHandle> = OnceLock::new();

/// AppleScript's own code for `missing value`.
const MISSING: u32 = u32::from_be_bytes(*b"msng");

const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

/// What a command answers with.
#[derive(Debug, PartialEq)]
enum Answer {
    Number(Option<f64>),
    Text(String),
    Flag(bool),
}

/// The reading a command names. `None` for a word that is not a reading.
fn reading(event: u32, snapshot: Option<&Snapshot>) -> Option<Option<f64>> {
    let of = |metric: Metric| snapshot.and_then(|s| metric.value(s));
    let value = match &event.to_be_bytes() {
        b"cpuu" => of(Metric::CpuTotal),
        b"memu" => of(Metric::MemoryUsedPct),
        b"temp" => of(Metric::TempCpu).or_else(|| of(Metric::TempMax)),
        b"powr" => of(Metric::PowerCpu),
        b"batt" => of(Metric::BatteryPercent),
        b"disk" => snapshot.and_then(startup_free).map(|bytes| bytes as f64),
        _ => return None,
    };
    Some(value.filter(|v| v.is_finite()))
}

fn startup_free(snapshot: &Snapshot) -> Option<u64> {
    let volumes = &snapshot.disks.as_ref()?.volumes;
    volumes.iter().find(|v| v.mount_point == "/").or_else(|| volumes.first()).map(|v| v.free)
}

fn finding_words(finding: &Finding, portuguese: bool) -> String {
    let (en, pt) = match finding.code {
        FindingCode::MemoryPressure => ("memory is short", "falta memória"),
        FindingCode::Swapping => ("memory is moving to the disk and back", "a memória está indo e voltando do disco"),
        FindingCode::CpuBusy => ("the processor is busy", "o processador está ocupado"),
        FindingCode::Throttling => ("it is slowing itself down to cool off", "ele está se segurando para esfriar"),
        FindingCode::DiskAlmostFull => ("the startup disk is almost full", "o disco de partida está quase cheio"),
        FindingCode::HeavyWrites => ("a lot is being written to the disk", "muito está sendo gravado no disco"),
        FindingCode::AppMemoryUnusual => {
            ("an app holds far more memory than usual", "um app ocupa bem mais memória que o normal")
        }
        FindingCode::AppCpuUnusual => {
            ("an app uses far more of the processor than usual", "um app usa bem mais processador que o normal")
        }
        FindingCode::DriveFailing => ("a drive is predicted to fail", "há previsão de falha em um disco"),
    };
    let words = if portuguese { pt } else { en };
    match &finding.app {
        Some(app) => format!("{words} ({app})"),
        None => words.to_string(),
    }
}

/// How the Mac is doing, from what it reports. App names are the only names in it: no paths, addresses or serial
/// numbers.
fn status(snapshot: Option<&Snapshot>, diagnosis: &Diagnosis, portuguese: bool) -> String {
    let Some(snapshot) = snapshot else {
        return if portuguese { "Ainda sem leituras." } else { "No readings yet." }.to_string();
    };
    let mut parts = Vec::new();
    if let Some(v) = Metric::CpuTotal.value(snapshot) {
        parts.push(format!("CPU {v:.0}%"));
    }
    if let Some(v) = Metric::MemoryUsedPct.value(snapshot) {
        parts.push(format!("{} {v:.0}%", if portuguese { "memória" } else { "memory" }));
    }
    if let Some(v) = Metric::TempCpu.value(snapshot).or_else(|| Metric::TempMax.value(snapshot)) {
        parts.push(format!("{} {v:.0} °C", if portuguese { "temperatura" } else { "temperature" }));
    }
    if let Some(free) = startup_free(snapshot) {
        let gb = free as f64 / 1e9;
        parts.push(if portuguese { format!("{gb:.0} GB livres") } else { format!("{gb:.0} GB free") });
    }
    let slowing = if diagnosis.findings.is_empty() {
        if portuguese { "Nada parece estar deixando o Mac lento." } else { "Nothing seems to be slowing this Mac." }
            .to_string()
    } else {
        let found: Vec<String> = diagnosis.findings.iter().map(|f| finding_words(f, portuguese)).collect();
        format!("{}: {}.", if portuguese { "Atenção" } else { "Watch out" }, found.join("; "))
    };
    format!("{}. {slowing}", parts.join(", "))
}

fn speaks_portuguese(language: &str) -> bool {
    match language {
        "pt-BR" => true,
        "en" => false,
        _ => std::env::var("LANG").is_ok_and(|l| l.starts_with("pt")),
    }
}

fn answer(app: &AppHandle, event: u32) -> Option<Answer> {
    let shared = app.state::<AppState>().shared.clone();
    let snapshot = shared.latest.read().clone();
    if event == code(b"quit") {
        return Some(Answer::Flag(crate::quit::request(app, None)));
    }
    if event == code(b"stat") {
        let diagnosis = snapshot.clone().map_or_else(Diagnosis::default, |now| {
            let apps = group_by_app(&shared.processes.lock());
            let guard = shared.store.lock();
            diagnose_now(guard.as_ref(), now, &apps, utc_offset_ms()).unwrap_or_default()
        });
        let portuguese = speaks_portuguese(&shared.settings.read().language);
        return Some(Answer::Text(status(snapshot.as_ref(), &diagnosis, portuguese)));
    }
    reading(event, snapshot.as_ref()).map(Answer::Number)
}

/// Numbers are declared `any` in the dictionary, to allow `missing value`, and there only a descriptor gets through.
fn object(answer: Answer) -> Retained<AnyObject> {
    match answer {
        Answer::Number(Some(value)) => NSAppleEventDescriptor::descriptorWithDouble(value).into_super().into(),
        Answer::Number(None) => NSAppleEventDescriptor::descriptorWithTypeCode(MISSING).into_super().into(),
        Answer::Text(text) => NSString::from_str(&text).into_super().into(),
        Answer::Flag(flag) => NSNumber::numberWithBool(flag).into_super().into_super().into(),
    }
}

define_class!(
    // SAFETY: NSScriptCommand may be subclassed to override `performDefaultImplementation`, and this class adds no
    // state and no `Drop`.
    #[unsafe(super(NSScriptCommand))]
    #[name = "MacmetryCommand"]
    struct MacmetryCommand;

    impl MacmetryCommand {
        #[unsafe(method_id(performDefaultImplementation))]
        fn perform(&self) -> Option<Retained<AnyObject>> {
            let event = self.commandDescription().appleEventCode();
            APP.get().and_then(|app| answer(app, event)).map(object)
        }
    }
);

/// Makes the commands known before the first script can arrive.
pub fn setup(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = MacmetryCommand::class();
}

#[cfg(test)]
mod tests {
    use super::*;
    use macmetry_core::{CpuUsage, Memory};

    fn snapshot() -> Snapshot {
        Snapshot {
            cpu: Some(CpuUsage { total_pct: 12.0, ..Default::default() }),
            memory: Some(Memory { total: 100, used: 54, ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn a_reading_the_mac_lacks_is_missing_not_zero() {
        assert_eq!(reading(code(b"cpuu"), Some(&snapshot())), Some(Some(12.0)));
        for name in [b"temp", b"powr", b"batt", b"disk"] {
            assert_eq!(reading(code(name), Some(&snapshot())), Some(None), "{name:?}");
        }
        assert_eq!(reading(code(b"cpuu"), None), Some(None), "before the first reading");
        assert_eq!(reading(code(b"nope"), Some(&snapshot())), None);
    }

    #[test]
    fn the_status_says_only_what_is_known() {
        let quiet = status(Some(&snapshot()), &Diagnosis::default(), false);
        assert_eq!(quiet, "CPU 12%, memory 54%. Nothing seems to be slowing this Mac.");
        assert_eq!(status(None, &Diagnosis::default(), true), "Ainda sem leituras.");
    }

    #[test]
    fn the_status_names_the_app_behind_a_finding() {
        let finding = Finding {
            code: FindingCode::MemoryPressure,
            severity: macmetry_core::diagnosis::Severity::Warning,
            app: Some("Docker".into()),
            value: 1.0,
            normal: None,
        };
        let found = Diagnosis { findings: vec![finding], ..Default::default() };
        let text = status(Some(&snapshot()), &found, true);
        assert!(text.ends_with("Atenção: falta memória (Docker)."), "{text}");
    }
}
