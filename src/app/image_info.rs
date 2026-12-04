//! Headers-only image metadata for the Image Information window (Roadmap §9).
//!
//! [`probe`] opens the file, parses headers and metadata chunks, and never
//! decodes pixels — the window must stay cheap even on a 4×100-megapixel
//! directory. The format is detected from the bytes in parity with the decode
//! path; DDS content takes its own branch: the `image` crate's DDS decoder
//! cannot read BC4/BC5/BC7, so the header is parsed with `image_dds` instead.

use std::io::{BufReader, Read};
use std::path::Path;
use std::time::SystemTime;

use ::image::{ColorType, ExtendedColorType, ImageDecoder};

use crate::app::metadata::MetadataBlocks;

/// The physical resolution stored in a file header (PNG pHYs, JFIF density,
/// TIFF X/YResolution + ResolutionUnit, BMP pixels-per-metre).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Resolution {
    /// Pixels per [`ResolutionUnit`] along each axis.
    pub x: u32,
    pub y: u32,
    pub unit: ResolutionUnit,
}

/// The unit a header's resolution is expressed in. `Aspect` is a header that
/// defines only a pixel aspect ratio (PNG pHYs unit 0, JFIF unit 0, TIFF
/// ResolutionUnit 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolutionUnit {
    Meter,
    Centimeter,
    Inch,
    Aspect,
}

/// Read the stored resolution, sniffing the file signature. Best-effort:
/// any parse failure yields `None`, matching a file without a resolution.
/// Headers only — no pixel decode.
fn parse_resolution(path: &Path) -> Option<Resolution> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic).ok()?;
    match magic {
        [0x89, b'P', b'N', b'G', ..] => png_resolution(path),
        [0xFF, 0xD8, 0xFF, ..] => jpeg_resolution(path),
        [b'I', b'I', 0x2A, 0x00, ..] | [b'M', b'M', 0x00, 0x2A, ..] => tiff_resolution(path),
        [b'B', b'M', ..] => bmp_resolution(path),
        _ => None,
    }
}

/// Guard against headers carrying a nonsensical zero density.
fn valid_resolution(x: u32, y: u32, unit: ResolutionUnit) -> Option<Resolution> {
    (x > 0 && y > 0).then_some(Resolution { x, y, unit })
}

/// PNG pHYs chunk via the `png` crate (pulled in by `image` anyway).
fn png_resolution(path: &Path) -> Option<Resolution> {
    let file = std::fs::File::open(path).ok()?;
    let reader = png::Decoder::new(BufReader::new(file)).read_info().ok()?;
    let dims = reader.info().pixel_dims.as_ref()?;
    let unit = match dims.unit {
        png::Unit::Meter => ResolutionUnit::Meter,
        png::Unit::Unspecified => ResolutionUnit::Aspect,
    };
    valid_resolution(dims.xppu, dims.yppu, unit)
}

/// JFIF APP0 density: the first JFIF segment before the scan data.
fn jpeg_resolution(path: &Path) -> Option<Resolution> {
    let mut file = std::fs::File::open(path).ok()?;
    // The walk starts after SOI.
    let mut soi = [0u8; 2];
    file.read_exact(&mut soi).ok()?;
    if soi != [0xFF, 0xD8] {
        return None;
    }
    // Segments between SOI and SOS only; a bound against corrupt files.
    for _ in 0..256 {
        let mut byte = [0u8; 1];
        file.read_exact(&mut byte).ok()?;
        if byte[0] != 0xFF {
            return None;
        }
        while byte[0] == 0xFF {
            file.read_exact(&mut byte).ok()?;
        }
        match byte[0] {
            // Standalone markers without a length field.
            0x01 | 0xD0..=0xD7 => continue,
            0xD9 => return None, // EOI
            _ => {}
        }
        let mut length = [0u8; 2];
        file.read_exact(&mut length).ok()?;
        let length = u16::from_be_bytes(length) as usize;
        if length < 2 {
            return None;
        }
        let mut payload = vec![0u8; length - 2];
        file.read_exact(&mut payload).ok()?;
        if byte[0] == 0xE0 && payload.starts_with(b"JFIF\0") && payload.len() >= 12 {
            // JFIF\0 (5) + version (2) + units (1) + density (4).
            let unit = match payload[7] {
                1 => ResolutionUnit::Inch,
                2 => ResolutionUnit::Centimeter,
                _ => ResolutionUnit::Aspect,
            };
            let x = u16::from_be_bytes([payload[8], payload[9]]) as u32;
            let y = u16::from_be_bytes([payload[10], payload[11]]) as u32;
            return valid_resolution(x, y, unit);
        }
        if byte[0] == 0xDA {
            return None; // SOS: the JFIF segment would have appeared by now.
        }
    }
    None
}

/// TIFF IFD0 X/YResolution through kamadak-exif, already in the tree. The
/// unit default is inch (Exif spec); unit 1 (none) means aspect only.
fn tiff_resolution(path: &Path) -> Option<Resolution> {
    let file = std::fs::File::open(path).ok()?;
    let exif = exif::Reader::new()
        .read_from_container(&mut BufReader::new(file))
        .ok()?;
    let unit = match exif
        .get_field(exif::Tag::ResolutionUnit, exif::In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
    {
        Some(3) => ResolutionUnit::Centimeter,
        Some(1) => ResolutionUnit::Aspect,
        _ => ResolutionUnit::Inch,
    };
    let per_unit = |tag: exif::Tag| -> Option<u32> {
        let field = exif.get_field(tag, exif::In::PRIMARY)?;
        let rational = match &field.value {
            exif::Value::Rational(values) => values.first()?,
            _ => return None,
        };
        (rational.denom > 0).then(|| (rational.num as f64 / rational.denom as f64).round() as u32)
    };
    valid_resolution(per_unit(exif::Tag::XResolution)?, per_unit(exif::Tag::YResolution)?, unit)
}

/// BMP pixels-per-metre from the DIB header. BITMAPCOREHEADER (size 12) has
/// no density fields; every later header places them at the same offsets.
fn bmp_resolution(path: &Path) -> Option<Resolution> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0u8; 46];
    file.read_exact(&mut header).ok()?;
    let dib_size = u32::from_le_bytes(header[14..18].try_into().ok()?);
    if dib_size < 40 {
        return None;
    }
    let x = i32::from_le_bytes(header[38..42].try_into().ok()?);
    let y = i32::from_le_bytes(header[42..46].try_into().ok()?);
    if x <= 0 || y <= 0 {
        return None;
    }
    valid_resolution(x as u32, y as u32, ResolutionUnit::Meter)
}

/// What the Image Information window shows about one file. The raw metadata
/// blocks stay raw; the window reduces them to byte counts and the Exif panel
/// parses them itself.
#[derive(Debug)]
pub(crate) struct ImageInfo {
    /// The container format as the `image` crate names it ("Png", "Jpeg", …).
    pub format: String,
    pub width: u32,
    pub height: u32,
    /// Stored bits per pixel; `0` when the format does not report one. Drives
    /// the batch-rename `{bpp}` token.
    pub bits_per_pixel: u16,
    /// Colour depth of the stored pixels, human-readable.
    pub colour_depth: String,
    /// True when the stored pixels carry an alpha channel.
    pub alpha: bool,
    /// Raw Exif/XMP/IPTC/ICC blocks, reused when saving.
    pub metadata: MetadataBlocks,
    /// Stored physical resolution (PNG pHYs, JFIF density, TIFF
    /// X/YResolution, BMP ppm); `None` when the header carries none.
    pub resolution: Option<Resolution>,
    pub file_size: u64,
    pub modified: Option<SystemTime>,
    /// Compression label for DDS files ("BC3 (DXT5)", "uncompressed", …);
    /// `None` for every other format.
    pub dds_compression: Option<String>,
    /// HDR transfer label when the source is HDR: "PQ", "HLG", "scRGB" or
    /// "Linear". `None` for SDR sources.
    pub hdr_transfer: Option<String>,
    /// Source peak luminance in nits, when the header declares one.
    pub hdr_peak_nits: Option<f32>,
}

/// Gather the window's data for one file. Headers and metadata only.
pub(crate) fn probe(path: &Path) -> Result<ImageInfo, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    let file_size = meta.len();
    let modified = meta.modified().ok();

    // JPEG XL is not representable in `image::ImageFormat`; probe its header
    // directly. This is still headers-only: `try_init` stops at the image
    // header, so a large file is not read to the end.
    if crate::image_loader::is_jxl(path) {
        return probe_jxl(path, file_size, modified);
    }
    if crate::image_loader::is_jxr(path) {
        return probe_jxr(path, file_size, modified);
    }

    // The format is detected from the bytes, in parity with the decode path
    // (`image_loader::detect_format`): a lying `.dds` probes as its real
    // format, and DDS content takes the `image_dds` header branch whatever
    // the extension says.
    if crate::image_loader::detect_format(path) == Some(::image::ImageFormat::Dds) {
        return probe_dds(path, file_size, modified);
    }

    let file =
        std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let reader = ::image::ImageReader::new(BufReader::new(file))
        .with_guessed_format()
        .map_err(|e| format!("cannot guess the format of {}: {e}", path.display()))?;
    let format = reader
        .format()
        .map(|f| format!("{f:?}"))
        .unwrap_or_else(|| "unknown".to_string());
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;

    let (width, height) = decoder.dimensions();
    let original = decoder.original_color_type();
    let colour_depth = colour_depth_label(original);
    let alpha = has_alpha(decoder.color_type());
    // The raw blocks are header parses; keep errors per-field so one odd chunk
    // cannot blank the whole window.
    let metadata = MetadataBlocks {
        exif: decoder.exif_metadata().map_err(|e| e.to_string())?,
        icc: decoder.icc_profile().map_err(|e| e.to_string())?,
        xmp: decoder.xmp_metadata().map_err(|e| e.to_string())?,
        iptc: decoder.iptc_metadata().map_err(|e| e.to_string())?,
    };
    let hdr_transfer = matches!(format.as_str(), "Exr" | "Hdr").then(|| "Linear".to_string());

    Ok(ImageInfo {
        format,
        width,
        height,
        bits_per_pixel: original.bits_per_pixel(),
        colour_depth,
        alpha,
        metadata,
        resolution: parse_resolution(path),
        file_size,
        modified,
        dds_compression: None,
        hdr_transfer,
        hdr_peak_nits: None,
    })
}

/// The blocks a save should carry, or `None` when the file has none. A probe
/// failure is best-effort: log it and save the pixels alone.
pub(crate) fn read_blocks(path: &Path) -> Option<MetadataBlocks> {
    match probe(path) {
        Ok(info) => Some(info.metadata).filter(|blocks| !blocks.is_empty()),
        Err(e) => {
            log::debug!("Metadata: cannot probe {}: {e}", path.display());
            None
        }
    }
}

/// JPEG XL header probe: dimensions, bit depth, alpha and the Exif/XMP/ICC
/// blocks, without decoding pixels. `try_init` stops once the image header is
/// parsed, so only the head of the file is read.
fn probe_jxr(
    path: &Path,
    file_size: u64,
    modified: Option<SystemTime>,
) -> Result<ImageInfo, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let view = jxr::JxrView::parse(&bytes)
        .map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
    let info = view.info();
    let (width, height) = info.dimensions();
    let (bits_per_channel, float) = match info.primary.sample_format {
        jxr::SampleFormat::Bit1 => (1u16, false),
        jxr::SampleFormat::Unsigned { bits }
        | jxr::SampleFormat::Signed { bits }
        | jxr::SampleFormat::FixedPoint { bits, .. } => (u16::from(bits), false),
        jxr::SampleFormat::Float16 => (16, true),
        jxr::SampleFormat::Float32 => (32, true),
    };
    let channels = match info.primary.color_format {
        jxr::ColorFormat::Luma => 1u16,
        jxr::ColorFormat::Rgb | jxr::ColorFormat::Yuv(_) => 3,
        jxr::ColorFormat::Cmyk => 4,
        jxr::ColorFormat::CmykDirect => 4,
        jxr::ColorFormat::YuvK => 4,
        jxr::ColorFormat::Rgbe => 3,
        jxr::ColorFormat::NComponent(count) => count,
    } + u16::from(info.alpha_mode != jxr::AlphaMode::None);
    let layout = if info.alpha_mode != jxr::AlphaMode::None {
        "RGBA"
    } else {
        "RGB"
    };
    let colour_depth = if float {
        format!("{layout}, {bits_per_channel}-bit float/channel")
    } else {
        format!("{layout}, {bits_per_channel}-bit/channel")
    };
    Ok(ImageInfo {
        format: "JXR".to_string(),
        width,
        height,
        bits_per_pixel: bits_per_channel.saturating_mul(channels),
        colour_depth,
        alpha: info.alpha_mode != jxr::AlphaMode::None,
        metadata: MetadataBlocks {
            icc: view.icc_profile().map(<[u8]>::to_vec),
            ..Default::default()
        },
        resolution: None,
        file_size,
        modified,
        dds_compression: None,
        hdr_transfer: float.then(|| "scRGB".to_string()),
        hdr_peak_nits: None,
    })
}

fn probe_jxl(
    path: &Path,
    file_size: u64,
    modified: Option<SystemTime>,
) -> Result<ImageInfo, String> {
    use jxl_oxide::{AuxBoxData, InitializeResult, JxlImage};

    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut filled = 0usize;
    let mut uninit = JxlImage::builder().build_uninit();
    let image = loop {
        if filled == buffer.len() {
            return Err(format!("{}: JPEG XL header is too large", path.display()));
        }
        let count = file
            .read(&mut buffer[filled..])
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if count == 0 {
            return Err(format!("{}: JPEG XL header ended early", path.display()));
        }
        filled += count;
        let consumed = uninit
            .feed_bytes(&buffer[..filled])
            .map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
        buffer.copy_within(consumed..filled, 0);
        filled -= consumed;
        match uninit
            .try_init()
            .map_err(|e| format!("cannot parse {}: {e}", path.display()))?
        {
            InitializeResult::NeedMoreData(next) => uninit = next,
            InitializeResult::Initialized(image) => break image,
        }
    };

    let pixel_format = image.pixel_format();
    let bits = image.image_header().metadata.bit_depth;
    let bits_per_channel = bits.bits_per_sample();
    let is_float = matches!(
        bits,
        jxl_oxide::image::BitDepth::FloatSample { .. }
    );
    let layout = match pixel_format {
        jxl_oxide::PixelFormat::Gray | jxl_oxide::PixelFormat::Graya => "Grayscale",
        jxl_oxide::PixelFormat::Rgb | jxl_oxide::PixelFormat::Rgba => "RGBA",
        jxl_oxide::PixelFormat::Cmyk | jxl_oxide::PixelFormat::Cmyka => "CMYK",
    };
    let colour_depth = if is_float {
        format!("{layout}, {bits_per_channel}-bit float/channel")
    } else {
        format!("{layout}, {bits_per_channel}-bit/channel")
    };
    let hdr_type = image.hdr_type();
    let linear_float = crate::image_loader::jxl_linear_float(&image);
    let hdr_transfer = match hdr_type {
        Some(jxl_oxide::HdrType::Pq) => Some("PQ".to_string()),
        Some(jxl_oxide::HdrType::Hlg) => Some("HLG".to_string()),
        None if linear_float => Some("scRGB".to_string()),
        _ => None,
    };
    let hdr_peak_nits = hdr_type
        .map(|_| image.image_header().metadata.tone_mapping.intensity_target)
        .filter(|peak| peak.is_finite() && *peak > 255.0);

    let exif = match image.aux_boxes().first_exif() {
        Ok(AuxBoxData::Data(raw)) => {
            let offset = raw.tiff_header_offset() as usize;
            raw.payload().get(offset..).map(<[u8]>::to_vec)
        }
        _ => None,
    };
    let xmp = match image.aux_boxes().first_xml() {
        AuxBoxData::Data(bytes) => Some(bytes.to_vec()),
        _ => None,
    };

    Ok(ImageInfo {
        format: "JXL".to_string(),
        width: image.width(),
        height: image.height(),
        bits_per_pixel: (bits_per_channel * pixel_format.channels() as u32)
            .try_into()
            .unwrap_or(0),
        colour_depth,
        alpha: pixel_format.has_alpha(),
        metadata: MetadataBlocks {
            exif,
            icc: image.original_icc().map(<[u8]>::to_vec),
            xmp,
            iptc: None,
        },
        resolution: None,
        file_size,
        modified,
        dds_compression: None,
        hdr_transfer,
        hdr_peak_nits,
    })
}

/// DDS files carry no Exif/ICC/XMP through `image_dds`; the DXGI header gives
/// the dimensions and the compression family. [`crate::app::image_info`] tests
/// pin the label mapping.
fn probe_dds(
    path: &Path,
    file_size: u64,
    modified: Option<SystemTime>,
) -> Result<ImageInfo, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let dds = image_dds::ddsfile::Dds::read(file)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let dxgi = dds.get_dxgi_format();
    let (width, height) = (dds.get_width(), dds.get_height());
    let compression = dxgi.map(dds_compression_label);
    Ok(ImageInfo {
        format: "Dds".to_string(),
        width,
        height,
        bits_per_pixel: dxgi.map(dds_bits_per_pixel).unwrap_or(0),
        colour_depth: dxgi
            .map(dds_colour_depth)
            .unwrap_or_else(|| "DDS".to_string()),
        alpha: dxgi.is_some_and(dds_has_alpha),
        metadata: MetadataBlocks::default(),
        resolution: None,
        file_size,
        modified,
        dds_compression: compression,
        hdr_transfer: None,
        hdr_peak_nits: None,
    })
}

/// Human label for a DDS DXGI format: the BC family when compressed, otherwise
/// the channel layout.
fn dds_compression_label(format: image_dds::ddsfile::DxgiFormat) -> String {
    use image_dds::ddsfile::DxgiFormat::*;
    match format {
        BC1_UNorm | BC1_UNorm_sRGB => "BC1 (DXT1)".to_string(),
        BC2_UNorm | BC2_UNorm_sRGB => "BC2 (DXT3)".to_string(),
        BC3_UNorm | BC3_UNorm_sRGB => "BC3 (DXT5)".to_string(),
        BC4_UNorm | BC4_SNorm => "BC4".to_string(),
        BC5_UNorm | BC5_SNorm => "BC5".to_string(),
        BC6H_UF16 | BC6H_SF16 => "BC6H (HDR)".to_string(),
        BC7_UNorm | BC7_UNorm_sRGB => "BC7".to_string(),
        _ => "uncompressed".to_string(),
    }
}

/// Colour-depth label for a DDS's DXGI format.
fn dds_colour_depth(format: image_dds::ddsfile::DxgiFormat) -> String {
    use image_dds::ddsfile::DxgiFormat::*;
    match format {
        BC1_UNorm | BC1_UNorm_sRGB => "RGB, 5:6:5 + 1-bit alpha (block-compressed)".to_string(),
        BC2_UNorm | BC2_UNorm_sRGB | BC3_UNorm | BC3_UNorm_sRGB | BC7_UNorm | BC7_UNorm_sRGB => {
            "RGBA, 8-bit/channel (block-compressed)".to_string()
        }
        BC4_UNorm | BC4_SNorm => "Single channel, 8-bit (block-compressed)".to_string(),
        BC5_UNorm | BC5_SNorm => "Two channels, 8-bit (block-compressed)".to_string(),
        BC6H_UF16 | BC6H_SF16 => "RGB half-float (HDR, block-compressed)".to_string(),
        R32G32B32A32_Float => "RGBA, 32-bit float".to_string(),
        R16G16B16A16_Float => "RGBA, 16-bit float".to_string(),
        R8G8B8A8_UNorm => "RGBA, 8-bit/channel".to_string(),
        _ => "DDS".to_string(),
    }
}

/// Stored bits per pixel for a DDS DXGI format; `0` when unknown.
fn dds_bits_per_pixel(format: image_dds::ddsfile::DxgiFormat) -> u16 {
    use image_dds::ddsfile::DxgiFormat::*;
    match format {
        BC1_UNorm | BC1_UNorm_sRGB | BC4_UNorm | BC4_SNorm => 4,
        BC2_UNorm | BC2_UNorm_sRGB | BC3_UNorm | BC3_UNorm_sRGB | BC5_UNorm | BC5_SNorm
        | BC6H_UF16 | BC6H_SF16 | BC7_UNorm | BC7_UNorm_sRGB => 8,
        R8G8B8A8_UNorm | R8G8B8A8_UNorm_sRGB => 32,
        R16G16B16A16_Float => 64,
        R32G32B32A32_Float => 128,
        _ => 0,
    }
}

/// True for the DXGI formats with an alpha channel. BC1 is RGB (its optional
/// 1-bit punch-through is not an alpha channel); the depth label says so.
fn dds_has_alpha(format: image_dds::ddsfile::DxgiFormat) -> bool {
    use image_dds::ddsfile::DxgiFormat::*;
    matches!(
        format,
        BC2_UNorm
            | BC2_UNorm_sRGB
            | BC3_UNorm
            | BC3_UNorm_sRGB
            | BC7_UNorm
            | BC7_UNorm_sRGB
            | R32G32B32A32_Float
            | R16G16B16A16_Float
            | R8G8B8A8_UNorm
    )
}

/// Human label for the stored colour layout, including the sub-8-bit and
/// indexed forms `original_color_type` preserves.
fn colour_depth_label(original: ExtendedColorType) -> String {
    use ExtendedColorType::*;
    match original {
        L1 | L2 | L4 => "Grayscale, fewer than 8 bits".to_string(),
        La1 | La2 | La4 => "Grayscale + alpha, fewer than 8 bits".to_string(),
        L8 => "Grayscale, 8-bit".to_string(),
        L16 => "Grayscale, 16-bit".to_string(),
        La8 => "Grayscale + alpha, 8-bit".to_string(),
        La16 => "Grayscale + alpha, 16-bit".to_string(),
        Rgb8 => "RGB, 8-bit/channel".to_string(),
        Rgba8 => "RGBA, 8-bit/channel".to_string(),
        Rgb16 => "RGB, 16-bit/channel".to_string(),
        Rgba16 => "RGBA, 16-bit/channel".to_string(),
        Rgb32F => "RGB, 32-bit float".to_string(),
        Rgba32F => "RGBA, 32-bit float".to_string(),
        Bgr8 => "BGR, 8-bit/channel".to_string(),
        Bgra8 => "BGRA, 8-bit/channel".to_string(),
        Cmyk8 => "CMYK, 8-bit/channel".to_string(),
        Cmyk16 => "CMYK, 16-bit/channel".to_string(),
        Rgb1 | Rgb2 | Rgb4 | Rgba1 | Rgba2 | Rgba4 | Rgb5x1 => {
            "RGB(A), fewer than 8 bits".to_string()
        }
        Unknown(bits) => format!("{bits}-bit (indexed palette or unknown layout)"),
        A8 => "Alpha only, 8-bit".to_string(),
        // `#[non_exhaustive]` upstream: label whatever appears rather than
        // failing the probe.
        _ => "unsupported layout".to_string(),
    }
}

/// True when the stored pixels carry an alpha channel.
fn has_alpha(color: ColorType) -> bool {
    matches!(
        color,
        ColorType::La8
            | ColorType::Rgba8
            | ColorType::La16
            | ColorType::Rgba16
            | ColorType::Rgba32F
    )
}

/// The info-window text for a stored resolution: DPI for the physical units,
/// the bare pair when the header defines only an aspect ratio.
pub(crate) fn resolution_label(resolution: Option<Resolution>) -> String {
    let Some(r) = resolution else {
        return "none".to_string();
    };
    match r.unit {
        ResolutionUnit::Aspect => format!("aspect only, {} × {}", r.x, r.y),
        unit => {
            let dpi = |per_unit: u32| -> f64 {
                match unit {
                    ResolutionUnit::Inch => per_unit as f64,
                    ResolutionUnit::Centimeter => per_unit as f64 * 2.54,
                    ResolutionUnit::Meter => per_unit as f64 * 0.0254,
                    ResolutionUnit::Aspect => unreachable!("matched above"),
                }
            };
            format!("{:.0} × {:.0} dpi", dpi(r.x), dpi(r.y))
        }
    }
}

/// "1.2 MB"-style file size.
pub(crate) fn format_size(bytes: u64) -> String {
    humansize::format_size(bytes, humansize::DECIMAL)
}

/// Local-time "2026-10-13 14:02:11" for the file's mtime, when it converts.
pub(crate) fn format_modified(time: SystemTime) -> String {
    format_local(time, "%Y-%m-%d %H:%M:%S")
}

/// Local-time date for the batch-rename `{date}` token.
pub(crate) fn format_date(time: SystemTime) -> String {
    format_local(time, "%Y-%m-%d")
}

/// Local-time clock for the batch-rename `{time}` token. Dashes, not colons:
/// colons are invalid in Windows file names.
pub(crate) fn format_time(time: SystemTime) -> String {
    format_local(time, "%H-%M-%S")
}

fn format_local(time: SystemTime, format: &str) -> String {
    // Dates before 1970 or beyond jiff's range format as the raw timestamp.
    match jiff::Timestamp::try_from(time) {
        Ok(timestamp) => timestamp
            .to_zoned(jiff::tz::TimeZone::system())
            .strftime(format)
            .to_string(),
        Err(_) => format!("{time:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encode RGBA pixels to a PNG in memory.
    fn png_bytes(pixels: &[u8], w: u32, h: u32, exif: Option<Vec<u8>>) -> Vec<u8> {
        use ::image::codecs::png::PngEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};
        let mut out = Vec::new();
        let mut encoder = PngEncoder::new(&mut out);
        if let Some(exif) = exif {
            encoder.set_exif_metadata(exif).expect("set exif");
        }
        encoder
            .write_image(pixels, w, h, ExtendedColorType::Rgba8)
            .expect("encode png");
        out
    }

    /// The synthetic little-endian TIFF Exif block shape `image_loader.rs`'
    /// orientation tests use: a header plus a handful of payload bytes.
    fn exif_block() -> Vec<u8> {
        let mut block = Vec::new();
        block.extend_from_slice(b"II\x2a\x00"); // little-endian TIFF magic
        block.extend_from_slice(&8u32.to_le_bytes()); // IFD offset
        block.extend_from_slice(&1u16.to_le_bytes()); // entry count
        block.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation tag
        block.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        block.extend_from_slice(&1u32.to_le_bytes()); // count
        block.extend_from_slice(&6u16.to_le_bytes()); // value: rotate 90°
        block.extend_from_slice(&0u16.to_le_bytes()); // next IFD = none
        block
    }

    #[test]
    fn probe_reads_a_jxr_header() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_scrgb.jxr");
        let info = probe(&path).expect("JXR probe ok");
        assert_eq!(info.format, "JXR");
        assert_eq!((info.width, info.height), (4, 4));
        assert_eq!(info.colour_depth, "RGBA, 16-bit float/channel");
        assert_eq!(info.bits_per_pixel, 64);
        assert!(info.alpha);
        assert_eq!(info.hdr_transfer.as_deref(), Some("scRGB"));
        assert_eq!(info.hdr_peak_nits, None);
    }

    #[test]
    fn probe_reads_jxl_hdr_transfer_and_peak() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata");
        let pq = probe(&dir.join("tiny_pq.jxl")).expect("PQ probe");
        assert_eq!(pq.hdr_transfer.as_deref(), Some("PQ"));
        assert_eq!(pq.hdr_peak_nits, Some(1000.0));

        let hlg = probe(&dir.join("tiny_hlg.jxl")).expect("HLG probe");
        assert_eq!(hlg.hdr_transfer.as_deref(), Some("HLG"));
        assert_eq!(hlg.hdr_peak_nits, Some(1000.0));
    }

    #[test]
    fn probe_reads_a_png_headers_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("photo.png");
        let pixels: Vec<u8> = [10u8, 20, 30, 255].repeat(6);
        std::fs::write(&path, png_bytes(&pixels, 3, 2, Some(exif_block()))).expect("write");

        let info = probe(&path).expect("probe ok");
        assert_eq!(info.format, "Png");
        assert_eq!((info.width, info.height), (3, 2));
        assert_eq!(info.colour_depth, "RGBA, 8-bit/channel");
        assert!(info.alpha);
        assert!(
            info.metadata.exif.is_some(),
            "the eXIf chunk survives the probe"
        );
        assert!(info.metadata.icc.is_none());
        assert!(info.metadata.xmp.is_none());
        assert!(info.metadata.iptc.is_none());
        assert!(info.file_size > 0);
        assert!(info.modified.is_some());
        assert_eq!(info.dds_compression, None);
        // The `image` encoder writes no pHYs chunk.
        assert_eq!(info.resolution, None);
    }

    #[test]
    fn probe_reports_a_png_without_metadata() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("plain.png");
        std::fs::write(&path, png_bytes(&[0; 8], 1, 2, None)).expect("write");

        let info = probe(&path).expect("probe ok");
        assert!(info.metadata.exif.is_none());
        assert!(info.metadata.icc.is_none());
        assert_eq!(info.resolution, None);
    }

    #[test]
    fn probe_fails_cleanly_on_a_missing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let err = probe(&dir.path().join("gone.png")).expect_err("must fail");
        assert!(
            err.contains("cannot stat") || err.contains("cannot open"),
            "{err}"
        );
    }

    #[test]
    fn probe_reads_a_dds_header() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("tex.dds");

        let mut dds = image_dds::ddsfile::Dds::new_dxgi(image_dds::ddsfile::NewDxgiParams {
            height: 8,
            width: 8,
            depth: None,
            format: image_dds::ddsfile::DxgiFormat::BC3_UNorm,
            mipmap_levels: Some(1),
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: image_dds::ddsfile::D3D10ResourceDimension::Texture2D,
            alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
        })
        .expect("build dds");
        dds.data = vec![0; 8 * 2 * 16]; // 8x8 = 2x2 BC3 blocks, 16 bytes each
        let mut file = std::fs::File::create(&path).expect("create");
        dds.write(&mut file).expect("write dds");
        drop(file);

        let info = probe(&path).expect("probe ok");
        assert_eq!(info.format, "Dds");
        assert_eq!((info.width, info.height), (8, 8));
        assert_eq!(info.dds_compression.as_deref(), Some("BC3 (DXT5)"));
        assert_eq!(info.colour_depth, "RGBA, 8-bit/channel (block-compressed)");
        assert!(info.alpha);
        assert!(info.metadata.exif.is_none());
        // DDS headers carry no resolution.
        assert_eq!(info.resolution, None);
    }

    /// A JPEG probe: RGB8 source, no Exif (the `image` encoder writes none).
    #[test]
    fn probe_reads_a_jpeg() {
        use ::image::codecs::jpeg::JpegEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("shot.jpg");
        let mut bytes = Vec::new();
        JpegEncoder::new(&mut bytes)
            .write_image(&[9, 8, 7], 1, 1, ExtendedColorType::Rgb8)
            .expect("encode jpeg");
        std::fs::write(&path, bytes).expect("write");

        let info = probe(&path).expect("probe ok");
        assert_eq!(info.format, "Jpeg");
        assert_eq!((info.width, info.height), (1, 1));
        assert_eq!(info.colour_depth, "RGB, 8-bit/channel");
        assert!(!info.alpha);
        assert!(info.metadata.exif.is_none());
        assert!(info.file_size > 0);
        // jpeg-encoder always writes a JFIF APP0; with the default density
        // that is unit 0, 1×1 — aspect only.
        assert_eq!(
            info.resolution,
            Some(Resolution { x: 1, y: 1, unit: ResolutionUnit::Aspect })
        );
    }

    /// The probe sniffs like the decode path: a JPEG named `.png` reports
    /// Jpeg, and DDS content reports the DDS branch whatever the extension.
    #[test]
    fn probe_follows_content_over_extension() {
        use ::image::codecs::jpeg::JpegEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};
        use image_dds::ddsfile::{D3D10ResourceDimension, DxgiFormat, NewDxgiParams};

        let dir = tempfile::tempdir().expect("tempdir");

        let path = dir.path().join("shot.png");
        let mut bytes = Vec::new();
        JpegEncoder::new(&mut bytes)
            .write_image(&[9, 8, 7], 1, 1, ExtendedColorType::Rgb8)
            .expect("encode jpeg");
        std::fs::write(&path, bytes).expect("write");
        let info = probe(&path).expect("probe ok");
        assert_eq!(info.format, "Jpeg", "lying .png probes as its content");
        assert_eq!(info.dds_compression, None);

        let path = dir.path().join("tex.png");
        let mut dds = image_dds::ddsfile::Dds::new_dxgi(NewDxgiParams {
            height: 8,
            width: 8,
            depth: None,
            format: DxgiFormat::BC3_UNorm,
            mipmap_levels: Some(1),
            array_layers: None,
            caps2: None,
            is_cubemap: false,
            resource_dimension: D3D10ResourceDimension::Texture2D,
            alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
        })
        .expect("build dds");
        dds.data = vec![0; 8 * 2 * 16];
        let mut file = std::fs::File::create(&path).expect("create");
        dds.write(&mut file).expect("write dds");
        drop(file);
        let info = probe(&path).expect("probe ok");
        assert_eq!(info.format, "Dds", "DDS content keeps the DDS branch");
        assert_eq!(info.dds_compression.as_deref(), Some("BC3 (DXT5)"));
    }

    /// The DDS branch across the compression families the renderer supports.
    #[test]
    fn probe_dds_reports_each_compression_family() {
        use image_dds::ddsfile::{D3D10ResourceDimension, Dds, DxgiFormat, NewDxgiParams};

        let cases = [
            (DxgiFormat::BC1_UNorm, "BC1 (DXT1)", false),
            (DxgiFormat::BC5_UNorm, "BC5", false),
            (DxgiFormat::BC7_UNorm, "BC7", true),
            (DxgiFormat::R8G8B8A8_UNorm, "uncompressed", true),
        ];
        let dir = tempfile::tempdir().expect("tempdir");
        for (format, label, alpha) in cases {
            let path = dir
                .path()
                .join(format!("{label}.dds").replace(['(', ')', ' '], "_"));
            let mut dds = Dds::new_dxgi(NewDxgiParams {
                height: 8,
                width: 8,
                depth: None,
                format,
                mipmap_levels: Some(1),
                array_layers: None,
                caps2: None,
                is_cubemap: false,
                resource_dimension: D3D10ResourceDimension::Texture2D,
                alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
            })
            .expect("build dds");
            dds.data = vec![0; 8 * 8 * 4];
            let mut file = std::fs::File::create(&path).expect("create");
            dds.write(&mut file).expect("write dds");
            drop(file);

            let info = probe(&path).expect("probe ok");
            assert_eq!(info.dds_compression.as_deref(), Some(label), "{format:?}");
            assert_eq!(info.alpha, alpha, "{format:?} alpha");
            assert_eq!((info.width, info.height), (8, 8), "{format:?}");
        }
    }

    #[test]
    fn colour_depth_labels_cover_the_common_layouts() {
        use ExtendedColorType as E;
        assert_eq!(colour_depth_label(E::Rgb8), "RGB, 8-bit/channel");
        assert_eq!(colour_depth_label(E::Rgba16), "RGBA, 16-bit/channel");
        assert_eq!(colour_depth_label(E::Rgba32F), "RGBA, 32-bit float");
        assert_eq!(colour_depth_label(E::L8), "Grayscale, 8-bit");
        assert_eq!(
            colour_depth_label(E::Unknown(8)),
            "8-bit (indexed palette or unknown layout)"
        );
    }

    #[test]
    fn alpha_detection_follows_the_channel_layout() {
        use ::image::ColorType as C;
        assert!(has_alpha(C::Rgba8));
        assert!(has_alpha(C::La16));
        assert!(has_alpha(C::Rgba32F));
        assert!(!has_alpha(C::Rgb8));
        assert!(!has_alpha(C::L8));
    }

    #[test]
    fn size_and_date_format_helpers() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        // Decimal units, not binary.
        assert_eq!(format_size(1_500_000), "1.50 MB");

        let epoch = SystemTime::UNIX_EPOCH;
        let formatted = format_modified(epoch);
        // Timezone-dependent clock reading, but always this shape.
        assert_eq!(formatted.len(), 19, "{formatted}");
        assert_eq!(&formatted[4..5], "-");
        assert_eq!(&formatted[10..11], " ");
        assert_eq!(&formatted[13..14], ":");
    }

    /// A 2×1 RGBA PNG with a pHYs chunk, written by the `png` encoder.
    fn png_bytes_with_phys(xppu: u32, yppu: u32, unit: png::Unit) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_pixel_dims(Some(png::PixelDimensions { xppu, yppu, unit }));
        let mut writer = encoder.write_header().expect("header");
        writer.write_image_data(&[1, 2, 3, 4, 5, 6, 7, 8]).expect("data");
        drop(writer);
        out
    }

    #[test]
    fn probe_reads_png_phys_resolution() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("dpi.png");
        std::fs::write(&path, png_bytes_with_phys(3780, 3780, png::Unit::Meter)).expect("write");

        let info = probe(&path).expect("probe ok");
        assert_eq!(
            info.resolution,
            Some(Resolution { x: 3780, y: 3780, unit: ResolutionUnit::Meter })
        );
        assert_eq!(resolution_label(info.resolution), "96 × 96 dpi");
    }

    #[test]
    fn probe_reads_png_aspect_and_rejects_zero_density() {
        let dir = tempfile::tempdir().expect("tempdir");
        let aspect = dir.path().join("aspect.png");
        std::fs::write(
            &aspect,
            png_bytes_with_phys(2, 3, png::Unit::Unspecified),
        )
        .expect("write");
        let info = probe(&aspect).expect("probe ok");
        assert_eq!(info.resolution, Some(Resolution { x: 2, y: 3, unit: ResolutionUnit::Aspect }));
        assert_eq!(resolution_label(info.resolution), "aspect only, 2 × 3");

        let zero = dir.path().join("zero.png");
        std::fs::write(&zero, png_bytes_with_phys(0, 0, png::Unit::Meter)).expect("write");
        let info = probe(&zero).expect("probe ok");
        assert_eq!(info.resolution, None);
    }

    /// jpeg-encoder always writes a JFIF APP0 with density 1×1 / unit 0;
    /// patch the density bytes in place. Offsets: SOI (2) + APP0 marker (2)
    /// + length (2) + "JFIF\0" (5) + version (2) = 13.
    fn jpeg_with_density(bytes: &[u8], unit: u8, x: u16, y: u16) -> Vec<u8> {
        let mut out = bytes.to_vec();
        assert_eq!(&out[6..11], b"JFIF\0", "encoder wrote no JFIF APP0");
        out[13] = unit;
        out[14..16].copy_from_slice(&x.to_be_bytes());
        out[16..18].copy_from_slice(&y.to_be_bytes());
        out
    }

    /// Remove the whole 18-byte JFIF APP0 segment (marker + length field
    /// counts itself, so 2 + 16 bytes).
    fn jpeg_without_jfif(bytes: &[u8]) -> Vec<u8> {
        assert_eq!(&bytes[6..11], b"JFIF\0", "encoder wrote no JFIF APP0");
        let mut out = bytes.to_vec();
        out.drain(2..20);
        out
    }

    fn encoded_jpeg() -> Vec<u8> {
        use ::image::codecs::jpeg::JpegEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};
        let mut bytes = Vec::new();
        JpegEncoder::new(&mut bytes)
            .write_image(&[9, 8, 7], 1, 1, ExtendedColorType::Rgb8)
            .expect("encode jpeg");
        bytes
    }

    #[test]
    fn probe_reads_jfif_density() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("dpi.jpg");
        std::fs::write(&path, jpeg_with_density(&encoded_jpeg(), 1, 300, 300)).expect("write");

        let info = probe(&path).expect("probe ok");
        assert_eq!(
            info.resolution,
            Some(Resolution { x: 300, y: 300, unit: ResolutionUnit::Inch })
        );
        assert_eq!(resolution_label(info.resolution), "300 × 300 dpi");
    }

    #[test]
    fn probe_reads_jfif_centimetre_density() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("dpi-cm.jpg");
        std::fs::write(&path, jpeg_with_density(&encoded_jpeg(), 2, 118, 118)).expect("write");

        let info = probe(&path).expect("probe ok");
        assert_eq!(
            info.resolution,
            Some(Resolution { x: 118, y: 118, unit: ResolutionUnit::Centimeter })
        );
        // 118 dots/cm ≈ 299.7 dpi.
        assert_eq!(resolution_label(info.resolution), "300 × 300 dpi");
    }

    #[test]
    fn probe_reads_a_jpeg_without_jfif_as_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("no-jfif.jpg");
        std::fs::write(&path, jpeg_without_jfif(&encoded_jpeg())).expect("write");

        let info = probe(&path).expect("probe ok");
        assert_eq!(info.format, "Jpeg");
        assert_eq!(info.resolution, None);
    }

    /// A minimal TIFF IFD0 carrying only X/YResolution and ResolutionUnit.
    fn tiff_bytes(unit: u16, num: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"II\x2a\x00");
        b.extend_from_slice(&8u32.to_le_bytes()); // IFD offset
        b.extend_from_slice(&3u16.to_le_bytes()); // entry count
        // XResolution, RATIONAL, data at 56.
        b.extend_from_slice(&0x011Au16.to_le_bytes());
        b.extend_from_slice(&5u16.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&56u32.to_le_bytes());
        // YResolution, RATIONAL, data at 64.
        b.extend_from_slice(&0x011Bu16.to_le_bytes());
        b.extend_from_slice(&5u16.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&64u32.to_le_bytes());
        // ResolutionUnit, SHORT, inline.
        b.extend_from_slice(&0x0128u16.to_le_bytes());
        b.extend_from_slice(&3u16.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&unit.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes()); // SHORT padding
        b.extend_from_slice(&0u32.to_le_bytes()); // next IFD = none
        b.extend_from_slice(&[0; 6]); // pad to the word-aligned values
        b.extend_from_slice(&num.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes()); // X denominator
        b.extend_from_slice(&num.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes()); // Y denominator
        assert_eq!(b.len(), 72);
        b
    }

    #[test]
    fn tiff_resolution_follows_the_resolution_unit() {
        let dir = tempfile::tempdir().expect("tempdir");
        let inch = dir.path().join("inch.tif");
        std::fs::write(&inch, tiff_bytes(2, 600)).expect("write");
        assert_eq!(
            tiff_resolution(&inch),
            Some(Resolution { x: 600, y: 600, unit: ResolutionUnit::Inch })
        );

        let centimetre = dir.path().join("cm.tif");
        std::fs::write(&centimetre, tiff_bytes(3, 118)).expect("write");
        assert_eq!(
            tiff_resolution(&centimetre),
            Some(Resolution { x: 118, y: 118, unit: ResolutionUnit::Centimeter })
        );

        // Unit 1 (none) leaves only an aspect ratio.
        let none = dir.path().join("aspect.tif");
        std::fs::write(&none, tiff_bytes(1, 2)).expect("write");
        assert_eq!(
            tiff_resolution(&none),
            Some(Resolution { x: 2, y: 2, unit: ResolutionUnit::Aspect })
        );
    }

    /// A minimal valid 1×1 24-bit BMP with the given pixels-per-metre.
    fn bmp_bytes(xppm: i32, yppm: i32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"BM");
        b.extend_from_slice(&58u32.to_le_bytes()); // file size
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&54u32.to_le_bytes()); // pixel data offset
        b.extend_from_slice(&40u32.to_le_bytes()); // DIB header size
        b.extend_from_slice(&1u32.to_le_bytes()); // width
        b.extend_from_slice(&1u32.to_le_bytes()); // height
        b.extend_from_slice(&1u16.to_le_bytes()); // planes
        b.extend_from_slice(&24u16.to_le_bytes()); // bits per pixel
        b.extend_from_slice(&0u32.to_le_bytes()); // compression = none
        b.extend_from_slice(&4u32.to_le_bytes()); // image size (padded row)
        b.extend_from_slice(&xppm.to_le_bytes());
        b.extend_from_slice(&yppm.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes()); // colours used
        b.extend_from_slice(&0u32.to_le_bytes()); // important colours
        b.extend_from_slice(&[0x11, 0x22, 0x33, 0x00]); // one padded BGR row
        assert_eq!(b.len(), 58);
        b
    }

    #[test]
    fn probe_reads_bmp_pixels_per_metre() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("dpi.bmp");
        std::fs::write(&path, bmp_bytes(3780, 3780)).expect("write");

        let info = probe(&path).expect("probe ok");
        assert_eq!(info.format, "Bmp");
        assert_eq!(
            info.resolution,
            Some(Resolution { x: 3780, y: 3780, unit: ResolutionUnit::Meter })
        );
        assert_eq!(resolution_label(info.resolution), "96 × 96 dpi");

        // A core-header BMP has no density fields; a zero density is absent.
        let mut core = bmp_bytes(0, 0);
        core[14..18].copy_from_slice(&12u32.to_le_bytes());
        let core_path = dir.path().join("core.bmp");
        std::fs::write(&core_path, core).expect("write");
        assert_eq!(bmp_resolution(&core_path), None);
    }

    #[test]
    fn resolution_labels() {
        assert_eq!(resolution_label(None), "none");
        assert_eq!(
            resolution_label(Some(Resolution { x: 300, y: 300, unit: ResolutionUnit::Inch })),
            "300 × 300 dpi"
        );
        assert_eq!(
            resolution_label(Some(Resolution { x: 3780, y: 2925, unit: ResolutionUnit::Meter })),
            "96 × 74 dpi"
        );
        assert_eq!(
            resolution_label(Some(Resolution { x: 2, y: 3, unit: ResolutionUnit::Aspect })),
            "aspect only, 2 × 3"
        );
    }
}
