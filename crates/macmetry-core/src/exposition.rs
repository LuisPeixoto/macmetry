//! The readings as monitoring systems take them: the Prometheus text format and OpenTelemetry's OTLP in JSON. Only
//! the numbers of [`Metric`], and a reading the Mac does not have is left out, never sent as zero.

use crate::{Metric, Snapshot, Unit};
use serde_json::{Value, json};
use std::fmt::Write;

/// What identifies the Mac beside its numbers.
#[derive(Debug, Clone, Default)]
pub struct Machine {
    pub name: String,
    pub model: String,
    pub os_version: String,
    pub version: String,
}

fn readings(snapshot: &Snapshot) -> impl Iterator<Item = (Metric, f64)> + '_ {
    Metric::ALL.iter().filter_map(|m| m.value(snapshot).filter(|v| v.is_finite()).map(|v| (*m, v)))
}

/// `cpu.total` in percent is `macmetry_cpu_total_percent`.
fn prometheus_name(metric: Metric) -> String {
    let key = metric.key().replace('.', "_");
    let stem = key.strip_suffix("_pct").or_else(|| key.strip_suffix("_bps")).unwrap_or(&key);
    let unit = match metric.unit() {
        Unit::Percent => "_percent",
        Unit::Bytes => "_bytes",
        Unit::BytesPerSecond => "_bytes_per_second",
        Unit::Celsius => "_celsius",
        Unit::Rpm => "_rpm",
        Unit::Watts => "_watts",
        Unit::Level => "",
        Unit::PerSecond => "_per_second",
    };
    format!("macmetry_{stem}{unit}")
}

fn label(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

/// The body of `/metrics`.
pub fn prometheus(machine: &Machine, snapshot: Option<&Snapshot>) -> String {
    let mut out = String::from("# HELP macmetry_info This Mac.\n# TYPE macmetry_info gauge\n");
    let _ = writeln!(
        out,
        "macmetry_info{{name=\"{}\",model=\"{}\",os=\"{}\",version=\"{}\"}} 1",
        label(&machine.name),
        label(&machine.model),
        label(&machine.os_version),
        label(&machine.version)
    );
    for (metric, value) in snapshot.into_iter().flat_map(readings) {
        let name = prometheus_name(metric);
        let _ = writeln!(out, "# HELP {name} {}.\n# TYPE {name} gauge\n{name} {value}", metric.label());
    }
    out
}

fn ucum(unit: Unit) -> &'static str {
    match unit {
        Unit::Percent => "%",
        Unit::Bytes => "By",
        Unit::BytesPerSecond => "By/s",
        Unit::Celsius => "Cel",
        Unit::Rpm => "{rotation}/min",
        Unit::Watts => "W",
        Unit::Level => "1",
        Unit::PerSecond => "1/s",
    }
}

/// The body of an OTLP/HTTP request for metrics, in its JSON encoding.
pub fn otlp(machine: &Machine, snapshot: &Snapshot) -> Value {
    // 64-bit integers are strings in OTLP's JSON.
    let at = (u128::from(snapshot.timestamp_ms) * 1_000_000).to_string();
    let attribute = |key: &str, value: &str| json!({ "key": key, "value": { "stringValue": value } });
    let metrics: Vec<Value> = readings(snapshot)
        .map(|(metric, value)| {
            json!({
                "name": format!("macmetry.{}", metric.key()),
                "description": metric.label(),
                "unit": ucum(metric.unit()),
                "gauge": { "dataPoints": [{ "timeUnixNano": at, "asDouble": value }] },
            })
        })
        .collect();
    json!({
        "resourceMetrics": [{
            "resource": { "attributes": [
                attribute("service.name", "macmetry"),
                attribute("service.version", &machine.version),
                attribute("host.name", &machine.name),
                attribute("host.model.identifier", &machine.model),
                attribute("os.version", &machine.os_version),
            ] },
            "scopeMetrics": [{ "scope": { "name": "macmetry" }, "metrics": metrics }],
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CpuUsage, Memory};

    fn machine() -> Machine {
        Machine { name: "A \"Mac\"\n".into(), model: "MacPro7,1".into(), os_version: "26".into(), version: "1".into() }
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            timestamp_ms: 1_700_000_000_123,
            cpu: Some(CpuUsage { total_pct: 12.5, ..Default::default() }),
            memory: Some(Memory { total: 100, used: 40, ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn writes_the_prometheus_text_format() {
        let text = prometheus(&machine(), Some(&snapshot()));
        assert!(text.contains("\nmacmetry_cpu_total_percent 12.5\n"), "{text}");
        assert!(text.contains("\nmacmetry_memory_used_percent 40\n"), "the _pct of the key is not said twice: {text}");
        assert!(text.contains("name=\"A \\\"Mac\\\"\\n\""), "a label cannot break out: {text}");
        assert!(!text.contains("battery"), "what the Mac does not have is left out");
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            assert!(line.starts_with("macmetry_") && line.split(' ').next_back().is_some(), "{line}");
        }
        assert!(!prometheus(&machine(), None).contains("cpu"), "before the first reading");
    }

    #[test]
    fn every_metric_has_its_own_name() {
        let mut names: Vec<String> = Metric::ALL.iter().map(|m| prometheus_name(*m)).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn writes_otlp_json() {
        let body = otlp(&machine(), &snapshot());
        let metrics = &body["resourceMetrics"][0]["scopeMetrics"][0]["metrics"];
        let cpu = metrics.as_array().unwrap().iter().find(|m| m["name"] == "macmetry.cpu.total").unwrap();
        assert_eq!((cpu["unit"].as_str(), cpu["gauge"]["dataPoints"][0]["asDouble"].as_f64()), (Some("%"), Some(12.5)));
        assert_eq!(cpu["gauge"]["dataPoints"][0]["timeUnixNano"], "1700000000123000000");
    }
}
