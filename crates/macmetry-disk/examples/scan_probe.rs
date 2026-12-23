//! Scans a folder and prints how long it took and how the totals compare: `cargo run --release --example scan_probe -- /`.

#[cfg(target_os = "macos")]
fn main() {
    use macmetry_disk::{Progress, ScanOptions, scan};
    let path = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut options = ScanOptions::default();
    if let Some(n) = std::env::args().nth(2).and_then(|n| n.parse().ok()) {
        options.threads = n;
    }
    match scan(path.as_ref(), options, &Progress::default(), &cancel) {
        Ok(tree) => {
            let gb = |b: u64| b as f64 / 1e9;
            println!(
                "{} items, {} folders, {:.1} GB, {} denied, {:.1} s, unaccounted {:.1} GB",
                tree.items,
                tree.folders.len(),
                gb(tree.total()),
                tree.denied,
                tree.took_ms as f64 / 1000.0,
                gb(tree.unaccounted())
            );
            for e in tree.list(0, false).iter().take(8) {
                println!("{:>9.1} GB  {:?} {}", gb(e.size), e.kind, e.name);
            }
        }
        Err(e) => println!("{e}"),
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
