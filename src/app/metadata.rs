//! Save-time metadata preservation (Roadmap §9).
//!
//! The `image` crate's encoders write no metadata. The saver and the batch
//! engine probe the source file's headers, then splice the raw Exif/XMP/IPTC/
//! ICC blocks into the encoded bytes here.
//!
//! Capability matrix (the containers the encoders produce):
//!
//! | target | Exif | XMP | IPTC | ICC |
//! | --- | --- | --- | --- | --- |
//! | JPEG | APP1 | APP1 | APP13 | APP2, chunked |
//! | PNG | `eXIf` | `iTXt` | — | `iCCP` |
//! | WebP / TIFF / GIF / BMP / TGA / PNM | — | — | — | — |
//!
//! Injection is best-effort: a block that does not fit is dropped with a
//! warning, and the pixels still save. A format that cannot carry metadata is
//! a no-op with one debug log.

use std::io::Write;

use ::image::ImageFormat;

/// JPEG APP1 Exif payload marker.
const EXIF_HEADER: &[u8] = b"Exif\0\0";
/// JPEG APP1 XMP payload marker.
const XMP_HEADER: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
/// JPEG APP2 ICC payload marker; the sequence and count bytes follow it.
const ICC_HEADER: &[u8] = b"ICC_PROFILE\0";
/// JPEG APP13 payload marker; the IPTC resource blocks follow it.
const PHOTOSHOP_HEADER: &[u8] = b"Photoshop 3.0\0";

/// A JPEG segment payload limit: the 16-bit length includes its own 2 bytes.
const JPEG_PAYLOAD_MAX: usize = 65_533;
/// ICC profile bytes per APP2 segment (payload minus header, sequence, count).
const ICC_CHUNK_MAX: usize = JPEG_PAYLOAD_MAX - ICC_HEADER.len() - 2;
/// The sequence and count fields are one byte each.
const ICC_MAX_CHUNKS: usize = 255;

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const PNG_XMP_KEYWORD: &[u8] = b"XML:com.adobe.xmp";
const PNG_ICC_NAME: &[u8] = b"ICC profile";

/// Raw metadata blocks lifted from a source file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MetadataBlocks {
    /// Raw Exif block: TIFF structure, without the JPEG `Exif\0\0` marker.
    pub exif: Option<Vec<u8>>,
    /// XMP packet (UTF-8).
    pub xmp: Option<Vec<u8>>,
    /// IPTC-NAA resource blocks: the APP13 bytes after `Photoshop 3.0\0`, as
    /// the probe reports them.
    pub iptc: Option<Vec<u8>>,
    /// ICC colour profile, decompressed.
    pub icc: Option<Vec<u8>>,
}

impl MetadataBlocks {
    /// True when no block carries bytes. Empty blocks are not written.
    pub(crate) fn is_empty(&self) -> bool {
        !has_bytes(&self.exif)
            && !has_bytes(&self.xmp)
            && !has_bytes(&self.iptc)
            && !has_bytes(&self.icc)
    }
}

fn has_bytes(block: &Option<Vec<u8>>) -> bool {
    block.as_ref().is_some_and(|bytes| !bytes.is_empty())
}

fn block(block: &Option<Vec<u8>>) -> Option<&[u8]> {
    block.as_deref().filter(|bytes| !bytes.is_empty())
}

/// Splice `blocks` into `encoded` for `format`. Best-effort; never fails.
pub(crate) fn inject(encoded: &mut Vec<u8>, format: ImageFormat, blocks: &MetadataBlocks) {
    if blocks.is_empty() {
        return;
    }
    match format {
        ImageFormat::Jpeg => inject_jpeg(encoded, blocks),
        ImageFormat::Png => inject_png(encoded, blocks),
        other => {
            log::debug!("Metadata: {other:?} cannot carry Exif/XMP/IPTC/ICC; saving pixels only")
        }
    }
}

// ---------------------------------------------------------------------------
// JPEG: APP1 Exif, APP1 XMP, APP13 IPTC, APP2 ICC.
// ---------------------------------------------------------------------------

/// Segments the encoder already wrote; never duplicate one.
#[derive(Default)]
struct JpegExisting {
    exif: bool,
    xmp: bool,
    iptc: bool,
    icc: bool,
}

fn inject_jpeg(encoded: &mut Vec<u8>, blocks: &MetadataBlocks) {
    if !encoded.starts_with(&[0xFF, 0xD8]) {
        log::warn!("Metadata: encoded JPEG has no SOI; not injecting");
        return;
    }
    let existing = jpeg_existing(encoded);
    let mut segments = Vec::new();

    if let Some(exif) = block(&blocks.exif) {
        if existing.exif {
            log::debug!("Metadata: encoded JPEG already has Exif; not injecting");
        } else if !push_segment(&mut segments, 0xE1, &with_header(EXIF_HEADER, exif)) {
            log::warn!("Metadata: Exif block exceeds one APP1 segment; dropped");
        }
    }
    if let Some(xmp) = block(&blocks.xmp) {
        if existing.xmp {
            log::debug!("Metadata: encoded JPEG already has XMP; not injecting");
        } else if !push_segment(&mut segments, 0xE1, &with_header(XMP_HEADER, xmp)) {
            log::warn!("Metadata: XMP packet exceeds one APP1 segment; dropped");
        }
    }
    if let Some(iptc) = block(&blocks.iptc) {
        if existing.iptc {
            log::debug!("Metadata: encoded JPEG already has IPTC; not injecting");
        } else if !push_segment(&mut segments, 0xED, &with_header(PHOTOSHOP_HEADER, iptc)) {
            log::warn!("Metadata: IPTC block exceeds one APP13 segment; dropped");
        }
    }
    if let Some(icc) = block(&blocks.icc) {
        if existing.icc {
            log::debug!("Metadata: encoded JPEG already has an ICC profile; not injecting");
        } else {
            push_icc_segments(&mut segments, icc);
        }
    }

    if !segments.is_empty() {
        encoded.splice(2..2, segments);
    }
}

fn with_header(header: &[u8], data: &[u8]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(header.len() + data.len());
    payload.extend_from_slice(header);
    payload.extend_from_slice(data);
    payload
}

/// Append one JPEG segment. False when the payload exceeds the 16-bit length.
fn push_segment(out: &mut Vec<u8>, marker: u8, payload: &[u8]) -> bool {
    if payload.len() > JPEG_PAYLOAD_MAX {
        return false;
    }
    out.push(0xFF);
    out.push(marker);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(payload);
    true
}

/// Append the ICC profile as APP2 chunks: `ICC_PROFILE\0`, 1-based sequence,
/// total count, then at most [`ICC_CHUNK_MAX`] profile bytes.
fn push_icc_segments(out: &mut Vec<u8>, icc: &[u8]) {
    let chunks = icc.len().div_ceil(ICC_CHUNK_MAX);
    if chunks > ICC_MAX_CHUNKS {
        log::warn!(
            "Metadata: ICC profile needs {chunks} APP2 segments (max {ICC_MAX_CHUNKS}); dropped"
        );
        return;
    }
    for (index, chunk) in icc.chunks(ICC_CHUNK_MAX).enumerate() {
        let mut payload = Vec::with_capacity(ICC_HEADER.len() + 2 + chunk.len());
        payload.extend_from_slice(ICC_HEADER);
        payload.push((index + 1) as u8);
        payload.push(chunks as u8);
        payload.extend_from_slice(chunk);
        // The chunk size is bounded, so the segment always fits.
        let _ = push_segment(out, 0xE2, &payload);
    }
}

/// Scan the JPEG header segments for the markers this module would add.
fn jpeg_existing(bytes: &[u8]) -> JpegExisting {
    let mut found = JpegExisting::default();
    let mut pos = 2;
    while pos + 1 < bytes.len() {
        if bytes[pos] != 0xFF {
            break;
        }
        // Skip fill bytes; `start` is the segment's marker prefix.
        let mut id_at = pos + 1;
        while bytes.get(id_at) == Some(&0xFF) {
            id_at += 1;
        }
        let Some(&marker) = bytes.get(id_at) else {
            break;
        };
        let start = id_at - 1;
        match marker {
            // Standalone markers carry no length.
            0x01 | 0xD0..=0xD7 => {
                pos = id_at + 1;
                continue;
            }
            // End of image / start of scan: header segments are over.
            0xD9 | 0xDA => break,
            _ => {}
        }
        if start + 4 > bytes.len() {
            break;
        }
        let length = u16::from_be_bytes([bytes[start + 2], bytes[start + 3]]) as usize;
        if length < 2 {
            break;
        }
        let end = start + 2 + length;
        if end > bytes.len() {
            break;
        }
        let payload = &bytes[start + 4..end];
        match marker {
            0xE1 if payload.starts_with(EXIF_HEADER) => found.exif = true,
            0xE1 if payload.starts_with(XMP_HEADER) => found.xmp = true,
            0xED if payload.starts_with(PHOTOSHOP_HEADER) => found.iptc = true,
            0xE2 if payload.starts_with(ICC_HEADER) => found.icc = true,
            _ => {}
        }
        pos = end;
    }
    found
}

// ---------------------------------------------------------------------------
// PNG: eXIf, iTXt (XML:com.adobe.xmp), iCCP; inserted before the first IDAT.
// ---------------------------------------------------------------------------

#[derive(Default)]
struct PngExisting {
    exif: bool,
    xmp: bool,
    icc: bool,
    first_idat: Option<usize>,
}

fn inject_png(encoded: &mut Vec<u8>, blocks: &MetadataBlocks) {
    if !encoded.starts_with(PNG_SIGNATURE) {
        log::warn!("Metadata: encoded PNG has no signature; not injecting");
        return;
    }
    let existing = png_existing(encoded);
    let Some(idat) = existing.first_idat else {
        log::warn!("Metadata: encoded PNG has no IDAT; not injecting");
        return;
    };

    let mut chunks = Vec::new();
    if let Some(exif) = block(&blocks.exif) {
        if existing.exif {
            log::debug!("Metadata: encoded PNG already has eXIf; not injecting");
        } else {
            chunks.extend(png_chunk(b"eXIf", exif));
        }
    }
    if let Some(xmp) = block(&blocks.xmp) {
        if existing.xmp {
            log::debug!("Metadata: encoded PNG already has XMP; not injecting");
        } else {
            chunks.extend(png_chunk(b"iTXt", &png_xmp_text(xmp)));
        }
    }
    if let Some(icc) = block(&blocks.icc) {
        if existing.icc {
            log::debug!("Metadata: encoded PNG already has an ICC profile; not injecting");
        } else {
            chunks.extend(png_chunk(b"iCCP", &png_iccp(icc)));
        }
    }

    if !chunks.is_empty() {
        encoded.splice(idat..idat, chunks);
    }
}

/// The iTXt payload for XMP: keyword, uncompressed UTF-8 text, empty language
/// and translated-keyword fields.
fn png_xmp_text(xmp: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(PNG_XMP_KEYWORD.len() + 5 + xmp.len());
    data.extend_from_slice(PNG_XMP_KEYWORD);
    data.push(0); // keyword terminator
    data.push(0); // compression flag: uncompressed
    data.push(0); // compression method
    data.push(0); // empty language tag
    data.push(0); // empty translated keyword
    data.extend_from_slice(xmp);
    data
}

/// The iCCP payload: profile name, compression method 0, zlib-compressed
/// profile.
fn png_iccp(icc: &[u8]) -> Vec<u8> {
    let compressed = zlib_compress(icc);
    let mut data = Vec::with_capacity(PNG_ICC_NAME.len() + 2 + compressed.len());
    data.extend_from_slice(PNG_ICC_NAME);
    data.push(0); // name terminator
    data.push(0); // compression method: deflate
    data.extend_from_slice(&compressed);
    data
}

fn zlib_compress(data: &[u8]) -> Vec<u8> {
    use flate2::write::ZlibEncoder;
    use flate2::Compression;

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    // Writing into a Vec cannot fail.
    encoder.write_all(data).expect("zlib into Vec");
    encoder.finish().expect("zlib into Vec")
}

/// One PNG chunk: length, type, data, CRC32 over type + data.
fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = Vec::with_capacity(12 + data.len());
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    let crc = crc32(&chunk[4..]);
    chunk.extend_from_slice(&crc.to_be_bytes());
    chunk
}

/// CRC-32 (IEEE 802.3), as PNG chunks use.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn png_existing(bytes: &[u8]) -> PngExisting {
    let mut found = PngExisting::default();
    let mut pos = PNG_SIGNATURE.len();
    while pos + 8 <= bytes.len() {
        let length =
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(length) else {
            break;
        };
        if data_end + 4 > bytes.len() {
            break;
        }
        match kind {
            b"IDAT" => {
                found.first_idat.get_or_insert(pos);
            }
            b"IEND" => break,
            b"eXIf" => found.exif = true,
            b"iCCP" => found.icc = true,
            b"iTXt" => {
                let data = &bytes[data_start..data_end];
                let keyword = data.split(|&b| b == 0).next().unwrap_or(&[]);
                if keyword == PNG_XMP_KEYWORD {
                    found.xmp = true;
                }
            }
            _ => {}
        }
        pos = data_end + 4;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::image_info::probe;
    use crate::app::saver::encode_to_path;

    fn exif_block() -> Vec<u8> {
        let mut block = Vec::new();
        block.extend_from_slice(b"II\x2a\x00"); // little-endian TIFF magic
        block.extend_from_slice(&8u32.to_le_bytes()); // IFD offset
        block.extend_from_slice(&0u16.to_le_bytes()); // no entries
        block.extend_from_slice(&0u32.to_le_bytes()); // no next IFD
        block
    }

    /// One Photoshop image-resource block (resource id 0x0404 = IPTC-NAA).
    fn iptc_block(caption: &[u8]) -> Vec<u8> {
        let mut block = Vec::new();
        block.extend_from_slice(b"8BIM");
        block.extend_from_slice(&0x0404u16.to_be_bytes());
        block.extend_from_slice(&[0, 0]); // empty Pascal name
        block.extend_from_slice(&(caption.len() as u32).to_be_bytes());
        block.extend_from_slice(caption);
        if caption.len() % 2 == 1 {
            block.push(0);
        }
        block
    }

    fn plain_jpeg() -> Vec<u8> {
        use ::image::codecs::jpeg::JpegEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};
        let mut bytes = Vec::new();
        JpegEncoder::new(&mut bytes)
            .write_image(&[10, 20, 30], 1, 1, ExtendedColorType::Rgb8)
            .expect("encode jpeg");
        bytes
    }

    fn plain_png() -> Vec<u8> {
        use ::image::codecs::png::PngEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes)
            .write_image(&[1, 2, 3, 255], 1, 1, ExtendedColorType::Rgba8)
            .expect("encode png");
        bytes
    }

    fn fixture_blocks() -> MetadataBlocks {
        MetadataBlocks {
            exif: Some(exif_block()),
            xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>".to_vec()),
            iptc: Some(iptc_block(b"a test caption")),
            icc: Some(vec![0x00, 0x02, 0x10, 0x20, 0x30, 0x40]),
        }
    }

    fn rgba() -> Vec<u8> {
        [200u8, 100, 50, 255].repeat(4)
    }

    #[test]
    fn crc32_matches_the_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn jpeg_segments_have_exact_lengths_and_headers() {
        let mut bytes = plain_jpeg();
        let blocks = fixture_blocks();
        inject(&mut bytes, ImageFormat::Jpeg, &blocks);

        let segments = jpeg_segments(&bytes);
        let app1: Vec<&JpegSegment> = segments.iter().filter(|s| s.marker == 0xE1).collect();
        assert_eq!(app1.len(), 2, "Exif and XMP");
        assert!(app1[0].payload.starts_with(EXIF_HEADER));
        assert_eq!(
            &app1[0].payload[EXIF_HEADER.len()..],
            blocks.exif.as_deref().unwrap()
        );
        assert!(app1[1].payload.starts_with(XMP_HEADER));
        assert_eq!(
            &app1[1].payload[XMP_HEADER.len()..],
            blocks.xmp.as_deref().unwrap()
        );

        let app13 = segments.iter().find(|s| s.marker == 0xED).expect("APP13");
        assert!(app13.payload.starts_with(PHOTOSHOP_HEADER));
        assert_eq!(
            &app13.payload[PHOTOSHOP_HEADER.len()..],
            blocks.iptc.as_deref().unwrap()
        );

        let app2: Vec<&JpegSegment> = segments.iter().filter(|s| s.marker == 0xE2).collect();
        assert_eq!(app2.len(), 1, "the fixture profile fits one segment");
        let icc = &app2[0].payload;
        assert!(icc.starts_with(ICC_HEADER));
        assert_eq!(icc[ICC_HEADER.len()], 1, "sequence");
        assert_eq!(icc[ICC_HEADER.len() + 1], 1, "count");
        assert_eq!(&icc[ICC_HEADER.len() + 2..], blocks.icc.as_deref().unwrap());

        for segment in &segments {
            assert_eq!(
                segment.payload.len(),
                segment.length - 2,
                "length counts its own two bytes"
            );
        }
    }

    #[test]
    fn icc_profile_chunks_at_65519_bytes() {
        let profile: Vec<u8> = (0..ICC_CHUNK_MAX * 2 + 5).map(|i| i as u8).collect();
        let mut bytes = plain_jpeg();
        inject(
            &mut bytes,
            ImageFormat::Jpeg,
            &MetadataBlocks {
                icc: Some(profile.clone()),
                ..Default::default()
            },
        );

        let segments: Vec<JpegSegment> = jpeg_segments(&bytes)
            .into_iter()
            .filter(|s| s.marker == 0xE2)
            .collect();
        assert_eq!(segments.len(), 3);
        let mut reassembled = Vec::new();
        for (index, segment) in segments.iter().enumerate() {
            let payload = &segment.payload;
            assert!(payload.starts_with(ICC_HEADER));
            assert_eq!(payload[ICC_HEADER.len()], (index + 1) as u8);
            assert_eq!(payload[ICC_HEADER.len() + 1], 3);
            assert!(payload.len() <= JPEG_PAYLOAD_MAX);
            let chunk = &payload[ICC_HEADER.len() + 2..];
            assert!(chunk.len() <= ICC_CHUNK_MAX);
            reassembled.extend_from_slice(chunk);
        }
        assert_eq!(reassembled, profile);
        assert!(::image::load_from_memory(&bytes).is_ok(), "still decodable");
    }

    #[test]
    fn oversized_exif_is_dropped_without_corruption() {
        let mut bytes = plain_jpeg();
        inject(
            &mut bytes,
            ImageFormat::Jpeg,
            &MetadataBlocks {
                exif: Some(vec![0; JPEG_PAYLOAD_MAX]),
                ..Default::default()
            },
        );
        assert!(jpeg_segments(&bytes).iter().all(|s| s.marker != 0xE1));
        assert!(::image::load_from_memory(&bytes).is_ok(), "still decodable");
    }

    #[test]
    fn jpeg_existing_segments_are_not_duplicated() {
        let mut bytes = plain_jpeg();
        let blocks = fixture_blocks();
        inject(&mut bytes, ImageFormat::Jpeg, &blocks);
        let count = jpeg_segments(&bytes).len();
        inject(&mut bytes, ImageFormat::Jpeg, &blocks);
        assert_eq!(
            jpeg_segments(&bytes).len(),
            count,
            "second inject is a no-op"
        );
    }

    #[test]
    fn png_chunks_have_valid_crc_and_sit_before_idat() {
        let mut bytes = plain_png();
        let blocks = fixture_blocks();
        inject(&mut bytes, ImageFormat::Png, &blocks);

        let chunks = png_chunks(&bytes);
        let idat = chunks.iter().position(|c| c.kind == *b"IDAT").unwrap();
        for (index, chunk) in chunks.iter().enumerate() {
            assert_eq!(crc32(&bytes[chunk.crc_range.clone()]), chunk.crc);
            if chunk.kind == *b"eXIf" || chunk.kind == *b"iTXt" || chunk.kind == *b"iCCP" {
                assert!(index < idat, "metadata precedes IDAT");
            }
        }

        let exif = chunks.iter().find(|c| c.kind == *b"eXIf").expect("eXIf");
        assert_eq!(exif.data(&bytes), blocks.exif.as_deref().unwrap());

        let xmp = chunks.iter().find(|c| c.kind == *b"iTXt").expect("iTXt");
        let data = xmp.data(&bytes);
        assert!(data.starts_with(PNG_XMP_KEYWORD));
        let text_start = PNG_XMP_KEYWORD.len() + 5; // terminator, flag, method, two empty fields
        assert_eq!(&data[text_start..], blocks.xmp.as_deref().unwrap());

        let iccp = chunks.iter().find(|c| c.kind == *b"iCCP").expect("iCCP");
        let data = iccp.data(&bytes);
        assert!(data.starts_with(PNG_ICC_NAME));
        assert_eq!(data[PNG_ICC_NAME.len()], 0, "name terminator");
        assert_eq!(data[PNG_ICC_NAME.len() + 1], 0, "deflate");
        let profile = zlib_decompress_for_test(&data[PNG_ICC_NAME.len() + 2..]);
        assert_eq!(profile, blocks.icc.as_deref().unwrap());
        assert!(::image::load_from_memory(&bytes).is_ok(), "still decodable");
    }

    #[test]
    fn png_existing_chunks_are_not_duplicated() {
        let mut bytes = plain_png();
        let blocks = fixture_blocks();
        inject(&mut bytes, ImageFormat::Png, &blocks);
        let count = png_chunks(&bytes).len();
        inject(&mut bytes, ImageFormat::Png, &blocks);
        assert_eq!(png_chunks(&bytes).len(), count, "second inject is a no-op");
        assert_eq!(
            png_chunks(&bytes)
                .iter()
                .filter(|c| c.kind == *b"iCCP")
                .count(),
            1
        );
    }

    #[test]
    fn unsupported_containers_are_left_byte_identical() {
        let mut bytes = b"not an image".to_vec();
        let before = bytes.clone();
        inject(&mut bytes, ImageFormat::WebP, &fixture_blocks());
        assert_eq!(bytes, before);
    }

    #[test]
    fn saver_round_trips_jpeg_metadata() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("source.jpg");
        let mut source_bytes = plain_jpeg();
        inject(&mut source_bytes, ImageFormat::Jpeg, &fixture_blocks());
        std::fs::write(&source, &source_bytes).expect("write source");

        let blocks = crate::app::image_info::read_blocks(&source).expect("fixture blocks");
        assert!(!blocks.is_empty());

        let target = dir.path().join("target.jpg");
        encode_to_path(&target, &rgba(), 2, 2, Some(&blocks)).expect("save");
        let saved = probe(&target).expect("probe saved");
        assert_eq!(saved.metadata.exif, blocks.exif);
        assert_eq!(saved.metadata.xmp, blocks.xmp);
        assert_eq!(saved.metadata.iptc, blocks.iptc);
        assert_eq!(saved.metadata.icc, blocks.icc);
        let decoded = ::image::open(&target).expect("saved jpeg decodes");
        assert_eq!((decoded.width(), decoded.height()), (2, 2));

        // Preservation off: pixels only.
        let plain = dir.path().join("plain.jpg");
        encode_to_path(&plain, &rgba(), 2, 2, None).expect("save plain");
        assert!(probe(&plain).expect("probe plain").metadata.is_empty());
    }

    #[test]
    fn saver_round_trips_png_metadata() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("source.png");
        let mut source_bytes = plain_png();
        let blocks = MetadataBlocks {
            iptc: None, // PNG carries no IPTC here
            ..fixture_blocks()
        };
        inject(&mut source_bytes, ImageFormat::Png, &blocks);
        std::fs::write(&source, &source_bytes).expect("write source");

        let blocks = crate::app::image_info::read_blocks(&source).expect("fixture blocks");
        assert!(!blocks.is_empty());
        assert!(blocks.iptc.is_none());

        let target = dir.path().join("target.png");
        encode_to_path(&target, &rgba(), 2, 2, Some(&blocks)).expect("save");
        let saved = probe(&target).expect("probe saved");
        assert_eq!(saved.metadata.exif, blocks.exif);
        assert_eq!(saved.metadata.xmp, blocks.xmp);
        assert_eq!(saved.metadata.icc, blocks.icc);
        let decoded = ::image::open(&target).expect("saved png decodes");
        assert_eq!((decoded.width(), decoded.height()), (2, 2));

        let plain = dir.path().join("plain.png");
        encode_to_path(&plain, &rgba(), 2, 2, None).expect("save plain");
        assert!(probe(&plain).expect("probe plain").metadata.is_empty());
    }

    #[test]
    fn source_without_metadata_injects_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("plain.jpg");
        std::fs::write(&source, plain_jpeg()).expect("write");
        assert!(crate::app::image_info::read_blocks(&source).is_none());

        let target = dir.path().join("target.jpg");
        encode_to_path(&target, &rgba(), 2, 2, None).expect("save");
        assert!(probe(&target).expect("probe").metadata.is_empty());
    }

    // -- test-side container parsing -------------------------------------

    struct JpegSegment {
        marker: u8,
        length: usize,
        payload: Vec<u8>,
    }

    fn jpeg_segments(bytes: &[u8]) -> Vec<JpegSegment> {
        let mut segments = Vec::new();
        let mut pos = 2;
        while pos + 4 <= bytes.len() {
            assert_eq!(bytes[pos], 0xFF);
            let marker = bytes[pos + 1];
            if marker == 0xDA {
                break;
            }
            let length = u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]) as usize;
            let end = pos + 2 + length;
            assert!(end <= bytes.len(), "segment length exceeds the file");
            segments.push(JpegSegment {
                marker,
                length,
                payload: bytes[pos + 4..end].to_vec(),
            });
            pos = end;
        }
        segments
    }

    struct PngChunk {
        kind: [u8; 4],
        data_range: std::ops::Range<usize>,
        crc_range: std::ops::Range<usize>,
        crc: u32,
    }

    impl PngChunk {
        fn data<'a>(&self, bytes: &'a [u8]) -> &'a [u8] {
            &bytes[self.data_range.clone()]
        }
    }

    fn png_chunks(bytes: &[u8]) -> Vec<PngChunk> {
        let mut chunks = Vec::new();
        let mut pos = PNG_SIGNATURE.len();
        while pos + 8 <= bytes.len() {
            let length =
                u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                    as usize;
            let kind: [u8; 4] = bytes[pos + 4..pos + 8].try_into().unwrap();
            let data_start = pos + 8;
            let data_end = data_start + length;
            let crc_end = data_end + 4;
            assert!(crc_end <= bytes.len(), "chunk length exceeds the file");
            chunks.push(PngChunk {
                kind,
                data_range: data_start..data_end,
                crc_range: pos + 4..data_end,
                crc: u32::from_be_bytes(bytes[data_end..crc_end].try_into().unwrap()),
            });
            pos = crc_end;
            if &kind == b"IEND" {
                break;
            }
        }
        chunks
    }

    /// Inflate a zlib stream for the iCCP assertion.
    fn zlib_decompress_for_test(data: &[u8]) -> Vec<u8> {
        use std::io::Read;
        let mut decoder = flate2::read::ZlibDecoder::new(data);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).expect("inflate");
        out
    }
}
