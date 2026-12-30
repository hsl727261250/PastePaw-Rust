//! External MD5-named PNG file storage, bounded-size thumbnail generation, and chunked reference
//! scanning for safe orphan cleanup.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};

use memchr::memmem;
use png::{BitDepth, ColorType, Compression, Decoder, Encoder, Transformations};

use crate::core::clip::ContentHash;
use crate::core::file_io::HistoryPaths;
use crate::core::file_sync;

const SCAN_CHUNK_SIZE: usize = 64 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
const MAX_DECODED_BYTES: usize = 256 * 1024 * 1024;

/// Maximum width or height (in pixels) for rendered history card thumbnails (2× HiDPI for 210px cards).
pub const THUMB_MAX_DIM: u32 = 420;

/// Result of resolving which image path should be handed to the UI preview element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewImage {
    /// Safe to pass directly to GPUI `img()` (either a thumbnail or an already-small original).
    Ready(PathBuf),
    /// Original exists and exceeds `THUMB_MAX_DIM`; generate `thumbs/<md5>.png` in the background.
    NeedsThumbnail,
    /// Source PNG is missing or has an invalid header.
    Unavailable,
}

/// Immediately writes `png_bytes` to `images/<md5>.png` if absent (idempotent by MD5).
pub fn write_image(paths: &HistoryPaths, hash: &ContentHash, png_bytes: &[u8]) -> io::Result<PathBuf> {
    let target = paths.image_file(hash);
    if target.exists() {
        tracing::debug!(
            hash = hash.0.get(..8).unwrap_or(&hash.0),
            bytes = png_bytes.len(),
            "image file already exists, skipping write"
        );
        return Ok(target);
    }
    file_sync::write_bytes(&target, png_bytes)?;
    tracing::debug!(
        hash = hash.0.get(..8).unwrap_or(&hash.0),
        bytes = png_bytes.len(),
        "wrote image file"
    );
    Ok(target)
}

pub fn read_image(paths: &HistoryPaths, rel_path: &str) -> io::Result<Vec<u8>> {
    let path = paths.image_path_from_rel(rel_path);
    file_sync::read_bytes(&path)?.ok_or_else(|| {
        io::Error::new(
            ErrorKind::NotFound,
            format!("image file not found: {}", path.display()),
        )
    })
}

/// Reads a PNG's `(width, height)` from its 24-byte signature + `IHDR` prefix without decoding pixels.
pub fn read_png_dimensions(path: &Path) -> io::Result<(u32, u32)> {
    let mut file = File::open(path)?;
    let mut header = [0u8; 24];
    file.read_exact(&mut header)?;
    if header[..8] != PNG_SIGNATURE || &header[8..12] != 13u32.to_be_bytes() || &header[12..16] != b"IHDR" {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("invalid PNG header: {}", path.display()),
        ));
    }
    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    if width == 0 || height == 0 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("PNG has zero dimension: {}", path.display()),
        ));
    }
    Ok((width, height))
}

/// Returns the preview image path without letting oversized originals reach GPUI `img()`.
pub fn resolve_preview_image(paths: &HistoryPaths, hash: &ContentHash) -> PreviewImage {
    let thumb = paths.thumb_file(hash);
    if thumb.is_file() {
        return PreviewImage::Ready(thumb);
    }
    let source = paths.image_file(hash);
    match read_png_dimensions(&source) {
        Ok((width, height)) if width <= THUMB_MAX_DIM && height <= THUMB_MAX_DIM => {
            PreviewImage::Ready(source)
        }
        Ok(_) => PreviewImage::NeedsThumbnail,
        Err(_) => PreviewImage::Unavailable,
    }
}

fn thumbnail_dimensions(src_w: u32, src_h: u32, max_dim: u32) -> (u32, u32) {
    if src_w <= max_dim && src_h <= max_dim {
        return (src_w, src_h);
    }
    if src_w >= src_h {
        let dst_h = ((u64::from(src_h) * u64::from(max_dim) + u64::from(src_w) / 2)
            / u64::from(src_w))
        .max(1) as u32;
        (max_dim, dst_h)
    } else {
        let dst_w = ((u64::from(src_w) * u64::from(max_dim) + u64::from(src_h) / 2)
            / u64::from(src_h))
        .max(1) as u32;
        (dst_w, max_dim)
    }
}

fn downscale_box(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
    channels: usize,
    has_alpha: bool,
) -> Vec<u8> {
    let mut dst = vec![0u8; dst_w * dst_h * channels];
    let color_channels = if has_alpha { channels - 1 } else { channels };

    for dy in 0..dst_h {
        let y0 = (dy as u64 * src_h as u64 / dst_h as u64) as usize;
        let y1 = (((dy as u64 + 1) * src_h as u64).div_ceil(dst_h as u64) as usize)
            .max(y0 + 1)
            .min(src_h);
        for dx in 0..dst_w {
            let x0 = (dx as u64 * src_w as u64 / dst_w as u64) as usize;
            let x1 = (((dx as u64 + 1) * src_w as u64).div_ceil(dst_w as u64) as usize)
                .max(x0 + 1)
                .min(src_w);

            let mut sums = [0u64; 4];
            let mut sum_a = 0u64;
            let count = ((y1 - y0) * (x1 - x0)) as u64;

            for sy in y0..y1 {
                let row_offset = sy * src_w * channels;
                for sx in x0..x1 {
                    let offset = row_offset + sx * channels;
                    if has_alpha {
                        let a = u64::from(src[offset + color_channels]);
                        sum_a += a;
                        for (c, sum) in sums.iter_mut().take(color_channels).enumerate() {
                            *sum += u64::from(src[offset + c]) * a;
                        }
                    } else {
                        for (c, sum) in sums.iter_mut().take(color_channels).enumerate() {
                            *sum += u64::from(src[offset + c]);
                        }
                    }
                }
            }

            let out_offset = (dy * dst_w + dx) * channels;
            if has_alpha {
                let avg_a = ((sum_a + count / 2) / count) as u8;
                if sum_a == 0 {
                    dst[out_offset..out_offset + channels].fill(0);
                } else {
                    for c in 0..color_channels {
                        dst[out_offset + c] = ((sums[c] + sum_a / 2) / sum_a) as u8;
                    }
                    dst[out_offset + color_channels] = avg_a;
                }
            } else {
                for c in 0..color_channels {
                    dst[out_offset + c] = ((sums[c] + count / 2) / count) as u8;
                }
            }
        }
    }

    dst
}

/// Ensures a bounded-size thumbnail exists at `thumbs/<md5>.png` for oversized source PNGs.
/// Returns the path to display (`thumbs/<md5>.png`, or `images/<md5>.png` when already small).
pub fn ensure_thumbnail(paths: &HistoryPaths, hash: &ContentHash) -> io::Result<PathBuf> {
    let thumb = paths.thumb_file(hash);
    if thumb.is_file() {
        return Ok(thumb);
    }

    let source = paths.image_file(hash);
    let (src_w, src_h) = read_png_dimensions(&source)?;
    if src_w <= THUMB_MAX_DIM && src_h <= THUMB_MAX_DIM {
        return Ok(source);
    }

    let file = File::open(&source)?;
    let mut decoder = Decoder::new(BufReader::new(file));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|err| io::Error::new(ErrorKind::InvalidData, err))?;

    let buf_size = reader
        .output_buffer_size()
        .filter(|&len| len <= MAX_DECODED_BYTES)
        .ok_or_else(|| {
            io::Error::new(
                ErrorKind::InvalidData,
                format!("PNG decoded buffer exceeds safety limit: {}", source.display()),
            )
        })?;
    let mut buf = vec![0u8; buf_size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|err| io::Error::new(ErrorKind::InvalidData, err))?;
    let pixels = &buf[..info.buffer_size()];

    if info.bit_depth != BitDepth::Eight {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("unexpected PNG bit depth {:?}", info.bit_depth),
        ));
    }

    let (channels, has_alpha) = match info.color_type {
        ColorType::Grayscale => (1usize, false),
        ColorType::GrayscaleAlpha => (2usize, true),
        ColorType::Rgb => (3usize, false),
        ColorType::Rgba => (4usize, true),
        other => {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("unsupported expanded PNG color type {other:?}"),
            ));
        }
    };

    let (dst_w, dst_h) = thumbnail_dimensions(info.width, info.height, THUMB_MAX_DIM);
    let resized = downscale_box(
        pixels,
        info.width as usize,
        info.height as usize,
        dst_w as usize,
        dst_h as usize,
        channels,
        has_alpha,
    );
    drop(buf);

    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, dst_w, dst_h);
        encoder.set_color(info.color_type);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::Fast);
        let mut writer = encoder.write_header().map_err(io::Error::other)?;
        writer.write_image_data(&resized).map_err(io::Error::other)?;
    }

    file_sync::write_bytes(&thumb, &out)?;
    tracing::debug!(
        hash = hash.0.get(..8).unwrap_or(&hash.0),
        src_w = info.width,
        src_h = info.height,
        dst_w,
        dst_h,
        bytes = out.len(),
        "generated image thumbnail"
    );
    Ok(thumb)
}

pub fn delete_image_if_exists(paths: &HistoryPaths, hash: &ContentHash) -> io::Result<()> {
    tracing::debug!(
        hash = hash.0.get(..8).unwrap_or(&hash.0),
        "removing orphan image file and thumbnail if present"
    );
    file_sync::remove_if_exists(&paths.image_file(hash))?;
    file_sync::remove_if_exists(&paths.thumb_file(hash))
}

/// Scans raw bytes of an unloaded JSONL file for `<md5>.png` references without parsing JSON.
/// Returns the subset of `candidates` found in the file.
pub fn find_referenced_hashes(
    path: &Path,
    candidates: &HashSet<ContentHash>,
) -> io::Result<HashSet<ContentHash>> {
    let mut found = HashSet::new();
    if candidates.is_empty() {
        return Ok(found);
    }

    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(found),
        Err(err) => return Err(err),
    };

    let needles: Vec<(ContentHash, String)> = candidates
        .iter()
        .map(|h| (h.clone(), h.image_filename()))
        .collect();
    let max_overlap = needles
        .iter()
        .map(|(_, s)| s.len())
        .max()
        .unwrap_or(0)
        .saturating_sub(1);

    let mut buf = vec![0u8; SCAN_CHUNK_SIZE + max_overlap];
    let mut carried = 0usize;

    loop {
        let n = file.read(&mut buf[carried..])?;
        if n == 0 {
            break;
        }
        let valid_len = carried + n;
        let window = &buf[..valid_len];

        for (hash, filename) in &needles {
            if found.contains(hash) {
                continue;
            }
            if memmem::find(window, filename.as_bytes()).is_some() {
                found.insert(hash.clone());
            }
        }

        if found.len() == candidates.len() {
            break;
        }

        if max_overlap > 0 && valid_len > max_overlap {
            buf.copy_within(valid_len - max_overlap..valid_len, 0);
            carried = max_overlap;
        } else {
            carried = valid_len;
        }
    }

    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("pastepaw-thumb-test-{}", Uuid::new_v4()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn paths(&self) -> HistoryPaths {
            HistoryPaths::from_root(&self.0)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn encode_png(width: u32, height: u32, color_type: ColorType, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = Encoder::new(&mut bytes, width, height);
            encoder.set_color(color_type);
            encoder.set_depth(BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(pixels).unwrap();
        }
        bytes
    }

    #[test]
    fn small_png_reuses_original_without_creating_thumbnail() {
        let tmp = TempDir::new();
        let paths = tmp.paths();
        let pixels = vec![120u8; 320 * 180 * 3];
        let png = encode_png(320, 180, ColorType::Rgb, &pixels);
        let hash = ContentHash::from_bytes(&png);
        write_image(&paths, &hash, &png).unwrap();

        assert_eq!(read_png_dimensions(&paths.image_file(&hash)).unwrap(), (320, 180));
        assert_eq!(
            resolve_preview_image(&paths, &hash),
            PreviewImage::Ready(paths.image_file(&hash))
        );
        assert_eq!(ensure_thumbnail(&paths, &hash).unwrap(), paths.image_file(&hash));
        assert!(!paths.thumb_file(&hash).exists());
    }

    #[test]
    fn oversized_png_generates_bounded_thumbnail_and_cleans_up_both() {
        let tmp = TempDir::new();
        let paths = tmp.paths();
        let mut pixels = Vec::with_capacity(840 * 480 * 4);
        for y in 0..480u32 {
            for x in 0..840u32 {
                let a = if (x + y) % 2 == 0 { 255 } else { 0 };
                pixels.extend_from_slice(&[200, 80, 40, a]);
            }
        }
        let png = encode_png(840, 480, ColorType::Rgba, &pixels);
        let hash = ContentHash::from_bytes(&png);
        write_image(&paths, &hash, &png).unwrap();

        assert_eq!(resolve_preview_image(&paths, &hash), PreviewImage::NeedsThumbnail);

        let thumb = ensure_thumbnail(&paths, &hash).unwrap();
        assert_eq!(thumb, paths.thumb_file(&hash));
        assert_eq!(read_png_dimensions(&thumb).unwrap(), (420, 240));
        assert_eq!(resolve_preview_image(&paths, &hash), PreviewImage::Ready(thumb.clone()));

        delete_image_if_exists(&paths, &hash).unwrap();
        assert!(!paths.image_file(&hash).exists());
        assert!(!thumb.exists());
    }
}
