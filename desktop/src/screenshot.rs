//! Screenshots: one per 10-minute block while the timer runs, all monitors in one JPEG (Q102, Q105).

use std::process::Command;
use std::thread;

use image::codecs::jpeg::JpegEncoder;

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

/// Scales a captured image to at most WIDTH pixels wide and encodes it as JPEG.
pub fn shrink(captured: &[u8]) -> Option<Vec<u8>> {
    let mut image = image::load_from_memory(captured).ok()?;
    if image.width() > WIDTH {
        image = image.thumbnail(WIDTH, u32::MAX);
    }
    let mut jpeg = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut jpeg, 70);
    image.into_rgb8().write_with_encoder(encoder).ok()?;
    Some(jpeg)
}

/// Captures every monitor as one image with grim and shrinks it; None when anything fails (Q103).
pub fn capture() -> Option<Vec<u8>> {
    // PPM is raw pixels, so nothing is compressed twice; grim stitches all outputs by default.
    let output = Command::new("grim")
        .args(["-t", "ppm", "-"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    shrink(&output.stdout)
}

/// Tells the user a screenshot was taken (Q103).
pub fn notify() {
    // Waited for on a thread of its own, so the UI never blocks and no zombie process is left.
    thread::spawn(|| {
        Command::new("notify-send")
            .args(["hivetime", "Screenshot taken"])
            .status()
    });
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

    /// Takes one real screenshot of this machine and shows the notification.
    /// Run by hand: `cargo test real_capture -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_capture() {
        let jpeg = capture().expect("grim captured nothing");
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
