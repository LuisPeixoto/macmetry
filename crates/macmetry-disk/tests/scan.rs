//! The scan against folders built for the test.
#![cfg(target_os = "macos")]

use macmetry_disk::{EntryKind, Progress, ScanError, ScanOptions, Tree, scan};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn run(root: &Path) -> Tree {
    scan(root, ScanOptions { threads: 4, large_file: 100_000 }, &Progress::default(), &AtomicBool::new(false)).unwrap()
}

fn write(path: &Path, bytes: usize) -> u64 {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    // Random-ish so no file system trick stores it smaller.
    fs::write(path, (0..bytes).map(|i| (i * 31 % 251) as u8).collect::<Vec<_>>()).unwrap();
    path.metadata().unwrap().blocks() * 512
}

#[test]
fn adds_up_like_du_and_keeps_large_files_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let big = write(&root.join("a/big.mov"), 400_000);
    let small = write(&root.join("a/b/small.txt"), 10);
    let other = write(&root.join("c/other.bin"), 120_000);
    let tree = run(&root);
    assert_eq!(tree.total(), big + small + other);
    let top = tree.list(0, false);
    assert_eq!(top.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    let a = tree.find(&root.join("a")).unwrap();
    assert_eq!(tree.path_of(a).unwrap(), root.join("a"));
    assert_eq!(tree.list(a, false)[0].name, "big.mov");
    let b = tree.find(&root.join("a/b")).unwrap();
    assert_eq!(tree.list(b, false)[0].kind, EntryKind::Small);
    let expanded = tree.list(b, true);
    assert_eq!((expanded[0].name.as_str(), expanded[0].size), ("small.txt", small));
    assert!(tree.volume.is_none() && tree.unaccounted() == 0 && tree.items >= 5);
}

#[test]
fn links_are_not_followed_and_hard_links_count_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let size = write(&root.join("one/file.bin"), 300_000);
    fs::hard_link(root.join("one/file.bin"), root.join("two.bin")).unwrap();
    symlink(&root, root.join("one/cycle")).unwrap();
    symlink("/usr", root.join("outside")).unwrap();
    let tree = run(&root);
    let links: u64 =
        ["one/cycle", "outside"].iter().map(|l| root.join(l).symlink_metadata().unwrap().blocks() * 512).sum();
    assert_eq!(tree.total(), size + links);
}

#[test]
fn a_folder_without_access_is_reported_and_the_rest_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(&root.join("open/a.bin"), 200_000);
    write(&root.join("closed/b.bin"), 200_000);
    fs::set_permissions(root.join("closed"), fs::Permissions::from_mode(0o0)).unwrap();
    let tree = run(&root);
    fs::set_permissions(root.join("closed"), fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(tree.denied, 1);
    assert!(tree.list(0, false).iter().any(|e| e.name == "closed" && e.denied && e.size == 0));
    assert!(tree.total() >= 200_000);
}

#[test]
fn cancelling_and_bad_roots_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("f"), 10);
    let cancel = AtomicBool::new(true);
    let result = scan(dir.path(), ScanOptions::default(), &Progress::default(), &cancel);
    assert!(matches!(result, Err(ScanError::Cancelled)));
    let cancel = AtomicBool::new(false);
    for bad in [dir.path().join("f"), dir.path().join("missing")] {
        let result = scan(&bad, ScanOptions::default(), &Progress::default(), &cancel);
        assert!(matches!(result, Err(ScanError::Root { .. })), "{bad:?}");
    }
}

#[test]
fn an_empty_folder_is_an_empty_tree() {
    let dir = tempfile::tempdir().unwrap();
    let tree = run(dir.path());
    assert_eq!((tree.total(), tree.list(0, true).len()), (0, 0));
}
