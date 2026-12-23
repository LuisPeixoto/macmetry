//! Who is using the disk, by names a person recognises.

use crate::open_files;
use macmetry_core::{DiskProcess, ProcessSample, Service};
use std::collections::HashMap;

/// The most groups and the most files of each.
const MAX_GROUPS: usize = 40;
const MAX_FILES: usize = 20;
/// The most processes of one group whose open files are read.
const MAX_MEMBERS: usize = 8;

const INTERPRETERS: &[&str] = &["node", "python", "python3", "ruby", "java", "bun", "deno", "php"];
const BUILD_TOOLS: &[&str] = &["cargo", "rustc", "clang", "clang++", "swift", "swiftc", "swift-frontend", "ld", "make"];

/// The name of the outermost app bundle in a path, so helpers inside an app count as the app.
pub fn app_of(path: &str) -> Option<&str> {
    path.split('/').find_map(|part| part.strip_suffix(".app"))
}

/// The script an interpreter runs, by file name only: the other arguments can hold secrets.
pub fn script_of(arguments: &[String]) -> Option<&str> {
    let script = arguments.iter().skip(1).find(|a| !a.starts_with('-'))?;
    script.rsplit('/').next().filter(|n| !n.is_empty() && n.len() <= 60)
}

fn project_of<'a>(folder: &'a str, home: &str) -> Option<&'a str> {
    if folder == "/" || folder == home {
        return None;
    }
    folder.rsplit('/').next().filter(|n| !n.is_empty())
}

/// The name to show for a process.
pub fn title_for(name: &str, path: Option<&str>, arguments: &[String], folder: Option<&str>, home: &str) -> String {
    if let Some(service) = Service::of(name) {
        return service.english().to_string();
    }
    let project = folder.and_then(|f| project_of(f, home));
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    if INTERPRETERS.contains(&base.to_ascii_lowercase().as_str()) {
        let mut title = base.to_string();
        if let Some(first) = title.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        if let Some(project) = project {
            title = format!("{title} · {project}");
        }
        return match script_of(arguments) {
            Some(script) => format!("{title} ({script})"),
            None => title,
        };
    }
    if BUILD_TOOLS.contains(&name) {
        return match project {
            Some(project) => format!("{name} · {project}"),
            None => name.to_string(),
        };
    }
    path.and_then(app_of).unwrap_or(name).to_string()
}

/// Files worth showing: not devices, not the system's own libraries.
fn worth_showing(path: &str) -> bool {
    !["/dev/", "/System/", "/usr/", "/private/var/db/"].iter().any(|p| path.starts_with(p))
        && !path.ends_with(".dylib")
        && path != "/"
}

/// Groups the processes that are reading or writing by their title, busiest first.
pub fn disk_processes(samples: &[ProcessSample]) -> Vec<DiskProcess> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut busy: Vec<&ProcessSample> =
        samples.iter().filter(|p| p.disk_read_bps > 0.0 || p.disk_write_bps > 0.0).collect();
    let total = |p: &ProcessSample| p.disk_read_bps + p.disk_write_bps;
    busy.sort_by(|a, b| total(b).total_cmp(&total(a)).then(a.pid.cmp(&b.pid)));

    let mut groups: Vec<DiskProcess> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for p in busy {
        let path = open_files::executable_path(p.pid);
        let interpreter = INTERPRETERS.contains(&p.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'));
        let arguments = if interpreter { open_files::arguments(p.pid) } else { Vec::new() };
        let folder = if interpreter || BUILD_TOOLS.contains(&p.name.as_str()) {
            open_files::working_folder(p.pid)
        } else {
            None
        };
        let title = title_for(&p.name, path.as_deref(), &arguments, folder.as_deref(), &home);
        let at = *index.entry(title.clone()).or_insert_with(|| {
            groups.push(DiskProcess {
                title,
                name: p.name.clone(),
                pid: p.pid,
                processes: 0,
                service: Service::of(&p.name),
                read_bps: 0.0,
                write_bps: 0.0,
                files: Vec::new(),
            });
            groups.len() - 1
        });
        let group = &mut groups[at];
        group.processes += 1;
        group.read_bps += p.disk_read_bps;
        group.write_bps += p.disk_write_bps;
        if group.processes as usize <= MAX_MEMBERS && group.files.len() < MAX_FILES {
            for file in open_files::open_files(p.pid) {
                if group.files.len() < MAX_FILES && worth_showing(&file) && !group.files.contains(&file) {
                    group.files.push(file);
                }
            }
        }
    }
    groups.sort_by(|a, b| (b.read_bps + b.write_bps).total_cmp(&(a.read_bps + a.write_bps)));
    groups.truncate(MAX_GROUPS);
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn titles_say_what_the_person_recognises() {
        let home = "/Users/x";
        let helper = "/Applications/Cursor.app/Contents/Frameworks/Cursor Helper (Plugin).app/Contents/MacOS/Cursor Helper (Plugin)";
        assert_eq!(title_for("Cursor Helper (Plugin)", Some(helper), &[], None, home), "Cursor");
        let next = args(&["node", "/Users/x/loja/node_modules/.bin/next", "dev", "--token=abc"]);
        assert_eq!(title_for("node", None, &next, Some("/Users/x/loja"), home), "Node · loja (next)");
        assert_eq!(title_for("python3.11", None, &args(&["python3", "-u"]), Some(home), home), "Python");
        assert_eq!(title_for("clang", None, &[], Some("/Users/x/app"), home), "clang · app");
        assert_eq!(title_for("mds_stores", None, &[], None, home), "Spotlight, indexing");
        assert_eq!(title_for("launchd", Some("/sbin/launchd"), &[], None, home), "launchd");
    }

    #[test]
    fn only_idle_processes_give_an_empty_list_and_busy_ones_are_grouped() {
        let sample = |pid, name: &str, read: f64| ProcessSample {
            pid,
            name: name.into(),
            disk_read_bps: read,
            ..Default::default()
        };
        assert!(disk_processes(&[sample(1, "a", 0.0)]).is_empty());
        let groups = disk_processes(&[sample(-1, "x", 5.0), sample(-2, "x", 7.0), sample(-3, "y", 1.0)]);
        assert_eq!(groups.iter().map(|g| (g.title.as_str(), g.processes)).collect::<Vec<_>>(), [("x", 2), ("y", 1)]);
        assert_eq!(groups[0].read_bps, 12.0);
    }

    #[test]
    fn system_files_are_not_listed() {
        assert!(worth_showing("/Users/x/a.txt"));
        assert!(!worth_showing("/usr/lib/dyld") && !worth_showing("/dev/null") && !worth_showing("/a/b.dylib"));
    }
}
