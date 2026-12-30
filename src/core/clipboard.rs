//! System clipboard monitoring, payload filtering, and `Self-Paste` suppression.
//!
//! Zero extra configuration and no `gpui` dependency:
//! - Ubuntu 26.04+ GNOME Wayland (`linux.rs`): talks exclusively to
//!   `org.pastepaw.ShellHelper.Clipboard` (`ProtocolVersion == 2`, `Meta.Selection`,
//!   `SELECTION_CLIPBOARD` only). Missing or incompatible extension fails startup explicitly;
//!   runtime disconnects log errors without falling back to GPUI.
//! - Windows 11 26H2+ (`windows.rs`): listens for `WM_CLIPBOARDUPDATE` on a hidden message-only
//!   window (`AddClipboardFormatListener`), while writes/reads continue using GPUI.
//!
//! Both backends ignore pre-existing clipboard contents on startup, capture `source_app`
//! immediately when the clipboard changes, prioritize `Image > file:// URI > plain text`,
//! preserve non-empty text verbatim, ignore whitespace-only text, and enforce fixed caps of
//! 20 MiB for images and 2 MiB for text.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_channel::Receiver;

use crate::core::clip::{ContentHash, TimestampMs};

/// Fixed upper bound for captured PNG clipboard payloads (20 MiB).
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;

/// Fixed upper bound for captured plain-text / file-URI clipboard payloads (2 MiB).
pub const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;

const SELF_WRITE_TTL: Duration = Duration::from_secs(3);
const MAX_PENDING_SELF_WRITES: usize = 8;

/// Payload emitted by the platform clipboard monitor after filtering and size checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardPayload {
    Text(String),
    ImagePng(Vec<u8>),
}

/// Captured system clipboard event ready to be inserted into `HistoryStore` (`Default History`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardEvent {
    pub payload: ClipboardPayload,
    pub source_app: String,
    pub created_at: TimestampMs,
}

fn self_writes() -> &'static Mutex<VecDeque<(ContentHash, Instant)>> {
    static PENDING: OnceLock<Mutex<VecDeque<(ContentHash, Instant)>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn prune_expired(queue: &mut VecDeque<(ContentHash, Instant)>, now: Instant) {
    queue.retain(|(_, ts)| now.saturating_duration_since(*ts) <= SELF_WRITE_TTL);
}

/// Outcome of routing a clipboard write through the platform backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    /// Handled natively by the OS helper (`true` on success, `false` on failure).
    Handled(bool),
    /// Caller should write using GPUI's clipboard API (Windows 11 26H2+).
    UseGpui,
}

/// Outcome of routing a plain-text clipboard read through the platform backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOutcome {
    /// Handled natively by the OS helper.
    Handled(Option<String>),
    /// Caller should read using GPUI's clipboard API (Windows 11 26H2+).
    UseGpui,
}

/// Verify that the required platform clipboard helper is available before starting the UI.
pub fn check_platform_ready() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux::check_protocol_version()
    }

    #[cfg(target_os = "windows")]
    {
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Write plain text via the OS clipboard helper when Linux owns clipboard I/O.
pub fn write_text(text: &str) -> WriteOutcome {
    #[cfg(target_os = "linux")]
    {
        WriteOutcome::Handled(linux::write_text(text))
    }

    #[cfg(target_os = "windows")]
    {
        let _ = text;
        WriteOutcome::UseGpui
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Write PNG image bytes via the OS clipboard helper when Linux owns clipboard I/O.
pub fn write_image_png(bytes: &[u8]) -> WriteOutcome {
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        tracing::warn!(
            bytes = bytes.len(),
            limit = MAX_IMAGE_BYTES,
            "refusing to write invalid PNG payload"
        );
        return WriteOutcome::Handled(false);
    }

    #[cfg(target_os = "linux")]
    {
        WriteOutcome::Handled(linux::write_image_png(bytes))
    }

    #[cfg(target_os = "windows")]
    {
        let _ = bytes;
        WriteOutcome::UseGpui
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Read plain text via the OS clipboard helper when Linux owns clipboard I/O.
pub fn read_text() -> ReadOutcome {
    #[cfg(target_os = "linux")]
    {
        ReadOutcome::Handled(linux::read_text())
    }

    #[cfg(target_os = "windows")]
    {
        ReadOutcome::UseGpui
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Choose the highest-priority capture MIME type offered on Linux (`Image > file:// URI > text`).
#[cfg(any(target_os = "linux", test))]
pub(super) fn select_capture_mime(mime_types: &[String]) -> Option<(&'static str, &'static str)> {
    const PRIORITIES: [(&str, &str); 4] = [
        ("image/png", "image"),
        ("text/uri-list", "uri_list"),
        ("text/plain;charset=utf-8", "text"),
        ("text/plain", "text"),
    ];
    PRIORITIES
        .into_iter()
        .find(|&(mime, _)| mime_types.iter().any(|offered| offered == mime))
}

/// Choose the best MIME type for plain-text pasting into `TextInput`.
#[cfg(any(target_os = "linux", test))]
pub(super) fn select_text_read_mime(mime_types: &[String]) -> Option<&'static str> {
    const PRIORITIES: [&str; 4] = [
        "text/plain;charset=utf-8",
        "text/plain",
        "UTF8_STRING",
        "text/uri-list",
    ];
    PRIORITIES
        .into_iter()
        .find(|&mime| mime_types.iter().any(|offered| offered == mime))
}

/// Record that PastePaw is about to write content with `hash` to the system clipboard so the
/// resulting echo event is completely suppressed (neither added nor timestamp-bumped).
pub fn mark_self_write_hash(hash: ContentHash) {
    let now = Instant::now();
    let mut guard = self_writes().lock().unwrap_or_else(|e| e.into_inner());
    prune_expired(&mut guard, now);
    if guard.len() >= MAX_PENDING_SELF_WRITES {
        guard.pop_front();
    }
    guard.push_back((hash, now));
}

/// Record that PastePaw is about to write `text` to the system clipboard.
pub fn mark_self_write_text(text: &str) {
    mark_self_write_hash(ContentHash::from_bytes(text.as_bytes()));
}

/// Consume the oldest non-expired self-write token when the platform confirms ownership
/// belonged to PastePaw without transferring payload bytes.
#[cfg(any(target_os = "windows", test))]
pub(super) fn consume_oldest_self_write() {
    let now = Instant::now();
    let mut guard = self_writes().lock().unwrap_or_else(|e| e.into_inner());
    prune_expired(&mut guard, now);
    guard.pop_front();
}

/// Return `true` (and consume the token) when `hash` matches a recent PastePaw clipboard write.
#[cfg(any(target_os = "windows", test))]
pub(super) fn consume_self_write(hash: &ContentHash) -> bool {
    let now = Instant::now();
    let mut guard = self_writes().lock().unwrap_or_else(|e| e.into_inner());
    prune_expired(&mut guard, now);
    if let Some(pos) = guard.iter().position(|(pending, _)| pending == hash) {
        guard.remove(pos);
        return true;
    }
    false
}

/// Filter plain text: skip blank/whitespace-only or oversized text, preserve valid text verbatim.
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub(super) fn filter_text(raw: String) -> Option<String> {
    if raw.trim().is_empty() {
        tracing::debug!(bytes = raw.len(), "skipping whitespace-only clipboard text");
        return None;
    }
    if raw.len() > MAX_TEXT_BYTES {
        tracing::warn!(
            bytes = raw.len(),
            limit = MAX_TEXT_BYTES,
            "skipping oversized clipboard text"
        );
        return None;
    }
    Some(raw)
}

/// Parse an RFC 2483 `text/uri-list` payload into newline-separated URIs.
#[cfg(any(target_os = "linux", test))]
pub(super) fn parse_uri_list(raw: &str) -> Option<String> {
    let uris: Vec<&str> = raw
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    if uris.is_empty() {
        return None;
    }
    filter_text(uris.join("\n"))
}

/// Validate captured PNG bytes against emptiness and `MAX_IMAGE_BYTES`.
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub(super) fn validate_image_png(bytes: Vec<u8>) -> Option<Vec<u8>> {
    if bytes.is_empty() {
        return None;
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        tracing::warn!(
            bytes = bytes.len(),
            limit = MAX_IMAGE_BYTES,
            "skipping oversized clipboard image"
        );
        return None;
    }
    Some(bytes)
}

/// Normalize a captured application identifier by trimming whitespace and dropping trailing
/// `.desktop` or `.exe` suffixes.
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub(super) fn normalize_source_app(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(stem) = strip_suffix_ignore_ascii_case(trimmed, ".desktop") {
        return stem.to_string();
    }
    if let Some(stem) = strip_suffix_ignore_ascii_case(trimmed, ".exe") {
        return stem.to_string();
    }
    trimmed.to_string()
}

#[cfg(any(target_os = "linux", target_os = "windows", test))]
fn strip_suffix_ignore_ascii_case<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    let split = value.len().checked_sub(suffix.len())?;
    let tail = value.get(split..)?;
    tail.eq_ignore_ascii_case(suffix).then_some(&value[..split])
}

/// Convert a Windows filesystem path into a percent-encoded `file://` URI.
#[cfg(any(target_os = "windows", test))]
pub(super) fn path_to_file_uri(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let (prefix, rest) = if let Some(unc) = normalized.strip_prefix("//?/UNC/") {
        ("file://", unc)
    } else if let Some(local) = normalized.strip_prefix("//?/") {
        ("file:///", local)
    } else if let Some(unc) = normalized.strip_prefix("//") {
        ("file://", unc)
    } else if normalized.starts_with('/') {
        ("file://", normalized.trim_start_matches('/'))
    } else {
        ("file:///", normalized.as_str())
    };

    let mut out = String::with_capacity(prefix.len() + rest.len() + 8);
    out.push_str(prefix);

    let bytes = rest.as_bytes();
    let preserve_drive_colon = prefix == "file:///"
        && bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':';

    for (idx, &byte) in bytes.iter().enumerate() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/')
            || (preserve_drive_colon && idx == 1);
        if keep {
            out.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

/// Decode an uncompressed Windows `CF_DIB` / `CF_DIBV5` buffer into PNG bytes.
/// Supports 32/24/16/8/4/1 bpp (`BI_RGB` and 32/16 bpp `BI_BITFIELDS`).
#[cfg(any(target_os = "windows", test))]
pub(super) fn decode_dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    const BI_RGB: u32 = 0;
    const BI_BITFIELDS: u32 = 3;
    const MAX_RGBA_BYTES: usize = 128 * 1024 * 1024;

    if dib.len() < 40 {
        return None;
    }

    let read_u16 = |offset: usize| -> Option<u16> {
        let slice = dib.get(offset..offset + 2)?;
        Some(u16::from_le_bytes([slice[0], slice[1]]))
    };
    let read_u32 = |offset: usize| -> Option<u32> {
        let slice = dib.get(offset..offset + 4)?;
        Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    };
    let read_i32 = |offset: usize| -> Option<i32> {
        let slice = dib.get(offset..offset + 4)?;
        Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    };

    let header_size = read_u32(0)? as usize;
    if header_size < 40 || header_size > dib.len() {
        return None;
    }

    let width_i32 = read_i32(4)?;
    let height_i32 = read_i32(8)?;
    let bit_count = read_u16(14)? as usize;
    let compression = read_u32(16)?;
    let colors_used = read_u32(32)? as usize;

    if width_i32 <= 0 || height_i32 == 0 {
        return None;
    }
    let width = width_i32 as usize;
    let height = height_i32.unsigned_abs() as usize;
    let top_down = height_i32 < 0;

    let pixel_count = width.checked_mul(height)?;
    if pixel_count.checked_mul(4)? > MAX_RGBA_BYTES {
        tracing::warn!(width, height, "skipping oversized DIB image");
        return None;
    }

    let mut offset = header_size;
    let (red_mask, green_mask, blue_mask, alpha_mask) = if compression == BI_BITFIELDS {
        if header_size == 40 {
            let r = read_u32(offset)?;
            let g = read_u32(offset + 4)?;
            let b = read_u32(offset + 8)?;
            offset = offset.checked_add(12)?;
            (r, g, b, 0u32)
        } else if header_size >= 52 {
            let r = read_u32(40)?;
            let g = read_u32(44)?;
            let b = read_u32(48)?;
            let a = if header_size >= 56 {
                read_u32(52)?
            } else {
                0u32
            };
            (r, g, b, a)
        } else {
            return None;
        }
    } else if compression == BI_RGB {
        match bit_count {
            32 => {
                let a = if header_size >= 56 {
                    read_u32(52)?
                } else {
                    0u32
                };
                (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, a)
            }
            16 => (0x7C00, 0x03E0, 0x001F, 0),
            _ => (0, 0, 0, 0),
        }
    } else {
        return None;
    };

    let palette_entries = if bit_count <= 8 {
        if colors_used > 0 {
            colors_used
        } else {
            1usize.checked_shl(bit_count as u32)?
        }
    } else {
        colors_used
    };
    let palette_offset = offset;
    let palette_bytes = palette_entries.checked_mul(4)?;
    let pixel_offset = palette_offset.checked_add(palette_bytes)?;
    if pixel_offset > dib.len() {
        return None;
    }

    let row_stride = width
        .checked_mul(bit_count)?
        .checked_add(31)?
        / 32
        * 4;
    let total_pixel_bytes = row_stride.checked_mul(height)?;
    let pixels = dib.get(pixel_offset..pixel_offset.checked_add(total_pixel_bytes)?)?;

    let scale_channel = |value: u32, mask: u32| -> u8 {
        if mask == 0 {
            return 0;
        }
        let shift = mask.trailing_zeros();
        let max_val = mask >> shift;
        if max_val == 0 {
            return 0;
        }
        let raw = (value & mask) >> shift;
        ((raw as u64 * 255 + (max_val as u64 / 2)) / max_val as u64) as u8
    };

    let (color_type, out_bytes) = match bit_count {
        32 => {
            let mut rgba = Vec::with_capacity(pixel_count * 4);
            let mut any_non_zero_alpha = false;
            for y in 0..height {
                let src_y = if top_down { y } else { height - 1 - y };
                let row = &pixels[src_y * row_stride..src_y * row_stride + width * 4];
                for chunk in row.as_chunks::<4>().0 {
                    let word = u32::from_le_bytes(*chunk);
                    let r = scale_channel(word, red_mask);
                    let g = scale_channel(word, green_mask);
                    let b = scale_channel(word, blue_mask);
                    let a = if alpha_mask != 0 {
                        let v = scale_channel(word, alpha_mask);
                        if v != 0 {
                            any_non_zero_alpha = true;
                        }
                        v
                    } else {
                        let v = chunk[3];
                        if v != 0 {
                            any_non_zero_alpha = true;
                        }
                        v
                    };
                    rgba.extend_from_slice(&[r, g, b, a]);
                }
            }
            // Many Win32 producers leave the alpha byte zeroed for opaque 32bpp DIBs.
            if !any_non_zero_alpha || (compression == BI_BITFIELDS && alpha_mask == 0) {
                for px in rgba.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
            }
            (png::ColorType::Rgba, rgba)
        }
        24 => {
            let mut rgb = Vec::with_capacity(pixel_count * 3);
            for y in 0..height {
                let src_y = if top_down { y } else { height - 1 - y };
                let row = &pixels[src_y * row_stride..src_y * row_stride + width * 3];
                for chunk in row.as_chunks::<3>().0 {
                    rgb.extend_from_slice(&[chunk[2], chunk[1], chunk[0]]);
                }
            }
            (png::ColorType::Rgb, rgb)
        }
        16 => {
            let mut rgb = Vec::with_capacity(pixel_count * 3);
            for y in 0..height {
                let src_y = if top_down { y } else { height - 1 - y };
                let row = &pixels[src_y * row_stride..src_y * row_stride + width * 2];
                for chunk in row.as_chunks::<2>().0 {
                    let word = u16::from_le_bytes(*chunk) as u32;
                    rgb.extend_from_slice(&[
                        scale_channel(word, red_mask),
                        scale_channel(word, green_mask),
                        scale_channel(word, blue_mask),
                    ]);
                }
            }
            (png::ColorType::Rgb, rgb)
        }
        8 | 4 | 1 => {
            let palette = &dib[palette_offset..palette_offset + palette_bytes];
            let mut rgb = Vec::with_capacity(pixel_count * 3);
            for y in 0..height {
                let src_y = if top_down { y } else { height - 1 - y };
                let row = &pixels[src_y * row_stride..(src_y + 1) * row_stride];
                for x in 0..width {
                    let idx = match bit_count {
                        8 => row[x] as usize,
                        4 => {
                            let b = row[x / 2];
                            if x % 2 == 0 {
                                (b >> 4) as usize
                            } else {
                                (b & 0x0F) as usize
                            }
                        }
                        1 => {
                            let b = row[x / 8];
                            ((b >> (7 - (x % 8))) & 1) as usize
                        }
                        _ => unreachable!(),
                    };
                    let entry = palette.get(idx * 4..idx * 4 + 4)?;
                    rgb.extend_from_slice(&[entry[2], entry[1], entry[0]]);
                }
            }
            (png::ColorType::Rgb, rgb)
        }
        _ => return None,
    };

    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width as u32, height as u32);
        encoder.set_color(color_type);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&out_bytes).ok()?;
    }

    validate_image_png(png_bytes)
}

/// Start the platform system clipboard listener on a background thread and return its event stream.
pub fn spawn() -> Receiver<ClipboardEvent> {
    let (tx, rx) = async_channel::unbounded();

    #[cfg(target_os = "linux")]
    linux::start(tx);

    #[cfg(target_os = "windows")]
    windows::start(tx);

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");

    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_capture_mime_follows_image_uri_text_priority() {
        let mimes = vec![
            "text/plain".to_string(),
            "text/plain;charset=utf-8".to_string(),
            "text/uri-list".to_string(),
            "image/png".to_string(),
        ];
        assert_eq!(select_capture_mime(&mimes), Some(("image/png", "image")));
        assert_eq!(
            select_capture_mime(&mimes[..3]),
            Some(("text/uri-list", "uri_list"))
        );
        assert_eq!(
            select_capture_mime(&mimes[..2]),
            Some(("text/plain;charset=utf-8", "text"))
        );
        assert_eq!(
            select_capture_mime(&mimes[..1]),
            Some(("text/plain", "text"))
        );
        assert_eq!(select_capture_mime(&["text/html".to_string()]), None);
    }

    #[test]
    fn select_text_read_mime_prefers_utf8_plain_text() {
        let mimes = vec![
            "text/uri-list".to_string(),
            "UTF8_STRING".to_string(),
            "text/plain".to_string(),
            "text/plain;charset=utf-8".to_string(),
        ];
        assert_eq!(select_text_read_mime(&mimes), Some("text/plain;charset=utf-8"));
        assert_eq!(select_text_read_mime(&mimes[..3]), Some("text/plain"));
        assert_eq!(select_text_read_mime(&mimes[..2]), Some("UTF8_STRING"));
        assert_eq!(select_text_read_mime(&mimes[..1]), Some("text/uri-list"));
    }

    #[test]
    fn write_image_png_rejects_empty_and_oversized_payloads() {
        assert_eq!(write_image_png(&[]), WriteOutcome::Handled(false));
        let oversized = vec![0u8; MAX_IMAGE_BYTES + 1];
        assert_eq!(write_image_png(&oversized), WriteOutcome::Handled(false));
    }

    #[test]
    fn filter_text_ignores_blank_and_preserves_indentation() {
        assert_eq!(filter_text(String::new()), None);
        assert_eq!(filter_text("   \t\r\n  ".into()), None);
        assert_eq!(
            filter_text("  fn main() {}\n".into()),
            Some("  fn main() {}\n".into())
        );
        assert_eq!(filter_text("a".repeat(MAX_TEXT_BYTES + 1)), None);
    }

    #[test]
    fn parse_uri_list_filters_comments_and_joins_uris() {
        assert_eq!(parse_uri_list("# comment\r\n\r\n"), None);
        assert_eq!(
            parse_uri_list("# nautilus\r\nfile:///tmp/a%20b.txt\r\n\r\nfile:///tmp/c.png\r\n"),
            Some("file:///tmp/a%20b.txt\nfile:///tmp/c.png".into())
        );
    }

    #[test]
    fn path_to_file_uri_handles_drive_unc_and_unicode() {
        assert_eq!(
            path_to_file_uri(r"C:\Users\alice\My Notes#1.txt"),
            "file:///C:/Users/alice/My%20Notes%231.txt"
        );
        assert_eq!(
            path_to_file_uri(r"\\?\C:\temp\a.png"),
            "file:///C:/temp/a.png"
        );
        assert_eq!(
            path_to_file_uri(r"\\server\share\文档.txt"),
            "file://server/share/%E6%96%87%E6%A1%A3.txt"
        );
    }

    #[test]
    fn normalize_source_app_strips_platform_suffixes() {
        assert_eq!(normalize_source_app("  chrome.EXE "), "chrome");
        assert_eq!(
            normalize_source_app("org.gnome.Terminal.desktop"),
            "org.gnome.Terminal"
        );
        assert_eq!(normalize_source_app("Code"), "Code");
    }

    #[test]
    fn self_write_suppression_is_one_shot() {
        // Clear any leftover tokens from parallel tests.
        self_writes().lock().unwrap().clear();

        let text = "unique-self-paste-token-check";
        let hash = ContentHash::from_bytes(text.as_bytes());
        mark_self_write_text(text);
        assert!(consume_self_write(&hash));
        assert!(!consume_self_write(&hash));

        mark_self_write_text(text);
        consume_oldest_self_write();
        assert!(!consume_self_write(&hash));
    }

    #[test]
    fn decode_dib_to_png_converts_bottom_up_24bpp_and_32bpp() {
        // 2x1 24bpp bottom-up BGR: red pixel (0,0,255), blue pixel (255,0,0), padded to 8 bytes.
        let mut dib24 = Vec::new();
        dib24.extend_from_slice(&40u32.to_le_bytes()); // biSize
        dib24.extend_from_slice(&2i32.to_le_bytes()); // biWidth
        dib24.extend_from_slice(&1i32.to_le_bytes()); // biHeight (bottom-up)
        dib24.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
        dib24.extend_from_slice(&24u16.to_le_bytes()); // biBitCount
        dib24.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
        dib24.extend_from_slice(&[0u8; 20]); // rest of BITMAPINFOHEADER
        dib24.extend_from_slice(&[0, 0, 255, 255, 0, 0, 0, 0]);

        let png24 = decode_dib_to_png(&dib24).expect("24bpp DIB should decode to PNG");
        assert!(png24.starts_with(b"\x89PNG\r\n\x1a\n"));

        let decoder = png::Decoder::new(std::io::Cursor::new(&png24));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(info.width, 2);
        assert_eq!(info.height, 1);
        assert_eq!(info.color_type, png::ColorType::Rgb);
        assert_eq!(&buf[..info.buffer_size()], &[255, 0, 0, 0, 0, 255]);

        // 1x1 32bpp BI_RGB with zero alpha should become opaque white (255,255,255,255).
        let mut dib32 = Vec::new();
        dib32.extend_from_slice(&40u32.to_le_bytes());
        dib32.extend_from_slice(&1i32.to_le_bytes());
        dib32.extend_from_slice(&(-1i32).to_le_bytes()); // top-down
        dib32.extend_from_slice(&1u16.to_le_bytes());
        dib32.extend_from_slice(&32u16.to_le_bytes());
        dib32.extend_from_slice(&0u32.to_le_bytes());
        dib32.extend_from_slice(&[0u8; 20]);
        dib32.extend_from_slice(&[255, 255, 255, 0]);

        let png32 = decode_dib_to_png(&dib32).expect("32bpp DIB should decode to PNG");
        let decoder = png::Decoder::new(std::io::Cursor::new(&png32));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(&buf[..info.buffer_size()], &[255, 255, 255, 255]);
    }
}
