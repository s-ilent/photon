//! ICO/cursor directory parser (texture-sidebar design).
//!
//! The `image` crate decodes only one entry per file (the "best" one, see
//! [`best_entry_index`]) and exposes no page iteration, so the sidebar parses
//! the directory itself. Everything here is bounds-checked: a malformed file
//! yields an empty directory or a decode error, never a panic.

/// One directory entry. `width`/`height` are the real pixel sizes (a stored
/// `0` byte means 256).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IcoEntry {
    pub width: u32,
    pub height: u32,
    /// Bits per pixel, or the cursor's vertical hotspot coordinate.
    pub bpp: u16,
    /// Byte length of the image data in the file.
    pub length: u32,
    /// Byte offset of the image data in the file.
    pub offset: u32,
}

const DIR_SIZE: usize = 6;
const ENTRY_SIZE: usize = 16;

/// Parse the directory of an ICO (`type` 1) or CUR (`type` 2) file. Truncated,
/// oversized or inconsistent files yield `None`.
pub(crate) fn parse_directory(bytes: &[u8]) -> Option<Vec<IcoEntry>> {
    if bytes.len() < DIR_SIZE {
        return None;
    }
    let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
    let kind = u16::from_le_bytes([bytes[2], bytes[3]]);
    if reserved != 0 || (kind != 1 && kind != 2) {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    // A count that cannot fit its directory in the file is malformed.
    if count == 0 || DIR_SIZE + count * ENTRY_SIZE > bytes.len() {
        return None;
    }
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let e = &bytes[DIR_SIZE + i * ENTRY_SIZE..DIR_SIZE + (i + 1) * ENTRY_SIZE];
        entries.push(IcoEntry {
            width: entry_dimension(e[0]),
            height: entry_dimension(e[1]),
            bpp: u16::from_le_bytes([e[6], e[7]]),
            length: u32::from_le_bytes([e[8], e[9], e[10], e[11]]),
            offset: u32::from_le_bytes([e[12], e[13], e[14], e[15]]),
        });
    }
    // Entries must reference data inside the file. An entry is useless
    // otherwise, so a single bad one fails the whole parse.
    let len = bytes.len() as u64;
    for e in &entries {
        if e.length == 0 || u64::from(e.offset) + u64::from(e.length) > len {
            return None;
        }
    }
    Some(entries)
}

/// A stored `0` dimension byte means 256.
fn entry_dimension(byte: u8) -> u32 {
    if byte == 0 {
        256
    } else {
        u32::from(byte)
    }
}

/// The entry `image`'s own [`image::codecs::ico::IcoDecoder`] displays by
/// default: the last one with the maximal `(bits per pixel, area)` score.
/// Mirrors that decoder's selection so the sidebar highlights the page the
/// canvas actually shows before any card is clicked.
pub(crate) fn best_entry_index(entries: &[IcoEntry]) -> Option<usize> {
    let mut best = entries.len().checked_sub(1)?;
    let score = |e: &IcoEntry| (e.bpp, e.width * e.height);
    let mut best_score = score(&entries[best]);
    for (i, entry) in entries[..best].iter().enumerate() {
        if score(entry) > best_score {
            best = i;
            best_score = score(entry);
        }
    }
    Some(best)
}

/// Decode page `index` of an ICO/cursor file to RGBA8. The entry is decoded by
/// rebuilding a one-entry ICO from the file bytes and handing it to the
/// `image` crate, which handles both embedded PNG and BMP-with-AND-mask
/// payloads (including their quirks) correctly.
pub(crate) fn decode_page(bytes: &[u8], index: usize) -> Result<(Vec<u8>, u32, u32), String> {
    let entries = parse_directory(bytes).ok_or("not a readable ICO file")?;
    let entry = entries.get(index).ok_or_else(|| {
        format!(
            "page {} not found (file has {} page(s))",
            index,
            entries.len()
        )
    })?;
    let single = one_entry_ico(bytes, entry.offset as usize, *entry, kind_of(bytes))?;
    let img = image::load_from_memory_with_format(&single, image::ImageFormat::Ico)
        .map_err(|e| format!("Failed to decode ICO page {index}: {e}"))?;
    Ok((img.to_rgba8().into_raw(), img.width(), img.height()))
}

fn kind_of(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[2], bytes[3]])
}

/// Rebuild a minimal one-entry ICO (`data` region copied verbatim) so the
/// `image` crate decodes exactly this entry.
fn one_entry_ico(
    bytes: &[u8],
    offset: usize,
    entry: IcoEntry,
    kind: u16,
) -> Result<Vec<u8>, String> {
    let start = offset;
    let end = start + entry.length as usize;
    if end > bytes.len() {
        return Err("ICO entry data out of bounds".to_string());
    }
    let mut out = Vec::with_capacity(DIR_SIZE + ENTRY_SIZE + entry.length as usize);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    // The entry's own offset field is replaced by the rebuilt layout's.
    let mut rebuilt = [0u8; ENTRY_SIZE];
    rebuilt[0] = if entry.width == 256 { 0 } else { entry.width as u8 };
    rebuilt[1] = if entry.height == 256 { 0 } else { entry.height as u8 };
    rebuilt[6..8].copy_from_slice(&entry.bpp.to_le_bytes());
    rebuilt[8..12].copy_from_slice(&entry.length.to_le_bytes());
    rebuilt[12..16].copy_from_slice(&((DIR_SIZE + ENTRY_SIZE) as u32).to_le_bytes());
    out.extend_from_slice(&rebuilt);
    out.extend_from_slice(&bytes[start..end]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build an ICO file in memory: directory + entries + raw payloads.
    fn build_ico(kind: u16, payloads: &[(&[u8], u8, u8, u16)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&(payloads.len() as u16).to_le_bytes());
        let mut offset = DIR_SIZE + payloads.len() * ENTRY_SIZE;
        for (payload, w, h, bpp) in payloads {
            out.push(*w);
            out.push(*h);
            out.push(0); // colour count
            out.push(0); // reserved
            out.extend_from_slice(&1u16.to_le_bytes()); // planes
            out.extend_from_slice(&bpp.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += payload.len();
        }
        for (payload, ..) in payloads {
            out.extend_from_slice(payload);
        }
        out
    }

    /// A real (tiny) PNG payload encoded through the image crate.
    fn png_payload(color: [u8; 4], w: u32, h: u32) -> Vec<u8> {
        use image::{ExtendedColorType, ImageEncoder};
        let pixels: Vec<u8> = std::iter::repeat(color)
            .take((w * h) as usize)
            .flatten()
            .collect();
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(&pixels, w, h, ExtendedColorType::Rgba8)
            .expect("encode png");
        out
    }

    #[test]
    fn parses_a_directory_with_dimensions_and_offsets() {
        let a = png_payload([255, 0, 0, 255], 4, 4);
        let b = png_payload([0, 255, 0, 255], 8, 2);
        let bytes = build_ico(1, &[(&a, 4, 4, 32), (&b, 8, 2, 32)]);
        let entries = parse_directory(&bytes).expect("parses");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].width, 4);
        assert_eq!(entries[0].height, 4);
        assert_eq!(entries[1].width, 8);
        assert_eq!(entries[1].height, 2);
        // First entry's data starts right after the directory.
        assert_eq!(
            entries[0].offset as usize,
            DIR_SIZE + 2 * ENTRY_SIZE
        );
        assert_eq!(entries[0].length as usize, a.len());
        assert_eq!(entries[0].bpp, 32);
    }

    #[test]
    fn zero_dimension_byte_means_256() {
        let payload = png_payload([0, 0, 255, 255], 256, 256);
        let bytes = build_ico(1, &[(&payload, 0, 0, 32)]);
        let entries = parse_directory(&bytes).expect("parses");
        assert_eq!((entries[0].width, entries[0].height), (256, 256));
    }

    #[test]
    fn cursor_type_parses() {
        let payload = png_payload([1, 2, 3, 255], 4, 4);
        let bytes = build_ico(2, &[(&payload, 4, 4, 32)]);
        assert!(parse_directory(&bytes).is_some());
        // And an unknown type does not.
        assert!(parse_directory(&build_ico(7, &[(&payload, 4, 4, 32)])).is_none());
    }

    #[test]
    fn truncated_files_are_rejected() {
        let payload = png_payload([1, 2, 3, 255], 4, 4);
        let bytes = build_ico(1, &[(&payload, 4, 4, 32)]);
        // Header alone is not enough.
        assert!(parse_directory(&bytes[..4]).is_none());
        // Zero entries.
        assert!(parse_directory(&build_ico(1, &[])).is_none());
        // Entry promises more data than the file holds: patch the length up.
        let mut evil = bytes.clone();
        evil[14] = 0xff; // first entry's length low byte
        assert!(parse_directory(&evil).is_none());
        // Offset past the file end: patch the offset field.
        let mut evil = bytes.clone();
        let off_pos = DIR_SIZE + ENTRY_SIZE - 4;
        evil[off_pos..off_pos + 4].copy_from_slice(&(bytes.len() as u32 + 1).to_le_bytes());
        assert!(parse_directory(&evil).is_none());
        // Reserved word must be zero.
        let mut evil = bytes.clone();
        evil[0] = 1;
        assert!(parse_directory(&evil).is_none());
    }

    #[test]
    fn best_entry_mirrors_the_image_crate_selection() {
        let small = png_payload([1, 0, 0, 255], 8, 8);
        let large = png_payload([0, 1, 0, 255], 32, 32);
        let bytes = build_ico(1, &[(&small, 8, 8, 32), (&large, 32, 32, 32)]);
        let entries = parse_directory(&bytes).expect("parses");
        assert_eq!(best_entry_index(&entries), Some(1), "largest wins");

        // Highest colour depth wins over size.
        let bytes = build_ico(1, &[(&large, 32, 32, 8), (&small, 8, 8, 32)]);
        let entries = parse_directory(&bytes).expect("parses");
        assert_eq!(best_entry_index(&entries), Some(1), "depth beats size");

        // Ties keep the later entry (image's `pop`-based loop).
        let bytes = build_ico(1, &[(&small, 8, 8, 32), (&small, 8, 8, 32)]);
        let entries = parse_directory(&bytes).expect("parses");
        assert_eq!(best_entry_index(&entries), Some(1));
        assert!(best_entry_index(&[]).is_none());

        // Cross-check against the real decoder on a two-entry file.
        let bytes = build_ico(1, &[(&small, 8, 8, 32), (&large, 32, 32, 32)]);
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Ico)
            .expect("decode ico");
        assert_eq!((img.width(), img.height()), (32, 32));
    }

    #[test]
    fn decode_page_decodes_each_png_page() {
        let red = png_payload([255, 0, 0, 255], 4, 4);
        let green = png_payload([0, 255, 0, 255], 2, 2);
        let bytes = build_ico(1, &[(&red, 4, 4, 32), (&green, 2, 2, 32)]);
        let (rgba, w, h) = decode_page(&bytes, 0).expect("page 0");
        assert_eq!((w, h), (4, 4));
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
        let (rgba, w, h) = decode_page(&bytes, 1).expect("page 1");
        assert_eq!((w, h), (2, 2));
        assert_eq!(&rgba[..4], &[0, 255, 0, 255]);
        assert!(decode_page(&bytes, 2).is_err());
        assert!(decode_page(b"nope", 0).is_err());
    }
}
