//! Screenshots: one per 10-minute block while the timer runs, all monitors in one JPEG (Q102, Q105).
//!
//! Each system captures with what it has built in (Q168): grim on Linux, `screencapture` on macOS, GDI on Windows.

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, RgbImage};

use crate::activity::BLOCK;

/// Captures wider than this are scaled down to it, keeping their shape (Q105).
pub const WIDTH: u32 = 1280;

/// A moment in the tracked part of a block, from `random`: the block itself, or from the timer's start on.
pub fn moment(block_start: i64, started_at: i64, random: u64) -> i64 {
    let from = block_start.max(started_at);
    // At least 1 so a start after the block (clock set back) cannot divide by zero; that moment is never reached.
    let span = (block_start + BLOCK - from).max(1);
    from + (random % span as u64) as i64
}

/// Scales a captured image file (PPM, PNG or JPEG) to at most WIDTH pixels wide and encodes it as JPEG.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub fn shrink(captured: &[u8]) -> Option<Vec<u8>> {
    finish(image::load_from_memory(captured).ok()?)
}

/// Scales an image to at most WIDTH pixels wide and encodes it as JPEG.
pub fn finish(mut image: DynamicImage) -> Option<Vec<u8>> {
    if image.width() > WIDTH {
        image = image.thumbnail(WIDTH, u32::MAX);
    }
    let mut jpeg = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut jpeg, 70);
    image.into_rgb8().write_with_encoder(encoder).ok()?;
    Some(jpeg)
}

/// Pixels as Windows GDI writes them (blue, green, red, unused; top row first) as an RGB image.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub fn bgra_to_rgb(width: u32, height: u32, bgra: &[u8]) -> Option<RgbImage> {
    let size = width as usize * height as usize * 4;
    if bgra.len() < size {
        return None;
    }
    let rgb = bgra[..size]
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]])
        .collect();
    RgbImage::from_raw(width, height, rgb)
}

/// Puts one image per monitor side by side, left to right, on black; None for no monitors.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub fn stitch(monitors: Vec<RgbImage>) -> Option<RgbImage> {
    if monitors.is_empty() {
        return None;
    }
    let width = monitors.iter().map(RgbImage::width).sum();
    let height = monitors.iter().map(RgbImage::height).max().unwrap_or(0);
    let mut all = RgbImage::new(width, height);
    let mut left = 0;
    for monitor in &monitors {
        image::imageops::replace(&mut all, monitor, i64::from(left), 0);
        left += monitor.width();
    }
    Some(all)
}

/// Captures every monitor as one image and shrinks it; None when anything fails (Q103).
pub fn capture() -> Option<Vec<u8>> {
    platform::capture()
}

/// Tells the user a screenshot was taken (Q103).
pub fn notify() {
    crate::notify::show("Screenshot taken");
}

#[cfg(target_os = "linux")]
mod platform {
    use std::process::Command;

    /// grim stitches all Wayland outputs by default.
    pub fn capture() -> Option<Vec<u8>> {
        // PPM is raw pixels, so nothing is compressed twice.
        let output = Command::new("grim")
            .args(["-t", "ppm", "-"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        super::shrink(&output.stdout)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::fs;
    use std::process::Command;
    use std::sync::Once;

    /// More displays than anyone has; screencapture writes one file per display it finds.
    const MAX_DISPLAYS: usize = 8;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
        fn CGRequestScreenCaptureAccess() -> bool;
    }

    static ASKED: Once = Once::new();

    /// Whether macOS lets the app see other windows; asks the user once per run when it does not (Q169).
    fn allowed() -> bool {
        // SAFETY: both take no arguments and only read or request this app's own permission.
        if unsafe { CGPreflightScreenCaptureAccess() } {
            return true;
        }
        ASKED.call_once(|| {
            unsafe { CGRequestScreenCaptureAccess() };
            crate::notify::show(
                "Screenshots are off. Allow hivetime under Privacy & Security, Screen Recording, then open it again.",
            );
        });
        false
    }

    /// screencapture writes each display to its own file; they are stitched left to right.
    ///
    /// Without Screen Recording permission there is no screenshot (Q169).
    pub fn capture() -> Option<Vec<u8>> {
        if !allowed() {
            return None;
        }
        let dir = std::env::temp_dir().join(format!("hivetime-shot-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).ok()?;
        let files: Vec<_> = (1..=MAX_DISPLAYS)
            .map(|n| dir.join(format!("{n}.png")))
            .collect();
        // -x: no shutter sound; -t png: lossless, so the JPEG is compressed once.
        let status = Command::new("screencapture")
            .args(["-x", "-t", "png"])
            .args(&files)
            .status();
        let monitors = files
            .iter()
            .filter_map(|file| image::open(file).ok())
            .map(image::DynamicImage::into_rgb8)
            .collect();
        let _ = fs::remove_dir_all(&dir);
        if !status.ok()?.success() {
            return None;
        }
        super::finish(super::stitch(monitors)?.into())
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr::null_mut;

    use windows_sys::Win32::Graphics::Gdi as gdi;
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;

    /// Copies the virtual screen, which spans every monitor in their real layout.
    ///
    /// eframe makes the process DPI aware, so the sizes are real pixels on scaled monitors too.
    pub fn capture() -> Option<Vec<u8>> {
        // SAFETY: every handle is checked before use and released on every path below;
        // the pixel buffer is exactly the size GetDIBits is told to fill.
        unsafe {
            let x = wm::GetSystemMetrics(wm::SM_XVIRTUALSCREEN);
            let y = wm::GetSystemMetrics(wm::SM_YVIRTUALSCREEN);
            let width = wm::GetSystemMetrics(wm::SM_CXVIRTUALSCREEN);
            let height = wm::GetSystemMetrics(wm::SM_CYVIRTUALSCREEN);
            if width <= 0 || height <= 0 {
                return None;
            }
            let screen = gdi::GetDC(null_mut());
            if screen.is_null() {
                return None;
            }
            let memory = gdi::CreateCompatibleDC(screen);
            let bitmap = gdi::CreateCompatibleBitmap(screen, width, height);
            let mut pixels = vec![0u8; width as usize * height as usize * 4];
            let mut lines = 0;
            let mut copied = false;
            if !memory.is_null() && !bitmap.is_null() {
                let old = gdi::SelectObject(memory, bitmap);
                // CAPTUREBLT includes layered windows, which many apps draw with.
                let rop = gdi::SRCCOPY | gdi::CAPTUREBLT;
                copied = gdi::BitBlt(memory, 0, 0, width, height, screen, x, y, rop) != 0;
                gdi::SelectObject(memory, old);
                let mut info: gdi::BITMAPINFO = std::mem::zeroed();
                info.bmiHeader.biSize = size_of::<gdi::BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = width;
                // Negative height asks for the top row first.
                info.bmiHeader.biHeight = -height;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                info.bmiHeader.biCompression = gdi::BI_RGB;
                lines = gdi::GetDIBits(
                    memory,
                    bitmap,
                    0,
                    height as u32,
                    pixels.as_mut_ptr().cast(),
                    &mut info,
                    gdi::DIB_RGB_COLORS,
                );
            }
            if !bitmap.is_null() {
                gdi::DeleteObject(bitmap);
            }
            if !memory.is_null() {
                gdi::DeleteDC(memory);
            }
            gdi::ReleaseDC(null_mut(), screen);
            if !copied || lines != height {
                return None;
            }
            let image = super::bgra_to_rgb(width as u32, height as u32, &pixels)?;
            super::finish(image.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PPM image as `grim -t ppm` writes it, one flat colour.
    fn ppm(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
        bytes.resize(bytes.len() + (width * height * 3) as usize, 0x80);
        bytes
    }

    #[test]
    fn the_moment_lies_in_the_tracked_part_of_the_block() {
        for random in [0, 1, 599, 600, 12_345, u64::MAX] {
            // Timer started mid-block: only 1000..1200 is tracked.
            let at = moment(600, 1_000, random);
            assert!((1_000..1_200).contains(&at), "{random}: {at}");
            // Timer ran since before the block: the whole block is tracked.
            let at = moment(1_200, 1_000, random);
            assert!((1_200..1_800).contains(&at), "{random}: {at}");
        }
    }

    #[test]
    fn the_moment_is_random_inside_the_block() {
        let moments: std::collections::HashSet<_> =
            (0..50u64).map(|n| moment(1_200, 0, n * 7_919)).collect();
        assert!(moments.len() > 10, "{moments:?}");
    }

    #[test]
    fn a_wide_capture_is_shrunk_to_a_1280_px_wide_jpeg() {
        let jpeg = shrink(&ppm(2_560, 720)).unwrap();
        assert_eq!(&jpeg[..3], b"\xff\xd8\xff");
        let image = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((image.width(), image.height()), (WIDTH, 360));
    }

    #[test]
    fn a_narrow_capture_keeps_its_size() {
        let image = image::load_from_memory(&shrink(&ppm(800, 600)).unwrap()).unwrap();
        assert_eq!((image.width(), image.height()), (800, 600));
    }

    #[test]
    fn a_broken_capture_is_no_screenshot() {
        assert_eq!(shrink(b"not an image"), None);
    }

    #[test]
    fn windows_bgra_pixels_become_rgb() {
        // Two pixels as GDI writes them: blue-green-red-unused.
        let image = bgra_to_rgb(2, 1, &[1, 2, 3, 0, 10, 20, 30, 255]).unwrap();
        assert_eq!(image.as_raw(), &[3, 2, 1, 30, 20, 10]);
    }

    #[test]
    fn a_short_bgra_buffer_is_no_image() {
        assert_eq!(bgra_to_rgb(2, 2, &[0; 8]), None);
    }

    #[test]
    fn monitors_are_stitched_left_to_right() {
        let left = RgbImage::from_pixel(4, 3, image::Rgb([1, 1, 1]));
        let right = RgbImage::from_pixel(2, 5, image::Rgb([2, 2, 2]));
        let both = stitch(vec![left, right]).unwrap();
        assert_eq!((both.width(), both.height()), (6, 5));
        assert_eq!(both.get_pixel(0, 0), &image::Rgb([1, 1, 1]));
        assert_eq!(both.get_pixel(4, 4), &image::Rgb([2, 2, 2]));
        // Below the shorter monitor stays black.
        assert_eq!(both.get_pixel(0, 4), &image::Rgb([0, 0, 0]));
    }

    #[test]
    fn no_monitors_is_no_image() {
        assert_eq!(stitch(Vec::new()), None);
    }

    #[test]
    fn a_wide_stitched_image_is_shrunk_like_a_capture() {
        let wide = RgbImage::from_pixel(2_560, 720, image::Rgb([9, 9, 9]));
        let image = image::load_from_memory(&finish(wide.into()).unwrap()).unwrap();
        assert_eq!((image.width(), image.height()), (WIDTH, 360));
    }

    /// Takes one real screenshot of this machine and shows the notification.
    /// Run by hand: `cargo test real_capture -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_capture() {
        let jpeg = capture().expect("the capture tool captured nothing");
        let image = image::load_from_memory(&jpeg).unwrap();
        println!(
            "JPEG {} bytes, {}x{}",
            jpeg.len(),
            image.width(),
            image.height()
        );
        notify();
    }
}
