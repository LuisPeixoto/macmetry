//! The icon of the app a process belongs to, as macOS draws it, for the process lists.

use base64::Engine as _;
use objc2::AllocAnyThread;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext, NSWorkspace};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{State, async_runtime};

/// Pixels on a side: twice the size drawn, so it stays sharp on a Retina screen.
const SIDE: isize = 44;
/// Apps whose icon is remembered. When full, the cache starts again.
const MAX_CACHED: usize = 300;
/// The most processes one request may ask about.
const MAX_PIDS: usize = 256;

/// PNG data URLs by app bundle.
#[derive(Clone, Default)]
pub struct IconCache(Arc<Mutex<HashMap<String, Option<String>>>>);

/// The outermost `.app` a path is inside, so a helper shows the icon of the app it works for.
fn bundle_of(path: &str) -> Option<&str> {
    path.find(".app/").map(|at| &path[..at + 4])
}

fn render(bundle: &str) -> Option<String> {
    autoreleasepool(|_| {
        let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(bundle));
        // The icon is drawn into a bitmap of our size; asking it for an image would give its largest one.
        // SAFETY: a null plane pointer asks AppKit to allocate the pixels, and the numbers describe 8-bit RGBA.
        let bitmap = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), SIDE, SIDE, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
            )
        }?;
        let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&context));
        image.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(SIDE as f64, SIDE as f64)));
        NSGraphicsContext::restoreGraphicsState_class();
        // SAFETY: PNG takes no properties, so the empty dictionary has nothing of a wrong type in it.
        let png =
            unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.to_vec())))
    })
}

fn icon(cache: &IconCache, pid: i32) -> Option<String> {
    let path = macmetry_sys::process::executable_path(pid)?;
    let bundle = bundle_of(&path)?;
    if let Some(known) = cache.0.lock().get(bundle) {
        return known.clone();
    }
    // Drawn without the lock held, so one slow app does not hold up the others.
    let drawn = render(bundle);
    let mut map = cache.0.lock();
    if map.len() >= MAX_CACHED {
        map.clear();
    }
    map.insert(bundle.to_string(), drawn.clone());
    drawn
}

/// For each process, its app's icon, or `null` when it is not part of an app.
#[tauri::command]
pub async fn process_icons(
    cache: State<'_, IconCache>,
    pids: Vec<i32>,
) -> Result<HashMap<i32, Option<String>>, String> {
    let cache = cache.inner().clone();
    async_runtime::spawn_blocking(move || pids.into_iter().take(MAX_PIDS).map(|pid| (pid, icon(&cache, pid))).collect())
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_helper_belongs_to_the_outer_app() {
        let path = "/Applications/Browser.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper";
        assert_eq!(bundle_of(path), Some("/Applications/Browser.app"));
        assert_eq!(bundle_of("/usr/sbin/cfprefsd"), None);
    }

    #[test]
    fn a_system_app_has_an_icon_and_a_bare_program_has_none() {
        let url = render("/System/Library/CoreServices/Finder.app").expect("Finder has an icon");
        assert!(url.starts_with("data:image/png;base64,iVBOR"), "{}", &url[..40]);
        assert!(url.len() < 40_000, "a small picture, {} characters", url.len());
        assert_eq!(icon(&IconCache::default(), 1), None, "launchd is not an app");
    }
}
