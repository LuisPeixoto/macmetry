//! The questions asked of a scan, on a pretend home folder.
#![cfg(target_os = "macos")]

use macmetry_disk::{
    FileFilter, Progress, Rule, ScanOptions, Tree, check_duplicates, cleanup, duplicates, files, scan,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64};

const NOW: i64 = 4_000_000_000;
const MB: usize = 1_000_000;

fn write(path: &Path, bytes: usize, seed: u8) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, (0..bytes).map(|i| (i % 251) as u8 ^ seed).collect::<Vec<_>>()).unwrap();
}

fn home() -> (tempfile::TempDir, PathBuf, Tree) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    write(&home.join("rs/Cargo.toml"), 10, 0);
    write(&home.join("rs/target/debug/app"), 12 * MB, 1);
    write(&home.join("web/package.json"), 10, 0);
    write(&home.join("web/node_modules/a/index.js"), 11 * MB, 2);
    write(&home.join("web/node_modules/a/node_modules/b.js"), MB, 3);
    write(&home.join("photos/target/holiday.jpg"), 13 * MB, 4);
    write(&home.join("Downloads/tool.dmg"), 14 * MB, 5);
    write(&home.join("Library/Caches/app/blob"), 15 * MB, 6);
    write(&home.join("Movies/a.mov"), 2 * MB, 7);
    write(&home.join("Desktop/a copy.mov"), 2 * MB, 7);
    write(&home.join("Movies/b.mov"), 2 * MB, 8);
    let tree = scan(&home, ScanOptions::default(), &Progress::default(), &AtomicBool::new(false)).unwrap();
    (dir, home, tree)
}

#[test]
fn lists_the_largest_files_and_filters_them() {
    let (_dir, _home, tree) = home();
    let all = files(&tree, FileFilter::default(), NOW, 3);
    assert_eq!(all.len(), 3);
    assert!(all[0].path.ends_with("Caches/app/blob") && all[0].size >= all[1].size);
    let video = FileFilter { category: Some(macmetry_disk::Category::Video), ..Default::default() };
    assert_eq!(files(&tree, video, NOW, 10).len(), 3);
    let old = FileFilter { older_than_days: Some(30), ..Default::default() };
    assert!(files(&tree, old, 0, 10).is_empty(), "nothing is older than the year 1969");
}

#[test]
fn suggests_only_what_its_context_confirms() {
    let (_dir, home, tree) = home();
    let found = cleanup(&tree, &home, NOW);
    let of = |rule| found.iter().find(|s| s.rule == rule).map(|s| s.items.len()).unwrap_or(0);
    assert_eq!(of(Rule::RustTarget), 1, "the folder of photos named target is left alone");
    assert_eq!(of(Rule::NodeModules), 1, "only the outermost node_modules");
    assert_eq!(of(Rule::AppCaches), 1);
    assert_eq!(of(Rule::OldInstallers), 1);
    assert!(cleanup(&tree, &home, 0).iter().all(|s| s.rule != Rule::OldInstallers), "a new installer is not old");
}

#[test]
fn finds_identical_files_and_keeps_one() {
    let (_dir, home, tree) = home();
    let groups = duplicates(&tree, &home, MB as u64, &AtomicBool::new(false), &AtomicU64::new(0));
    assert_eq!(groups.len(), 1, "{groups:?}");
    let paths: Vec<String> = groups[0].copies.iter().map(|c| c.path.clone()).collect();
    assert_eq!(paths.len(), 2);
    assert!(check_duplicates(&groups, &paths[1..]).is_ok());
    assert!(check_duplicates(&groups, &paths).is_err(), "one copy must stay");
    write(Path::new(&paths[1]), 2 * MB, 9);
    assert!(check_duplicates(&groups, &paths[1..]).is_err(), "it is no longer a duplicate");
    let cancelled = duplicates(&tree, &home, MB as u64, &AtomicBool::new(true), &AtomicU64::new(0));
    assert!(cancelled.is_empty());
}

#[test]
fn the_map_search_and_forgetting_agree_with_the_tree() {
    let (_dir, home, mut tree) = home();
    let map = tree.map(0, 3).unwrap();
    assert_eq!(map.size, tree.total());
    assert_eq!(map.children.iter().map(|c| c.size).sum::<u64>(), map.size, "the parts add up to the whole");

    let hits = tree.search("MOV", 10);
    assert!(hits.iter().any(|h| h.name == "Movies") && hits.iter().any(|h| h.name == "a.mov"), "{hits:?}");
    assert!(tree.search("  ", 10).is_empty());

    let before = tree.total();
    let movies = tree.find(&home.join("Movies")).unwrap();
    let size = tree.folder(movies).unwrap().size;
    tree.forget(&home.join("Movies"));
    assert_eq!(tree.total(), before - size);
    assert!(tree.search("b.mov", 10).is_empty() && tree.find(&home.join("Movies")).is_none());
    let dmg = tree.list(tree.find(&home.join("Downloads")).unwrap(), false)[0].size;
    tree.forget(&home.join("Downloads/tool.dmg"));
    assert_eq!(tree.total(), before - size - dmg);
    tree.forget(&home.join("never/existed"));
    assert_eq!(tree.total(), before - size - dmg);
}

#[test]
fn a_big_folder_of_middling_files_still_shows_them_on_the_map() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let many = root.join("outer/many");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..60 {
        std::fs::write(many.join(format!("{i:02}.bin")), vec![i as u8; 1_100_000]).unwrap();
    }
    let tree = scan(&root, ScanOptions::default(), &Progress::default(), &AtomicBool::new(false)).unwrap();
    let map = tree.map(0, 3).unwrap();
    let many = &map.children[0].children[0];
    assert_eq!(many.name, "many");
    assert_eq!(many.children.len(), 60, "each file is 1.6% of the map, well worth showing");
}
