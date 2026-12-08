//! Screenshots: one per 10-minute block while the timer runs, all monitors in one JPEG (Q98, Q101).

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
