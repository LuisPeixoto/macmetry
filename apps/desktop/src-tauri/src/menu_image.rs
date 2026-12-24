//! The menu bar readings drawn as one picture, for when small charts are chosen: a title can only hold text.
//!
//! The picture is a template, so only its shape counts and macOS paints it for a light or a dark bar.

use crate::state::LivePoint;
use macmetry_core::Metric;
use objc2::AllocAnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSBezierPath, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace, NSFont, NSFontAttributeName, NSFontWeightRegular,
    NSForegroundColorAttributeName, NSGraphicsContext, NSImage, NSStringDrawing,
};
use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSSize, NSString};

/// The readings that can carry a chart.
pub const CHART_ITEMS: [&str; 4] = ["cpu", "memory", "gpu", "network"];

/// Readings drawn in one chart, newest on the right.
pub const BARS: usize = 8;
/// A network chart is drawn against at least this rate, so background chatter does not look like a busy line.
const NET_FLOOR_BPS: f64 = 100_000.0;

/// Pixels per point.
const SCALE: f64 = 2.0;
/// The height the menu bar gives a picture, in points.
const HEIGHT: f64 = 18.0;
const CHART_HEIGHT: f64 = 11.0;
const BAR_WIDTH: f64 = 2.0;
const BAR_GAP: f64 = 1.0;
const CHART_WIDTH: f64 = BARS as f64 * (BAR_WIDTH + BAR_GAP) - BAR_GAP;
const ICON_GAP: f64 = 5.0;
const CHART_LEAD: f64 = 4.0;
const SEGMENT_GAP: f64 = 9.0;

/// One reading as drawn: its text and, when chosen, the height of each bar in pixels. A missing reading has no bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub bars: Option<Vec<Option<u8>>>,
}

/// Heights in whole pixels, so two readings that would look the same do not count as a change.
fn height_px(share: f64) -> u8 {
    let full = CHART_HEIGHT * SCALE;
    (share.clamp(0.0, 1.0) * full).round().max(1.0) as u8
}

/// The last [`BARS`] readings of an item, oldest first, padded on the left while there are fewer.
pub fn bars(item: &str, history: &[LivePoint]) -> Vec<Option<u8>> {
    let at = |point: &LivePoint, metric: Metric| {
        let index = Metric::ALL.iter().position(|m| *m == metric)?;
        point.v.get(index).copied().flatten().filter(|v| v.is_finite())
    };
    let recent = &history[history.len().saturating_sub(BARS)..];
    let values: Vec<Option<f64>> = recent
        .iter()
        .map(|point| match item {
            "cpu" => at(point, Metric::CpuTotal),
            "memory" => at(point, Metric::MemoryUsedPct),
            "gpu" => at(point, Metric::GpuUtilization),
            "network" => match (at(point, Metric::NetRxBps), at(point, Metric::NetTxBps)) {
                (None, None) => None,
                (rx, tx) => Some(rx.unwrap_or(0.0) + tx.unwrap_or(0.0)),
            },
            _ => None,
        })
        .collect();
    let top = if item == "network" { values.iter().flatten().copied().fold(NET_FLOOR_BPS, f64::max) } else { 100.0 };
    let mut out = vec![None; BARS - values.len()];
    out.extend(values.into_iter().map(|v| v.map(|v| height_px(v / top))));
    out
}

fn attributes() -> Retained<NSDictionary<NSString, AnyObject>> {
    let size = NSFont::menuBarFontOfSize(0.0).pointSize();
    // Digits of one width, so the item does not shift its neighbours as numbers change.
    // SAFETY: the weight is one of AppKit's own constants.
    let font = unsafe { NSFont::monospacedDigitSystemFontOfSize_weight(size, NSFontWeightRegular) };
    let color = NSColor::blackColor();
    // SAFETY: AppKit's attribute names are constant strings that live for as long as the process.
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [font.as_ref(), color.as_ref()];
    NSDictionary::from_slices(&keys, &values)
}

/// The segments, after the app's mark when one is given, as RGBA pixels with the width and height.
pub fn draw(icon_png: Option<&[u8]>, segments: &[Segment]) -> Option<(Vec<u8>, u32, u32)> {
    autoreleasepool(|_| {
        let attributes = attributes();
        let texts: Vec<(Retained<NSString>, NSSize)> = segments
            .iter()
            .map(|s| {
                let text = NSString::from_str(&s.text);
                // SAFETY: the attributes hold a font and a color under their own names.
                let size = unsafe { text.sizeWithAttributes(Some(&attributes)) };
                (text, size)
            })
            .collect();

        let mark = if icon_png.is_some() { HEIGHT } else { 0.0 };
        let lead = |i: usize| match i {
            0 if icon_png.is_some() => ICON_GAP,
            0 => 0.0,
            _ => SEGMENT_GAP,
        };
        let mut width = mark;
        for (i, (segment, (_, size))) in segments.iter().zip(&texts).enumerate() {
            width += lead(i) + size.width.ceil();
            if segment.bars.is_some() {
                width += CHART_LEAD + CHART_WIDTH;
            }
        }
        let (wide, high) = ((width.ceil() * SCALE) as isize, (HEIGHT * SCALE) as isize);

        // SAFETY: a null plane pointer asks AppKit to allocate the pixels, and the numbers describe 8-bit RGBA rows
        // with no padding.
        let bitmap = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), wide, high, 8, 4, true, false, NSDeviceRGBColorSpace,
                wide * 4, 32,
            )
        }?;
        // Drawing below is in points; the bitmap has two pixels for each.
        bitmap.setSize(NSSize::new(wide as f64 / SCALE, HEIGHT));
        let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&context));

        if let Some(png) = icon_png
            && let Some(icon) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png))
        {
            icon.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(HEIGHT, HEIGHT)));
        }
        let black = NSColor::blackColor();
        let mut x = mark;
        for (i, (segment, (text, size))) in segments.iter().zip(&texts).enumerate() {
            x += lead(i);
            let y = ((HEIGHT - size.height) / 2.0).round();
            // SAFETY: the same attributes the text was measured with.
            unsafe { text.drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&attributes)) };
            x += size.width.ceil();
            if let Some(bars) = &segment.bars {
                x += CHART_LEAD;
                let base = (HEIGHT - CHART_HEIGHT) / 2.0;
                black.setFill();
                for (n, bar) in bars.iter().enumerate() {
                    if let Some(px) = bar {
                        let left = x + n as f64 * (BAR_WIDTH + BAR_GAP);
                        let size = NSSize::new(BAR_WIDTH, f64::from(*px) / SCALE);
                        NSBezierPath::fillRect(NSRect::new(NSPoint::new(left, base), size));
                    }
                }
                x += CHART_WIDTH;
            }
        }
        context.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();

        let data = bitmap.bitmapData();
        if data.is_null() {
            return None;
        }
        // SAFETY: the bitmap owns `high` rows of `wide * 4` bytes, as asked for above, and is still alive.
        let pixels = unsafe { std::slice::from_raw_parts(data, (wide * high * 4) as usize) }.to_vec();
        Some((pixels, wide as u32, high as u32))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICON: &[u8] = include_bytes!("../icons/tray.png");

    fn point(values: &[(Metric, f64)]) -> LivePoint {
        let v = Metric::ALL.iter().map(|m| values.iter().find(|(k, _)| k == m).map(|(_, v)| *v)).collect();
        LivePoint { ts: 0, v }
    }

    #[test]
    fn a_short_history_is_padded_and_gaps_have_no_bar() {
        assert_eq!(bars("cpu", &[]), vec![None; BARS]);
        let history = [point(&[(Metric::CpuTotal, 100.0)]), point(&[]), point(&[(Metric::CpuTotal, 0.0)])];
        let drawn = bars("cpu", &history);
        assert_eq!(drawn[..BARS - 3], vec![None; BARS - 3]);
        assert_eq!(
            drawn[BARS - 3..],
            [Some(22), None, Some(1)],
            "an idle reading is still a bar, a missing one is not"
        );
    }

    #[test]
    fn only_the_latest_readings_are_drawn_and_nothing_overflows() {
        let mut history = vec![point(&[(Metric::CpuTotal, 0.0)]); 5];
        history.extend(vec![point(&[(Metric::CpuTotal, 250.0)]); BARS]);
        assert_eq!(bars("cpu", &history), vec![Some(22); BARS]);
    }

    #[test]
    fn a_quiet_network_stays_low_and_a_busy_one_fills_the_chart() {
        let quiet = [point(&[(Metric::NetRxBps, 2_000.0), (Metric::NetTxBps, 1_000.0)])];
        assert_eq!(bars("network", &quiet)[BARS - 1], Some(1));
        let busy = [point(&[(Metric::NetRxBps, 8e6)]), point(&[(Metric::NetRxBps, 2e6), (Metric::NetTxBps, 2e6)])];
        assert_eq!(bars("network", &busy)[BARS - 2..], [Some(22), Some(11)]);
    }

    fn inked(pixels: &[u8]) -> usize {
        pixels.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count()
    }

    #[test]
    fn draws_at_menu_bar_height_and_grows_with_what_is_chosen() {
        let text = Segment { text: "CPU 62%".into(), bars: None };
        let chart = Segment { text: "CPU 62%".into(), bars: Some(vec![Some(22); BARS]) };
        let (plain, narrow, high) = draw(Some(ICON), std::slice::from_ref(&text)).expect("drawn");
        let (with_chart, wide, _) = draw(Some(ICON), std::slice::from_ref(&chart)).expect("drawn");
        assert_eq!(high, 36);
        assert_eq!(plain.len(), (narrow * high * 4) as usize);
        assert_eq!(wide - narrow, ((CHART_LEAD + CHART_WIDTH) * SCALE) as u32);
        // Eight full bars of 4 by 22 pixels.
        assert!(inked(&with_chart) >= inked(&plain) + BARS * 4 * 22 - 8, "the bars are there");
        let (_, alone, _) = draw(None, std::slice::from_ref(&text)).expect("drawn");
        assert_eq!(narrow - alone, ((HEIGHT + ICON_GAP) * SCALE) as u32, "a reading of its own carries no mark");
        assert!(
            with_chart.as_chunks::<4>().0.iter().all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0),
            "a template is one colour"
        );
    }
}
