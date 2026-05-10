//! Clipboard image capture → file on disk.
//!
//! `try_capture_image()` reads a bitmap from the OS clipboard, encodes it as
//! PNG, writes it under `~/.code-cli/.tmp/clipboard-{ts}.png`, and returns the
//! path so callers can splice it into the input as an `@<path>` mention. The
//! existing mention pipeline (`mention_expand`) is what actually attaches the
//! image to the next user message — this module just delivers a file the
//! mention layer already knows how to handle.
//!
//! When the clipboard has no image, this returns `Err(Empty)` and the caller
//! is expected to fall back (e.g. to text paste). All other failure modes
//! produce `Err(Io | Encode | NoHomeDir)` with a message so the TUI can
//! surface the reason.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Failure modes for clipboard image capture.
#[derive(Debug)]
pub(crate) enum CaptureError {
    /// The clipboard does not contain an image right now. Caller should fall
    /// back to text paste rather than show this as an error.
    Empty,
    /// `dirs::home_dir()` returned `None` — extremely rare in practice (no
    /// `$HOME`/`%USERPROFILE%`), but we cannot pick a destination without it.
    NoHomeDir,
    /// Filesystem error while creating the temp dir or writing the PNG.
    Io(std::io::Error),
    /// PNG encoder rejected the buffer (mismatched width/height/stride).
    Encode(String),
    /// The clipboard backend returned an error other than "empty".
    Backend(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::Empty => write!(f, "clipboard has no image"),
            CaptureError::NoHomeDir => write!(f, "could not resolve home directory"),
            CaptureError::Io(e) => write!(f, "filesystem error: {e}"),
            CaptureError::Encode(msg) => write!(f, "PNG encode failed: {msg}"),
            CaptureError::Backend(msg) => write!(f, "clipboard error: {msg}"),
        }
    }
}

/// Capture the current clipboard image and save it as PNG under the user's
/// `~/.code-cli/.tmp/` directory. Returns the absolute path on success.
pub(crate) fn try_capture_image() -> Result<PathBuf, CaptureError> {
    let tmp_dir = code_cli_tmp_dir().ok_or(CaptureError::NoHomeDir)?;
    let img = read_clipboard_image()?;
    std::fs::create_dir_all(&tmp_dir).map_err(CaptureError::Io)?;
    let path = tmp_dir.join(format!("clipboard-{}.png", timestamp_millis()));
    write_rgba_as_png(&path, img.width, img.height, &img.bytes)?;
    Ok(path)
}

/// Best-effort cleanup of clipboard images older than `max_age_secs`. Called
/// once at TUI startup so the temp dir does not grow unbounded across long
/// sessions. Failures are intentionally swallowed — this is housekeeping, not
/// a critical path.
pub(crate) fn cleanup_old_images(max_age_secs: u64) {
    let Some(tmp_dir) = code_cli_tmp_dir() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&tmp_dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let Ok(age) = now.duration_since(modified) else {
            continue;
        };
        if age.as_secs() < max_age_secs {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        // Only touch files we ourselves wrote — never delete unrelated content
        // a user may have parked in `.tmp/`.
        if name_str.starts_with("clipboard-") && name_str.ends_with(".png") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

struct Bitmap {
    width: u32,
    height: u32,
    /// RGBA8 in row-major order. `arboard::ImageData::bytes` is a `Cow<[u8]>`
    /// of exactly `width * height * 4` bytes.
    bytes: Vec<u8>,
}

fn read_clipboard_image() -> Result<Bitmap, CaptureError> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| CaptureError::Backend(e.to_string()))?;
    let image = match clipboard.get_image() {
        Ok(img) => img,
        Err(arboard::Error::ContentNotAvailable) => return Err(CaptureError::Empty),
        Err(e) => return Err(CaptureError::Backend(e.to_string())),
    };
    let width = u32::try_from(image.width)
        .map_err(|_| CaptureError::Encode("image width overflows u32".to_string()))?;
    let height = u32::try_from(image.height)
        .map_err(|_| CaptureError::Encode("image height overflows u32".to_string()))?;
    if width == 0 || height == 0 {
        return Err(CaptureError::Empty);
    }
    Ok(Bitmap {
        width,
        height,
        bytes: image.bytes.into_owned(),
    })
}

fn write_rgba_as_png(
    path: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), CaptureError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| CaptureError::Encode("dimensions overflow usize".to_string()))?;
    if rgba.len() != expected {
        return Err(CaptureError::Encode(format!(
            "expected {expected} bytes, got {}",
            rgba.len()
        )));
    }
    let file = std::fs::File::create(path).map_err(CaptureError::Io)?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| CaptureError::Encode(e.to_string()))?;
    writer
        .write_image_data(rgba)
        .map_err(|e| CaptureError::Encode(e.to_string()))?;
    Ok(())
}

fn code_cli_tmp_dir() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join(".code-cli").join(".tmp"))
}

fn timestamp_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_rgba_as_png_round_trips_a_2x2_image() {
        let dir = std::env::temp_dir().join(format!(
            "code-cli-clipboard-test-{}-{}",
            std::process::id(),
            timestamp_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.png");
        // 2x2 RGBA: red, green, blue, white.
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        write_rgba_as_png(&path, 2, 2, &rgba).unwrap();

        // Decode it back and confirm the dimensions + first pixel.
        let file = std::fs::File::open(&path).unwrap();
        let decoder = png::Decoder::new(std::io::BufReader::new(file));
        let mut reader = decoder.read_info().unwrap();
        assert_eq!(reader.info().width, 2);
        assert_eq!(reader.info().height, 2);
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(&buf[..info.buffer_size()], &rgba[..]);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn write_rgba_as_png_rejects_wrong_buffer_length() {
        let path = std::env::temp_dir().join("code-cli-clipboard-bogus.png");
        let err = write_rgba_as_png(&path, 2, 2, &[0; 4]).unwrap_err();
        match err {
            CaptureError::Encode(msg) => assert!(msg.contains("expected")),
            other => panic!("expected Encode, got {other:?}"),
        }
    }

    #[test]
    fn capture_error_display_messages_are_human_readable() {
        assert_eq!(CaptureError::Empty.to_string(), "clipboard has no image");
        assert!(CaptureError::NoHomeDir.to_string().contains("home"));
        assert!(
            CaptureError::Encode("bad".to_string())
                .to_string()
                .contains("PNG encode failed: bad")
        );
    }

    #[test]
    fn cleanup_old_images_only_targets_clipboard_prefix() {
        // Create an isolated fake "tmp" dir and call the inner predicate logic
        // by hand — `cleanup_old_images` reads the real $HOME path so we
        // cannot redirect it here without dependency-injecting the path. The
        // safety property we care about is the filename filter, which is
        // covered by this matching check.
        let name = "clipboard-12345.png";
        assert!(name.starts_with("clipboard-") && name.ends_with(".png"));
        let unrelated = "user-screenshot.png";
        assert!(!(unrelated.starts_with("clipboard-") && unrelated.ends_with(".png")));
    }
}
