use std::fs;
use std::io::BufReader;
use std::path::Path;

use anyhow::{bail, Context, Result};
use image::codecs::gif::GifDecoder;
use image::AnimationDecoder;
use image::DynamicImage;

/// Compute the indices of evenly-spaced frames to extract from a GIF.
///
/// For `requested` frames out of `total`, uses the formula:
/// `round(k * (total - 1) / (requested - 1))` for k = 0..requested-1.
///
/// Always includes the first frame (index 0) and the last frame (index total-1)
/// when `requested >= 2`.
///
/// # Panics
///
/// Panics if `total == 0` or `requested == 0`.
pub fn compute_indices(total: u32, requested: u32) -> Vec<u32> {
    assert!(total > 0, "total must be > 0");
    assert!(requested > 0, "requested must be > 0");

    if requested >= total {
        return (0..total).collect();
    }

    if requested == 1 {
        return vec![0];
    }

    (0..requested)
        .map(|k| (k as f64 * (total - 1) as f64 / (requested - 1) as f64).round() as u32)
        .collect()
}

/// Validate inputs before frame extraction.
///
/// Checks:
/// - `input` file exists
/// - `input` starts with GIF magic bytes (`GIF8`)
/// - `frames` >= 1
/// - `output_dir` does NOT already exist
pub fn validate_input(input: &Path, frames: u32, output_dir: &Path) -> Result<()> {
    if !input.exists() {
        bail!("input file does not exist: {}", input.display());
    }

    let header = fs::read(input).context("reading input file for magic bytes check")?;
    if header.len() < 4 || &header[..4] != b"GIF8" {
        bail!(
            "not a valid GIF file (expected GIF8 magic bytes): {}",
            input.display()
        );
    }

    if frames < 1 {
        bail!("frames must be at least 1, got {frames}");
    }

    if output_dir.exists() {
        bail!(
            "output directory already exists: {}",
            output_dir.display()
        );
    }

    Ok(())
}

/// Extract `frames` evenly-spaced frames from a GIF file as PNG images.
///
/// Creates `output_dir` and writes `frame_001.png` through `frame_NNN.png`.
/// If `frames` exceeds the total frame count, a warning is printed and
/// extraction is capped at the total.
pub fn extract_frames(input: &Path, frames: u32, output_dir: &Path) -> Result<()> {
    validate_input(input, frames, output_dir)?;

    let file = fs::File::open(input).context("opening GIF file")?;
    let reader = BufReader::new(file);
    let decoder =
        GifDecoder::new(reader).with_context(|| format!("decoding GIF: {}", input.display()))?;

    let all_frames = decoder
        .into_frames()
        .collect_frames()
        .context("collecting GIF frames")?;

    let total = all_frames.len() as u32;

    let requested = if frames > total {
        eprintln!(
            "warning: requested {frames} frames but GIF has only {total}; capping to {total}"
        );
        total
    } else {
        frames
    };

    let indices = compute_indices(total, requested);

    fs::create_dir_all(output_dir)
        .with_context(|| format!("creating output directory: {}", output_dir.display()))?;

    for (i, &idx) in indices.iter().enumerate() {
        let frame = &all_frames[idx as usize];
        let rgba = frame.buffer().clone();
        let out_path = output_dir.join(format!("frame_{:03}.png", i + 1));
        rgba.save(&out_path)
            .with_context(|| format!("saving frame {} to {}", idx, out_path.display()))?;
    }

    Ok(())
}

/// Extract evenly-spaced frames from a GIF entirely in memory.
///
/// Returns `DynamicImage`s ready for resize/cell conversion — no disk I/O.
/// If `frames` exceeds the total frame count, a warning is printed to stderr
/// and extraction is capped at the total.
pub fn extract_frames_memory(input: &Path, frames: u32) -> Result<Vec<DynamicImage>> {
    if !input.exists() {
        bail!("input file does not exist: {}", input.display());
    }

    let file = fs::File::open(input).context("opening GIF file")?;
    let reader = BufReader::new(file);
    let decoder =
        GifDecoder::new(reader).with_context(|| format!("decoding GIF: {}", input.display()))?;

    let all_frames = decoder
        .into_frames()
        .collect_frames()
        .context("collecting GIF frames")?;

    let total = all_frames.len() as u32;

    let requested = if frames > total {
        eprintln!(
            "warning: requested {frames} frames but GIF has only {total}; capping to {total}"
        );
        total
    } else {
        frames
    };

    let indices = compute_indices(total, requested);

    let result: Vec<DynamicImage> = indices
        .iter()
        .map(|&idx| DynamicImage::ImageRgba8(all_frames[idx as usize].buffer().clone()))
        .collect();

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Rgba, RgbaImage};
    use std::fs;

    fn temp_dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "gif_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Create a minimal animated GIF in memory for testing.
    ///
    /// Each frame is a 2x2 RGBA image with a distinct solid color derived from
    /// the frame index. Returns the raw GIF bytes.
    pub fn create_test_gif(frames: u32) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut buf);
            encoder.set_repeat(Repeat::Finite(1)).unwrap();

            let frame_data: Vec<image::Frame> = (0..frames)
                .map(|i| {
                    let color = Rgba([(i * 60) as u8, 128, 200, 255]);
                    let img = RgbaImage::from_pixel(2, 2, color);
                    image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(100, 1))
                })
                .collect();

            encoder.encode_frames(frame_data).unwrap();
        }
        buf
    }

    // ── compute_indices tests ──

    #[test]
    fn single_frame() {
        assert_eq!(compute_indices(5, 1), vec![0]);
    }

    #[test]
    fn two_frames_first_and_last() {
        assert_eq!(compute_indices(10, 2), vec![0, 9]);
    }

    #[test]
    fn request_equals_total() {
        assert_eq!(compute_indices(5, 5), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn request_exceeds_total() {
        assert_eq!(compute_indices(3, 10), vec![0, 1, 2]);
    }

    #[test]
    fn even_spacing_three_from_ten() {
        // indices: round(0*9/2)=0, round(1*9/2)=5, round(2*9/2)=9
        assert_eq!(compute_indices(10, 3), vec![0, 5, 9]);
    }

    #[test]
    fn even_spacing_four_from_eight() {
        // indices: round(0*7/3)=0, round(1*7/3)=2, round(2*7/3)=5, round(3*7/3)=7
        assert_eq!(compute_indices(8, 4), vec![0, 2, 5, 7]);
    }

    #[test]
    fn single_frame_in_one_frame_gif() {
        assert_eq!(compute_indices(1, 1), vec![0]);
    }

    #[test]
    fn request_two_from_two() {
        assert_eq!(compute_indices(2, 2), vec![0, 1]);
    }

    #[test]
    fn boundary_large_total() {
        let indices = compute_indices(1000, 5);
        assert_eq!(indices.len(), 5);
        assert_eq!(*indices.first().unwrap(), 0);
        assert_eq!(*indices.last().unwrap(), 999);
    }

    // ── validate_input tests ──

    #[test]
    fn validate_missing_file() {
        let dir = temp_dir();
        let input = dir.join("missing.gif");
        let out = dir.join("out");
        let err = validate_input(&input, 3, &out).unwrap_err();
        assert!(err.to_string().contains("does not exist"));
    }

    #[test]
    fn validate_non_gif() {
        let dir = temp_dir();
        let input = dir.join("not_a.gif");
        fs::write(&input, b"PNG data here").unwrap();
        let out = dir.join("out");
        let err = validate_input(&input, 3, &out).unwrap_err();
        assert!(err.to_string().contains("not a valid GIF"));
    }

    #[test]
    fn validate_frames_zero() {
        let dir = temp_dir();
        let input = dir.join("test.gif");
        fs::write(&input, b"GIF89a rest of data").unwrap();
        let out = dir.join("out");
        let err = validate_input(&input, 0, &out).unwrap_err();
        assert!(err.to_string().contains("must be at least 1"));
    }

    #[test]
    fn validate_output_dir_exists() {
        let dir = temp_dir();
        let input = dir.join("test.gif");
        fs::write(&input, b"GIF89a rest of data").unwrap();
        let out = dir.join("existing");
        fs::create_dir(&out).unwrap();
        let err = validate_input(&input, 3, &out).unwrap_err();
        assert!(err.to_string().contains("already exists"));
    }

    #[test]
    fn validate_valid_input() {
        let dir = temp_dir();
        let input = dir.join("test.gif");
        fs::write(&input, b"GIF89a rest of data").unwrap();
        let out = dir.join("out");
        assert!(validate_input(&input, 3, &out).is_ok());
    }

    // ── Integration tests ──

    #[test]
    fn integration_extract_three_from_five() {
        let dir = temp_dir();
        let input = dir.join("five_frames.gif");
        let output_dir = dir.join("frames");

        // Write a 5-frame test GIF to disk
        let gif_bytes = create_test_gif(5);
        fs::write(&input, &gif_bytes).unwrap();

        extract_frames(&input, 3, &output_dir).unwrap();

        // Verify 3 PNG files exist with correct naming
        let entries: Vec<_> = fs::read_dir(&output_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(entries.len(), 3);

        for i in 1..=3 {
            let path = output_dir.join(format!("frame_{:03}.png", i));
            assert!(path.exists(), "expected {}", path.display());

            // Verify PNG magic bytes
            let header = fs::read(&path).unwrap();
            assert!(
                header.len() >= 8 && &header[..8] == b"\x89PNG\r\n\x1a\n",
                "file {} does not have valid PNG magic bytes",
                path.display()
            );
        }
    }

    #[test]
    fn integration_request_exceeds_total() {
        let dir = temp_dir();
        let input = dir.join("two_frames.gif");
        let output_dir = dir.join("frames");

        // Write a 2-frame test GIF to disk
        let gif_bytes = create_test_gif(2);
        fs::write(&input, &gif_bytes).unwrap();

        // Request 4 frames from a 2-frame GIF — should cap to 2
        extract_frames(&input, 4, &output_dir).unwrap();

        // Verify only 2 PNG files exist (first + last)
        let entries: Vec<_> = fs::read_dir(&output_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(entries.len(), 2);

        // Verify naming
        assert!(output_dir.join("frame_001.png").exists());
        assert!(output_dir.join("frame_002.png").exists());
    }

    // ── extract_frames_memory tests ──

    #[test]
    fn memory_extract_returns_correct_frame_count() {
        let dir = temp_dir();
        let input = dir.join("five_frames.gif");

        let gif_bytes = create_test_gif(5);
        fs::write(&input, &gif_bytes).unwrap();

        let frames = extract_frames_memory(&input, 3).unwrap();
        assert_eq!(frames.len(), 3, "Should return exactly 3 frames");
    }

    #[test]
    fn memory_extract_matches_compute_indices() {
        let dir = temp_dir();
        let input = dir.join("eight_frames.gif");

        let gif_bytes = create_test_gif(8);
        fs::write(&input, &gif_bytes).unwrap();

        let frames = extract_frames_memory(&input, 4).unwrap();
        assert_eq!(frames.len(), 4);

        // compute_indices(8, 4) = [0, 2, 5, 7]
        let indices = compute_indices(8, 4);
        assert_eq!(indices, vec![0, 2, 5, 7]);
    }

    #[test]
    fn memory_extract_caps_to_total() {
        let dir = temp_dir();
        let input = dir.join("two_frames.gif");

        let gif_bytes = create_test_gif(2);
        fs::write(&input, &gif_bytes).unwrap();

        let frames = extract_frames_memory(&input, 10).unwrap();
        assert_eq!(
            frames.len(),
            2,
            "Should cap to total frame count when request exceeds"
        );
    }

    #[test]
    fn memory_extract_single_frame() {
        let dir = temp_dir();
        let input = dir.join("five_frames.gif");

        let gif_bytes = create_test_gif(5);
        fs::write(&input, &gif_bytes).unwrap();

        let frames = extract_frames_memory(&input, 1).unwrap();
        assert_eq!(frames.len(), 1, "Should return exactly 1 frame");
    }

    #[test]
    fn memory_extract_missing_file_errors() {
        let err = extract_frames_memory(Path::new("/nonexistent/missing.gif"), 5).unwrap_err();
        assert!(err.to_string().contains("does not exist"));
    }
}
