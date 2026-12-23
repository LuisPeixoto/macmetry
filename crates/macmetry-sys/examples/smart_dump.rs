//! Prints what each physical drive reports, or with a folder argument saves the raw pages there. No serial numbers.

#[cfg(target_os = "macos")]
fn main() {
    if let Some(folder) = std::env::args().nth(1) {
        let folder = std::path::PathBuf::from(folder);
        let saved = macmetry_sys::smart::capture().map_err(|e| e.to_string()).and_then(|pages| {
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            pages
                .iter()
                .try_for_each(|(name, bytes)| std::fs::write(folder.join(name), bytes).map_err(|e| e.to_string()))
        });
        if let Err(e) = saved {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    match macmetry_sys::smart::read_drives() {
        Ok(drives) => drives.iter().for_each(|d| println!("{d:#?}\ndevices: {:?}", d.devices)),
        Err(e) => eprintln!("{e}"),
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
