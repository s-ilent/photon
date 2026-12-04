use std::io::Read;
use std::path::Path;
use std::time::Duration;

use ::image::metadata::Orientation;
use ::image::{AnimationDecoder, ImageDecoder, ImageFormat};

/// Upper bound on decoded layers per file. Texture arrays can be arbitrarily
/// deep; decoding/uploading every layer of a huge array would exhaust memory.
/// Cubemaps (6 faces) are nowhere near this.
const MAX_DECODED_LAYERS: u32 = 64;

/// One-shot animation decode budget. A 1080p RGBA frame is ~8 MiB, so an
/// unbounded eager frame list is a memory bomb. The windowed playback session
/// disables these caps (`set_limited(false)`) because it keeps one window.
const MAX_ANIMATION_FRAMES: usize = 512;
const MAX_ANIMATION_BYTES: usize = 256 * 1024 * 1024;

/// How many frames of an animation a decode returns. Every app path takes the
/// first frame — playback streams frame by frame — but a full-list decode
/// stays available for tests and batch-style callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum AnimationMode {
    AllFrames,
    FirstFrameOnly,
}

/// The transfer function of an image's stored bytes.
///
/// A property of the *image*, not of any one codec, so EXR/HDR/RAW (linear-light)
/// and future ICC work read the same field. Photon's canvas is a display/gamma
/// pass (matching egui's non-sRGB target), so a `Srgb` image is drawn as-is and a
/// `Linear` one is encoded to display space in the fragment shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpace {
    /// Bytes are already display-encoded (sRGB); drawn as-is.
    Srgb,
    /// Linear-light data relative to SDR reference white; the shader encodes
    /// it for SDR display and scales it for HDR presentation.
    Linear,
    /// Linear scRGB (BT.709 primaries) where 1.0 is the 80-nit scRGB
    /// reference. Common for HDR game captures stored as float JXL.
    Scrgb,
    /// PQ-encoded (SMPTE ST 2084) BT.2020 samples in half-float; the shader
    /// decodes them to linear before tonemapping or HDR presentation.
    Pq,
}

/// Block-compressed layouts kept compressed for direct GPU upload (mip 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BcKind {
    Bc1,
    Bc2,
    Bc3,
    Bc4Unorm,
    Bc4Snorm,
    Bc5Unorm,
    Bc5Snorm,
    Bc7,
}

/// How the bytes in [`DecodedImage::layers`] are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodedFormat {
    /// 8-bit RGBA, `width * height * 4` bytes per layer.
    Rgba8,
    /// Block-compressed BC1–BC7, uploaded to a matching wgpu BC texture.
    Bc(BcKind),
    /// Half-float RGBA (little-endian `f16`, 8 bytes per texel), uploaded to an
    /// `Rgba16Float` texture. Used for HDR sources (EXR/HDR, float/BC6H DDS) so
    /// values above 1.0 survive to the tonemap.
    Float16,
}

/// How many times an animation plays. Mirrors `image`'s `LoopCount` without
/// leaking the codec crate into the render/UI layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopCount {
    Infinite,
    /// Total plays, including the first pass.
    Finite(u32),
}

impl From<::image::metadata::LoopCount> for LoopCount {
    fn from(value: ::image::metadata::LoopCount) -> Self {
        match value {
            ::image::metadata::LoopCount::Infinite => LoopCount::Infinite,
            ::image::metadata::LoopCount::Finite(n) => LoopCount::Finite(n.get()),
        }
    }
}

/// One frame/page of an image. Still images and DDS files have exactly one
/// frame; animation formats have one layer per frame (the composited canvas).
#[derive(Debug, Clone)]
pub struct Frame {
    /// Layers of this frame: cubemap faces / array entries, or one buffer for
    /// an animation frame.
    pub layers: Vec<Vec<u8>>,
    /// Display duration, `Some` for animation frames only.
    pub delay: Option<Duration>,
}

/// Animation state shared by the decoder, render image and playback clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationInfo {
    pub loop_count: LoopCount,
    /// Decoding stopped at a frame/byte cap; the frame list is a prefix.
    pub truncated: bool,
    /// Only the first frame was decoded (preload); an active load completes it.
    pub incomplete: bool,
    /// More frames exist beyond the loaded window. Playback holds at the
    /// window frontier until another window is fetched.
    pub streaming: bool,
    /// Total frame count once the decoder has reached the end; `None` while a
    /// streamed animation has not been decoded that far.
    pub total_frames: Option<usize>,
}

/// Decode-time capabilities. `allow_bc` requests keeping BC-compressed DDS
/// surfaces compressed; `max_dim` is the GPU's per-texture limit, above which a
/// compressed image falls back to the CPU path so it can be chunked.
#[derive(Debug, Clone, Copy)]
pub struct DecodeOptions {
    pub allow_bc: bool,
    pub max_dim: u32,
    /// Full frame list for the displayed image; first frame for preloads and
    /// every non-viewer caller (batch, clipboard fallback, save).
    pub animation: AnimationMode,
}

impl DecodeOptions {
    /// Always decode to RGBA8 — the batch/clipboard/save callers need pixels.
    /// Animations yield their first frame so those callers stay single-image.
    pub fn cpu() -> Self {
        Self {
            allow_bc: false,
            max_dim: u32::MAX,
            animation: AnimationMode::FirstFrameOnly,
        }
    }
}

/// Decoded pixels of an image file. `frames` is the page axis; each frame
/// carries the layer axis (cubemap face / texture-array entry). Ordinary still
/// images are one frame with one layer, DDS is one frame with N layers, and an
/// animation is N frames with one layer each. The buffer layout is
/// [`DecodedImage::format`] — RGBA8, or still-block-compressed BC bytes for a
/// DDS loaded with [`DecodeOptions::allow_bc`].
pub struct DecodedImage {
    pub frames: Vec<Frame>,
    pub width: u32,
    pub height: u32,
    /// True when the layers are cubemap faces (drives face labels in the UI).
    pub is_cubemap: bool,
    /// How the bytes in `frames` are stored (RGBA8 or a BC layout).
    pub format: DecodedFormat,
    /// The transfer function of the stored bytes; see [`ColorSpace`].
    pub color_space: ColorSpace,
    /// Display LUT built by the loader worker for a profile-carrying 8-bit
    /// sRGB source: RGBA8, alpha 255, 33³ grid. `None` otherwise.
    pub icc_lut: Option<Vec<u8>>,
    /// Animation metadata; `None` for still images and single-frame files.
    pub animation: Option<AnimationInfo>,
}

/// Typed decode failure; the payload carries the underlying error text so the
/// user-visible overlay message stays as detailed as before.
///
/// Some variants are not constructed yet, so the whole enum is allowed to be dead.
#[allow(dead_code)]
#[derive(Debug)]
pub enum DecodeError {
    /// Recognized format that this build cannot decode, or malformed pixel
    /// data for a format it can. Shown as the "unsupported format" overlay.
    UnsupportedFormat(String),
    /// The file's format could not be determined.
    UnknownFormat(String),
    OutOfMemory,
    ColorNotSupported,
    ReadError,
    WriteError,
    /// Malformed or inconsistent file data (bad header, truncated stream,
    /// layer byte count that doesn't match the reported dimensions).
    InvalidData(String),
    FileNotFound(String),
    Aborted,
    GrayscaleOnly,
    OtherComponentsRequired,
    SizeNotSupported,
    CantGetInformation,
}

impl DecodeError {
    /// Whether this failure should surface as the "unsupported format" overlay
    /// rather than the generic error overlay: decode-time failures (image
    /// decode, DDS header/decode/size checks) are format errors; open and
    /// format-guess failures are not.
    pub fn is_unsupported_format(&self) -> bool {
        matches!(
            self,
            DecodeError::UnsupportedFormat(_) | DecodeError::InvalidData(_)
        )
    }
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::UnsupportedFormat(e) => write!(f, "Failed to decode image: {}", e),
            DecodeError::UnknownFormat(e) => write!(f, "Failed to guess format: {}", e),
            DecodeError::OutOfMemory => write!(f, "Out of memory while decoding image"),
            DecodeError::ColorNotSupported => write!(f, "Image colour type is not supported"),
            DecodeError::ReadError => write!(f, "Failed to read image data"),
            DecodeError::WriteError => write!(f, "Failed to write image data"),
            DecodeError::InvalidData(e) => write!(f, "Failed to decode image: {}", e),
            DecodeError::FileNotFound(e) => write!(f, "Failed to open file: {}", e),
            DecodeError::Aborted => write!(f, "Image decoding was aborted"),
            DecodeError::GrayscaleOnly => write!(f, "Only grayscale images are supported"),
            DecodeError::OtherComponentsRequired => {
                write!(f, "Image requires other colour components")
            }
            DecodeError::SizeNotSupported => write!(f, "Image dimensions are not supported"),
            DecodeError::CantGetInformation => write!(f, "Could not read image information"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Load an image and return its layers as RGBA pixels with dimensions.
///
/// The format is detected from the file's magic bytes (`detect_format`), so a
/// lying extension (`.png` that is really a JPEG) decodes by its content.
/// `.dds` files are routed through `image_dds` (which wraps `ddsfile` for
/// header parsing and decodes BC1–BC7 + uncompressed variants) whenever the
/// detected format is DDS; all other formats go through the `image` crate and
/// produce a single layer.
///
/// The `image`-crate path applies the image's Exif orientation before handing
/// back pixels, so phone photos with a rotated sensor load upright and the
/// reported dimensions reflect the rotation. Formats without Exif (or with a
/// broken Exif block) decode unrotated.
pub fn load_image(path: &Path) -> Result<DecodedImage, DecodeError> {
    load_image_opts(path, DecodeOptions::cpu())
}

/// The format to decode `path` as: the extension names a format `image`
/// knows, else the content is sniffed. TGA has no magic bytes, so sniffing
/// alone can never find it — the extension must win for the formats that
/// declare themselves only by name.
fn format_for(path: &Path, extension: Option<&str>) -> Option<ImageFormat> {
    extension.and_then(ImageFormat::from_extension).or_else(|| {
        ::image::ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .format()
    })
}

/// Open `path` with `format`, or with the content-sniffed format when
/// `format` is `None`.
fn reader_for(
    path: &Path,
    format: Option<ImageFormat>,
) -> Result<::image::ImageReader<std::io::BufReader<std::fs::File>>, DecodeError> {
    let file = std::fs::File::open(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let reader = std::io::BufReader::new(file);
    match format {
        Some(format) => Ok(::image::ImageReader::with_format(reader, format)),
        None => ::image::ImageReader::new(reader)
            .with_guessed_format()
            .map_err(|e| DecodeError::UnknownFormat(e.to_string())),
    }
}

/// [`load_image`] with decode capabilities: when `opts.allow_bc` is set and the
/// file is a BC-compressed DDS within `opts.max_dim`, the layers come back still
/// compressed ([`DecodedFormat::Bc`]) for a direct GPU upload. Every other path
/// (and all non-DDS formats) yields RGBA8 exactly as [`load_image`] does.
pub fn load_image_opts(path: &Path, opts: DecodeOptions) -> Result<DecodedImage, DecodeError> {
    load_image_inner(path, opts, false)
}

/// Viewer variant of [`load_image_opts`]: HDR JXL sources keep their float
/// range ([`ColorSpace::Pq`], `Float16`). Every other caller gets RGBA8 so
/// batch/clipboard/save never see a half-float buffer.
pub fn load_image_for_viewer(
    path: &Path,
    opts: DecodeOptions,
) -> Result<DecodedImage, DecodeError> {
    load_image_inner(path, opts, true)
}

fn load_image_inner(
    path: &Path,
    opts: DecodeOptions,
    allow_hdr: bool,
) -> Result<DecodedImage, DecodeError> {
    // JPEG XL is not representable in `image::ImageFormat`, so it routes before
    // the `image`/DDS decision. The magic bytes decide; the extension is the
    // fallback for a truncated or damaged header so the error is a decode
    // failure rather than "unknown format".
    if is_jxl(path) {
        return load_jxl(path, allow_hdr);
    }
    if is_jxr(path) {
        return load_jxr(path, allow_hdr);
    }

    let detected = detect_format(path);

    // DDS takes the `image_dds` route whenever the content or (when the magic
    // bytes are silent, e.g. a corrupt header) the extension says DDS: the
    // `image` crate's own DDS decoder is a strict subset (DXT1–DXT5 only).
    if detected == Some(ImageFormat::Dds) {
        return load_dds(path, opts);
    }

    load_generic(path, detected, opts)
}

/// Whether `path` is a JPEG XL file. Accepts both the bare codestream
/// (`FF 0A`) and the ISO BMFF container (`....JXL ....`).
pub fn is_jxl(path: &Path) -> bool {
    const CONTAINER: [u8; 12] = [
        0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
    ];
    let mut head = [0u8; 12];
    let read = std::fs::File::open(path)
        .and_then(|mut file| file.read(&mut head))
        .unwrap_or(0);
    if read >= 2 && head[0] == 0xFF && head[1] == 0x0A {
        return true;
    }
    if read == head.len() && head == CONTAINER {
        return true;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jxl"))
}

/// Whether `path` is a JPEG XR file. JPEG XR uses TIFF-style byte orders:
/// `II BC 01` little-endian or `MM 00 BC` big-endian.
pub fn is_jxr(path: &Path) -> bool {
    const LE: [u8; 4] = [0x49, 0x49, 0xBC, 0x01];
    const BE: [u8; 4] = [0x4D, 0x4D, 0x00, 0xBC];
    let mut head = [0u8; 4];
    let read = std::fs::File::open(path)
        .and_then(|mut file| file.read(&mut head))
        .unwrap_or(0);
    if read == head.len() && (head == LE || head == BE) {
        return true;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jxr"))
}

fn decode_jxr_f32(view: &jxr::JxrView<'_>) -> Result<(Vec<f32>, u32, u32), DecodeError> {
    // The decoder validates source/output formats strictly: an F16 source
    // cannot be asked for F32 output. Convert the decoded half samples here.
    let float16 = matches!(
        view.info().primary.sample_format,
        jxr::SampleFormat::Float16
    );
    let request = if float16 {
        jxr::DecodeRequest::new(jxr::PixelFormat::F16(jxr::ChannelLayout::Rgba))
    } else {
        jxr::DecodeRequest::new(jxr::PixelFormat::F32(jxr::ChannelLayout::Rgba))
    };
    let mut decoder = view.decoder();
    let decoded = decoder
        .decode_oriented(&request)
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let (width, height) = (decoded.decoded_region.w, decoded.decoded_region.h);
    let samples = match decoded.samples {
        jxr::DecodedSamples::F32(samples) => samples,
        jxr::DecodedSamples::F16(samples) => samples
            .into_iter()
            .map(|bits| half::f16::from_bits(bits).to_f32())
            .collect(),
        _ => return Err(DecodeError::InvalidData("JXR float output was not float".into())),
    };
    if samples.len() < width as usize * height as usize * 4 {
        return Err(DecodeError::InvalidData("JXR float output was truncated".into()));
    }
    Ok((samples, width, height))
}

fn decode_jxr_u8(view: &jxr::JxrView<'_>) -> Result<(Vec<u8>, u32, u32), DecodeError> {
    let high_depth = matches!(
        view.info().primary.sample_format,
        jxr::SampleFormat::Unsigned { bits } if bits > 8
    ) || matches!(
        view.info().primary.sample_format,
        jxr::SampleFormat::FixedPoint { bits, .. } if bits > 8
    );
    let request = if high_depth {
        jxr::DecodeRequest::new(jxr::PixelFormat::U16(jxr::ChannelLayout::Rgba))
    } else {
        jxr::DecodeRequest::new(jxr::PixelFormat::U8(jxr::ChannelLayout::Rgba))
    };
    let mut decoder = view.decoder();
    let decoded = decoder
        .decode_oriented(&request)
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let (width, height) = (decoded.decoded_region.w, decoded.decoded_region.h);
    let samples = match decoded.samples {
        jxr::DecodedSamples::U8(samples) => samples,
        jxr::DecodedSamples::U16(samples) => samples
            .into_iter()
            .map(|value| (value as f32 / 65535.0 * 255.0).round() as u8)
            .collect(),
        _ => return Err(DecodeError::InvalidData("JXR byte output was not u8 or u16".into())),
    };
    if samples.len() < width as usize * height as usize * 4 {
        return Err(DecodeError::InvalidData("JXR byte output was truncated".into()));
    }
    Ok((samples, width, height))
}

/// Decode a JPEG XR still. Float sources are scRGB with 1.0 = 80 nits, the
/// Windows Game Bar and NVIDIA App capture convention. The viewer keeps them
/// as `Float16`/`Scrgb`; every other caller gets tonemapped RGBA8.
fn load_jxr(path: &Path, allow_hdr: bool) -> Result<DecodedImage, DecodeError> {
    let bytes = std::fs::read(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let view = jxr::JxrView::parse(&bytes)
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let float = matches!(
        view.info().primary.sample_format,
        jxr::SampleFormat::Float16 | jxr::SampleFormat::Float32
    );

    if float {
        let (rgba, width, height) = decode_jxr_f32(&view)?;
        if allow_hdr {
            let mut bytes = Vec::with_capacity(rgba.len() * 2);
            for component in rgba {
                bytes.extend_from_slice(&half::f16::from_f32(component).to_le_bytes());
            }
            Ok(DecodedImage {
                frames: vec![Frame {
                    layers: vec![bytes],
                    delay: None,
                }],
                width,
                height,
                is_cubemap: false,
                format: DecodedFormat::Float16,
                color_space: ColorSpace::Scrgb,
                icc_lut: None,
                animation: None,
            })
        } else {
            let mut bytes = Vec::with_capacity(rgba.len());
            for px in rgba.as_chunks::<4>().0 {
                for component in &px[..3] {
                    // scRGB 1.0 is 80 nits; bring it to the 203-nit SDR
                    // reference and apply the same Reinhard curve as the shader.
                    let relative = *component * (80.0 / 203.0);
                    let toned = relative / (1.0 + relative);
                    bytes.push((linear_to_srgb_f32(toned).clamp(0.0, 1.0) * 255.0) as u8);
                }
                bytes.push((px[3].clamp(0.0, 1.0) * 255.0) as u8);
            }
            Ok(DecodedImage {
                frames: vec![Frame {
                    layers: vec![bytes],
                    delay: None,
                }],
                width,
                height,
                is_cubemap: false,
                format: DecodedFormat::Rgba8,
                color_space: ColorSpace::Srgb,
                icc_lut: None,
                animation: None,
            })
        }
    } else {
        let (rgba, width, height) = decode_jxr_u8(&view)?;
        Ok(DecodedImage {
            frames: vec![Frame {
                layers: vec![rgba],
                delay: None,
            }],
            width,
            height,
            is_cubemap: false,
            format: DecodedFormat::Rgba8,
            color_space: ColorSpace::Srgb,
            icc_lut: None,
            animation: None,
        })
    }
}

/// JPEG XR HDR save source: linear BT.2020 RGB normalised to `peak_nits`.
fn load_jxr_linear_f32(
    path: &Path,
) -> Result<(Vec<f32>, u32, u32, f32, bool), DecodeError> {
    let bytes = std::fs::read(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let view = jxr::JxrView::parse(&bytes)
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let float = matches!(
        view.info().primary.sample_format,
        jxr::SampleFormat::Float16 | jxr::SampleFormat::Float32
    );
    let (rgba, width, height) = if float {
        decode_jxr_f32(&view)?
    } else {
        let (bytes, width, height) = decode_jxr_u8(&view)?;
        let f32_samples = bytes
            .into_iter()
            .map(|value| value as f32 / 255.0)
            .collect::<Vec<_>>();
        (f32_samples, width, height)
    };

    let mut max_value = 0.0f32;
    for px in rgba.as_chunks::<4>().0 {
        for component in &px[..3] {
            let linear = if float {
                *component
            } else {
                srgb_to_linear_f32(*component)
            };
            max_value = max_value.max(linear);
        }
    }
    let (peak, scale) = if float {
        let peak = (max_value * 80.0).max(1000.0);
        (peak, 80.0 / peak)
    } else {
        (1000.0, 203.0 / 1000.0)
    };

    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in rgba.as_chunks::<4>().0 {
        let convert = |value: f32| {
            let linear = if float {
                value
            } else {
                srgb_to_linear_f32(value)
            };
            linear * scale
        };
        rgb.extend_from_slice(&bt709_to_bt2020([
            convert(px[0]),
            convert(px[1]),
            convert(px[2]),
        ]));
    }
    Ok((rgb, width, height, peak, float))
}


/// Decode a still to linear f32 RGB in BT.2020, normalised so 1.0 equals
/// `peak_nits`. Returns `(rgb, width, height, peak_nits)`.
///
/// This is the HDR save source. JXL PQ sources are decoded through the PQ EOTF;
/// EXR/HDR/float-DDS sources are linear BT.709 at 203 nits white and are
/// matrix-converted and rescaled. Values above the chosen peak do not occur
/// because the peak is derived from the content.
/// Decode the first displayed frame to linear f32 RGB in BT.2020, normalised so
/// 1.0 equals `peak_nits`. See [`load_linear_f32_frame`].
pub fn load_linear_f32(
    path: &Path,
) -> Result<(Vec<f32>, u32, u32, f32, bool), DecodeError> {
    load_linear_f32_frame(path, 0)
}

/// Decode one displayed frame to linear f32 RGB in BT.2020. Only JPEG XL
/// animations use `frame`; every other source is a still and ignores it.
pub fn load_linear_f32_frame(
    path: &Path,
    frame: usize,
) -> Result<(Vec<f32>, u32, u32, f32, bool), DecodeError> {
    if is_jxl(path) {
        return load_jxl_linear_f32(path, frame);
    }
    if is_jxr(path) {
        return load_jxr_linear_f32(path);
    }
    if detect_format(path) == Some(ImageFormat::Dds) {
        return load_dds_linear_f32(path);
    }

    let image =
        ::image::open(path).map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let rgba = image.into_rgba32f();
    let (width, height) = (rgba.width(), rgba.height());
    let raw = rgba.as_raw();
    // 8/16-bit images come out of `into_rgba32f` gamma-encoded; EXR, Radiance
    // HDR and float DDS are already linear. Decode the former before scaling.
    let srgb = detect_format(path)
        .is_some_and(|format| color_space_for_format(Some(format)) == ColorSpace::Srgb);
    let mut white = 0.0f32;
    let mut linear = Vec::with_capacity(raw.len());
    for px in raw.as_chunks::<4>().0 {
        let convert = |value: f32| {
            if srgb {
                srgb_to_linear_f32(value)
            } else {
                value
            }
        };
        let (r, g, b) = (convert(px[0]), convert(px[1]), convert(px[2]));
        white = white.max(r).max(g).max(b);
        linear.extend_from_slice(&[r, g, b]);
    }
    let peak = (white * 203.0).max(1000.0);
    let scale = 203.0 / peak;
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in linear.as_chunks::<3>().0 {
        let converted = bt709_to_bt2020([px[0] * scale, px[1] * scale, px[2] * scale]);
        rgb.extend_from_slice(&converted);
    }
    Ok((rgb, width, height, peak, !srgb))
}

fn load_jxl_linear_f32(
    path: &Path,
    frame: usize,
) -> Result<(Vec<f32>, u32, u32, f32, bool), DecodeError> {
    let file = std::fs::File::open(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let mut image = jxl_oxide::JxlImage::builder()
        .alloc_tracker(jxl_oxide::AllocTracker::with_limit(1usize << 31))
        .read(std::io::BufReader::new(file))
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let pq = image.hdr_type().is_some();
    let scrgb = jxl_linear_float(&image);
    let declared_peak = image.image_header().metadata.tone_mapping.intensity_target;
    image.request_color_encoding(if pq {
        jxl_oxide::EnumColourEncoding::bt2100_pq(jxl_oxide::RenderingIntent::Perceptual)
    } else if scrgb {
        jxl_oxide::EnumColourEncoding::srgb_linear(jxl_oxide::RenderingIntent::Perceptual)
    } else {
        jxl_oxide::EnumColourEncoding::srgb(jxl_oxide::RenderingIntent::Perceptual)
    });

    let indices = jxl_displayed_keyframes(&image);
    let first = indices.get(frame).copied().ok_or_else(|| {
        DecodeError::InvalidData(format!(
            "JPEG XL frame {frame} is past the {}-frame stream",
            indices.len()
        ))
    })?;
    let render = image
        .render_frame(first)
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let mut stream = render.stream();
    let width = stream.width();
    let height = stream.height();
    let channels = stream.channels() as usize;
    if width == 0 || height == 0 || channels == 0 {
        return Err(DecodeError::InvalidData(
            "JPEG XL frame has no pixels".to_owned(),
        ));
    }
    let mut samples = vec![0f32; width as usize * height as usize * channels];
    stream.write_to_buffer(&mut samples);

    let (peak, scale) = if pq {
        let mut peak = if declared_peak.is_finite() && declared_peak > 255.0 {
            declared_peak
        } else {
            1000.0
        };
        let mut max_nits = 0.0f32;
        for px in samples.chunks_exact(channels) {
            for c in &px[..3.min(channels)] {
                max_nits = max_nits.max(pq_eotf_f32(*c) * 10000.0);
            }
        }
        peak = peak.max(max_nits).max(1000.0);
        (peak, 10000.0 / peak)
    } else if scrgb {
        let mut max_value = 0.0f32;
        for px in samples.chunks_exact(channels) {
            for c in &px[..3.min(channels)] {
                max_value = max_value.max(*c);
            }
        }
        let peak = (max_value * 80.0).max(1000.0);
        (peak, 80.0 / peak)
    } else {
        (203.0, 1.0)
    };

    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in samples.chunks_exact(channels) {
        let (r, g, b) = match channels {
            1 => (px[0], px[0], px[0]),
            2 => (px[0], px[0], px[0]),
            _ => (px[0], px[1], px[2]),
        };
        let converted = if pq {
            [
                pq_eotf_f32(r) * scale,
                pq_eotf_f32(g) * scale,
                pq_eotf_f32(b) * scale,
            ]
        } else if scrgb {
            bt709_to_bt2020([r * scale, g * scale, b * scale])
        } else {
            bt709_to_bt2020([
                srgb_to_linear_f32(r) * scale,
                srgb_to_linear_f32(g) * scale,
                srgb_to_linear_f32(b) * scale,
            ])
        };
        rgb.extend_from_slice(&converted);
    }
    Ok((rgb, width, height, peak, pq || scrgb))
}

fn load_dds_linear_f32(
    path: &Path,
) -> Result<(Vec<f32>, u32, u32, f32, bool), DecodeError> {
    let decoded = load_dds(path, DecodeOptions::cpu())?;
    if decoded.format != DecodedFormat::Float16 {
        return Err(DecodeError::UnsupportedFormat(
            "DDS is not a float/HDR source".to_owned(),
        ));
    }
    let layer = decoded
        .frames
        .first()
        .and_then(|frame| frame.layers.first())
        .ok_or_else(|| DecodeError::InvalidData("DDS has no pixel layer".to_owned()))?;
    let (width, height) = (decoded.width, decoded.height);
    let mut white = 0.0f32;
    let mut floats = Vec::with_capacity(width as usize * height as usize * 4);
    for px in layer.as_chunks::<8>().0 {
        let mut channels = [0f32; 4];
        for (i, channel) in channels.iter_mut().enumerate() {
            let bytes = [px[i * 2], px[i * 2 + 1]];
            *channel = half::f16::from_le_bytes(bytes).to_f32();
        }
        white = white.max(channels[0]).max(channels[1]).max(channels[2]);
        floats.extend_from_slice(&channels);
    }
    let peak = (white * 203.0).max(1000.0);
    let scale = 203.0 / peak;
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in floats.as_chunks::<4>().0 {
        let converted = bt709_to_bt2020([px[0] * scale, px[1] * scale, px[2] * scale]);
        rgb.extend_from_slice(&converted);
    }
    Ok((rgb, width, height, peak, true))
}

/// ST 2084 EOTF, 0..1 PQ code -> 0..1 where 1.0 is 10,000 nits.
fn pq_eotf_f32(code: f32) -> f32 {
    const M1: f32 = 0.159_301_76;
    const M2: f32 = 78.843_75;
    const C1: f32 = 0.835_937_5;
    const C2: f32 = 18.851_562;
    const C3: f32 = 18.687_5;
    let e = code.max(0.0).powf(1.0 / M2);
    let num = (e - C1).max(0.0);
    let den = (C2 - C3 * e).max(1e-6);
    (num / den).powf(1.0 / M1)
}

fn srgb_to_linear_f32(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB OETF for a linear value.
fn linear_to_srgb_f32(value: f32) -> f32 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Linear BT.709 -> linear BT.2020 (D65). The gamuts nest, so this only
/// re-expresses the primaries.
fn bt709_to_bt2020(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb;
    [
        0.627_404 * r + 0.329_286 * g + 0.043_313 * b,
        0.069_097 * r + 0.919_54 * g + 0.011_361 * b,
        0.016_391 * r + 0.088_013 * g + 0.895_595 * b,
    ]
}


///
/// SDR sources are converted to sRGB and returned as RGBA8. Wide-range
/// sources (PQ or HLG) are requested as PQ/BT.2020 and kept as half-float
/// (`ColorSpace::Pq`), so the shader can decode them instead of losing the
/// range to an 8-bit path. Animation is not wired into `AnimationStream` yet;
/// an animated JXL shows its first keyframe.
/// Whether a JXL is float linear (the scRGB game-capture convention, where
/// 1.0 is the 80-nit scRGB reference rather than SDR white). `hdr_type()`
/// reports only PQ/HLG, so a linear float JXL otherwise looks like SDR.
pub(crate) fn jxl_linear_float(image: &jxl_oxide::JxlImage) -> bool {
    let metadata = &image.image_header().metadata;
    let float = matches!(
        metadata.bit_depth,
        jxl_oxide::image::BitDepth::FloatSample { .. }
    );
    let linear = matches!(
        &metadata.colour_encoding,
        jxl_oxide::color::ColourEncoding::Enum(encoding)
            if encoding.tf == jxl_oxide::color::TransferFunction::Linear
    );
    float && linear
}

fn load_jxl(path: &Path, allow_hdr: bool) -> Result<DecodedImage, DecodeError> {
    let file = std::fs::File::open(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let mut image = jxl_oxide::JxlImage::builder()
        .alloc_tracker(jxl_oxide::AllocTracker::with_limit(1usize << 31))
        .read(std::io::BufReader::new(file))
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;

    let pq = image.hdr_type().is_some();
    let scrgb = jxl_linear_float(&image);
    let keep_hdr = allow_hdr && (pq || scrgb);
    // A CMYK image needs a real CMS; requesting sRGB asks jxl-oxide to run
    // moxcms/lcms2 before the pixels reach us. PQ is requested as PQ to keep
    // absolute nits; scRGB captures are requested linear so the shader can
    // use their 80-nit reference directly. A non-viewer caller gets SDR.
    image.request_color_encoding(if pq && allow_hdr {
        jxl_oxide::EnumColourEncoding::bt2100_pq(jxl_oxide::RenderingIntent::Perceptual)
    } else if scrgb && allow_hdr {
        jxl_oxide::EnumColourEncoding::srgb_linear(jxl_oxide::RenderingIntent::Perceptual)
    } else {
        jxl_oxide::EnumColourEncoding::srgb(jxl_oxide::RenderingIntent::Perceptual)
    });

    let first = jxl_displayed_keyframes(&image)
        .first()
        .copied()
        .unwrap_or(0);
    let render = image
        .render_frame(first)
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let mut stream = render.stream();
    let width = stream.width();
    let height = stream.height();
    let channels = stream.channels() as usize;
    if width == 0 || height == 0 || channels == 0 {
        return Err(DecodeError::InvalidData(
            "JPEG XL frame has no pixels".to_owned(),
        ));
    }

    let mut samples = vec![0f32; width as usize * height as usize * channels];
    stream.write_to_buffer(&mut samples);

    let pixels = width as usize * height as usize;
    if keep_hdr {
        let mut bytes = Vec::with_capacity(pixels * 8);
        for px in samples.chunks_exact(channels) {
            let (r, g, b, a) = match channels {
                1 => (px[0], px[0], px[0], 1.0),
                2 => (px[0], px[0], px[0], px[1]),
                3 => (px[0], px[1], px[2], 1.0),
                _ => (px[0], px[1], px[2], px[3]),
            };
            for component in [r, g, b, a] {
                bytes.extend_from_slice(&half::f16::from_f32(component).to_le_bytes());
            }
        }
        Ok(DecodedImage {
            frames: vec![Frame {
                layers: vec![bytes],
                delay: None,
            }],
            width,
            height,
            is_cubemap: false,
            format: DecodedFormat::Float16,
            color_space: if pq {
                ColorSpace::Pq
            } else {
                ColorSpace::Scrgb
            },
            icc_lut: None,
            animation: None,
        })
    } else {
        let mut bytes = Vec::with_capacity(pixels * 4);
        for px in samples.chunks_exact(channels) {
            let (r, g, b, a) = match channels {
                1 => (px[0], px[0], px[0], 1.0),
                2 => (px[0], px[0], px[0], px[1]),
                3 => (px[0], px[1], px[2], 1.0),
                _ => (px[0], px[1], px[2], px[3]),
            };
            for component in [r, g, b, a] {
                bytes.push((component.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
        }
        Ok(DecodedImage {
            frames: vec![Frame {
                layers: vec![bytes],
                delay: None,
            }],
            width,
            height,
            is_cubemap: false,
            format: DecodedFormat::Rgba8,
            color_space: ColorSpace::Srgb,
            icc_lut: None,
            animation: None,
        })
    }
}

/// The format a file is decoded/probed as: the sniffed magic bytes when they
/// identify one, else the extension (TGA carries no header magic, so only the
/// extension can name it). `None` when neither decides — the generic path then
/// fails with today's unsupported-format classification.
pub fn detect_format(path: &Path) -> Option<ImageFormat> {
    if let Some(format) = sniff_format(path) {
        return Some(format);
    }
    let extension = path.extension().and_then(|e| e.to_str())?;
    ImageFormat::from_extension(extension)
}

/// Sniff a file's format from its first bytes (`image`'s magic-byte table,
/// which covers every format Photon reads except TGA). `None` when the file
/// cannot be opened or carries no recognised signature.
pub fn sniff_format(path: &Path) -> Option<ImageFormat> {
    let file = std::fs::File::open(path).ok()?;
    let reader = std::io::BufReader::new(file);
    ::image::ImageReader::new(reader)
        .with_guessed_format()
        .ok()?
        .format()
}

/// Decode a non-DDS file through the `image` crate. `format` is the detected
/// format (see [`detect_format`]); `None` falls back to an in-stream guess,
/// which leaves the format unset and fails the decoder — the unsupported-
/// format classification for genuinely unknown bytes.
fn load_generic(
    path: &Path,
    format: Option<ImageFormat>,
    opts: DecodeOptions,
) -> Result<DecodedImage, DecodeError> {
    let file = std::fs::File::open(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let reader = std::io::BufReader::new(file);

    let img_reader = match format {
        Some(format) => ::image::ImageReader::with_format(reader, format),
        None => ::image::ImageReader::new(reader)
            .with_guessed_format()
            .map_err(|e| DecodeError::UnknownFormat(e.to_string()))?,
    };

    // A failed animation parse falls back to the still path below, which also
    // keeps 16-bit APNG and other still-only PNG variants working.
    let detected = img_reader.format();
    if let Some(decoded) = load_animation(path, detected, opts) {
        return Ok(decoded);
    }

    let mut decoder = match img_reader.into_decoder() {
        Ok(decoder) => decoder,
        Err(first) => {
            // The extension may lie (a PNG saved as .tga, or the reverse);
            // retry once with the content's own format when it differs.
            let sniffed = reader_for(path, None).ok().and_then(|r| r.format());
            match sniffed.filter(|f| Some(*f) != format) {
                Some(format) => reader_for(path, Some(format))
                    .and_then(|r| {
                        r.into_decoder()
                            .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))
                    })
                    .map_err(|_| DecodeError::UnsupportedFormat(first.to_string()))?,
                None => return Err(DecodeError::UnsupportedFormat(first.to_string())),
            }
        }
    };

    // Exif orientation (roadmap §3). A missing or malformed EXIF block must
    // never fail an otherwise-decodable image, so an orientation error falls
    // back to `NoTransforms` and we decode the pixels as-is.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);

    let mut img = ::image::DynamicImage::from_decoder(decoder)
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    img.apply_orientation(orientation);

    let (w, h) = (img.width(), img.height());
    let color_space = color_space_for_format(detected);

    // Linear-light sources (EXR/HDR) decode to f32; keep the HDR range as
    // half-float rather than clamping it through 8-bit.
    let (layers, format) = if color_space == ColorSpace::Linear {
        let rgba = img.into_rgba32f();
        (vec![pack_f16_rgba(rgba.as_raw())], DecodedFormat::Float16)
    } else {
        (vec![img.to_rgba8().into_raw()], DecodedFormat::Rgba8)
    };

    Ok(DecodedImage {
        frames: vec![Frame {
            layers,
            delay: None,
        }],
        width: w,
        height: h,
        is_cubemap: false,
        format,
        color_space,
        icc_lut: None,
        animation: None,
    })
}

/// One decoded animation frame as it leaves the decoder, before it becomes a
/// [`Frame`]. `rgba` holds [`AnimationStream::format`] bytes per pixel: RGBA8,
/// or half-float RGBA when the stream is HDR.
pub struct StreamFrame {
    pub rgba: Vec<u8>,
    pub delay: Duration,
    pub width: u32,
    pub height: u32,
}

/// Raw frame before the stream's caps and size checks.
struct RawFrame {
    data: Vec<u8>,
    delay: Duration,
    width: u32,
    height: u32,
}

enum AnimationSource {
    Image(Box<dyn Iterator<Item = ::image::ImageResult<::image::Frame>>>),
    Jxl(Box<JxlAnimationSource>),
}

struct JxlAnimationSource {
    image: jxl_oxide::JxlImage,
    /// Keyframe indices that display a frame, in presentation order.
    indices: Vec<usize>,
    next: usize,
    seconds_per_tick: f64,
    hdr: bool,
}

/// A pull-based animation decoder. The loader worker holds one to deliver the
/// first frame and then stream the rest; the non-streaming decoders drain it.
pub struct AnimationStream {
    source: AnimationSource,
    loop_count: LoopCount,
    orientation: Orientation,
    /// Bytes per pixel and colour space of every frame on this stream.
    pub format: DecodedFormat,
    pub color_space: ColorSpace,
    width: u32,
    height: u32,
    frames_read: usize,
    bytes: usize,
    peeked: Option<RawFrame>,
    /// Decode stopped at a cap or a later frame failed; the prefix is usable.
    pub truncated: bool,
    /// Apply the frame/byte caps. The windowed worker turns this off because
    /// it discards frames as it goes; one-shot callers keep it on.
    limited: bool,
    done: bool,
}

impl AnimationStream {
    pub fn loop_count(&self) -> LoopCount {
        self.loop_count
    }

    /// Frames yielded so far.
    pub fn frames_read(&self) -> usize {
        self.frames_read
    }

    /// Disable the one-shot frame/byte caps. Only the windowed playback path
    /// uses this: it never keeps more than one window, so total frames do not
    /// translate into memory.
    pub fn set_limited(&mut self, limited: bool) {
        self.limited = limited;
    }

    /// Total frames when the decoder knows them without reaching the end. JXL
    /// enumerates displayed keyframes up front; GIF/APNG/WebP do not.
    pub fn total_frames(&self) -> Option<usize> {
        match &self.source {
            AnimationSource::Jxl(source) => Some(source.indices.len()),
            AnimationSource::Image(_) => None,
        }
    }

    /// Decode the next frame under the frame/byte budget. `None` means the
    /// stream ended or a cap was reached (`truncated` says which).
    pub fn next_frame(&mut self) -> Option<Result<StreamFrame, DecodeError>> {
        if self.done {
            return None;
        }
        let item = match self.peeked.take() {
            Some(raw) => Some(Ok(raw)),
            None => self.pull_raw(),
        };
        let raw = match item {
            Some(Ok(raw)) => raw,
            Some(Err(e)) => {
                if self.frames_read == 0 {
                    return Some(Err(e));
                }
                log::warn!(
                    "Animation frame decode failed after {} frame(s): {}",
                    self.frames_read,
                    e
                );
                self.truncated = true;
                self.done = true;
                return None;
            }
            None => {
                self.done = true;
                return None;
            }
        };

        let len = raw.data.len();

        // Always keep the first frame; a later frame that would overflow the
        // budget is dropped and marks the stream truncated.
        if self.limited
            && self.frames_read > 0
            && (self.frames_read >= MAX_ANIMATION_FRAMES
                || self.bytes.saturating_add(len) > MAX_ANIMATION_BYTES)
        {
            self.truncated = true;
            self.done = true;
            return None;
        }
        if self.frames_read == 0 {
            self.width = raw.width;
            self.height = raw.height;
        } else if (raw.width, raw.height) != (self.width, self.height) {
            log::warn!(
                "Animation frame size changed to {}x{}; stopping",
                raw.width,
                raw.height
            );
            self.truncated = true;
            self.done = true;
            return None;
        }

        self.frames_read += 1;
        self.bytes = self.bytes.saturating_add(len);
        Some(Ok(StreamFrame {
            rgba: raw.data,
            delay: raw.delay,
            width: raw.width,
            height: raw.height,
        }))
    }

    fn pull_raw(&mut self) -> Option<Result<RawFrame, DecodeError>> {
        match &mut self.source {
            AnimationSource::Image(frames) => {
                let frame = match frames.next()? {
                    Ok(frame) => frame,
                    Err(e) => return Some(Err(DecodeError::UnsupportedFormat(e.to_string()))),
                };
                let delay = Duration::from(frame.delay());
                let (data, width, height) = orient_rgba(frame.into_buffer(), self.orientation);
                Some(Ok(RawFrame {
                    data,
                    delay,
                    width,
                    height,
                }))
            }
            AnimationSource::Jxl(source) => source.next(),
        }
    }

    /// Decode one frame into the peek slot, so a caller can tell an animation
    /// from a still without losing that frame. Only valid on a fresh stream.
    pub fn peek_more(&mut self) -> bool {
        if self.peeked.is_some() {
            return true;
        }
        if self.done {
            return false;
        }
        match self.pull_raw() {
            Some(Ok(frame)) => {
                self.peeked = Some(frame);
                true
            }
            Some(Err(e)) => {
                log::warn!("Animation peek failed: {}", e);
                self.truncated = true;
                self.done = true;
                false
            }
            None => {
                self.done = true;
                false
            }
        }
    }
}

impl JxlAnimationSource {
    fn next(&mut self) -> Option<Result<RawFrame, DecodeError>> {
        let index = *self.indices.get(self.next)?;
        self.next += 1;
        let render = match self.image.render_frame(index) {
            Ok(render) => render,
            Err(e) => return Some(Err(DecodeError::UnsupportedFormat(e.to_string()))),
        };
        let delay = Duration::from_secs_f64(render.duration() as f64 * self.seconds_per_tick);
        let mut stream = render.stream();
        let (width, height) = (stream.width(), stream.height());
        let channels = stream.channels() as usize;
        if width == 0 || height == 0 || channels == 0 {
            return Some(Err(DecodeError::InvalidData(
                "JPEG XL animation frame has no pixels".into(),
            )));
        }
        let mut samples = vec![0.0f32; width as usize * height as usize * channels];
        let written = stream.write_to_buffer(&mut samples);
        if written < samples.len() {
            return Some(Err(DecodeError::InvalidData(
                "JPEG XL animation frame was truncated".into(),
            )));
        }
        let data = pack_animation_samples(&samples, channels, self.hdr);
        Some(Ok(RawFrame {
            data,
            delay,
            width,
            height,
        }))
    }
}

fn pack_animation_samples(samples: &[f32], channels: usize, hdr: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() / channels * if hdr { 8 } else { 4 });
    for px in samples.chunks_exact(channels) {
        let (r, g, b, a) = match channels {
            1 => (px[0], px[0], px[0], 1.0),
            2 => (px[0], px[0], px[0], px[1]),
            3 => (px[0], px[1], px[2], 1.0),
            _ => (px[0], px[1], px[2], px[3]),
        };
        for component in [r, g, b, a] {
            if hdr {
                out.extend_from_slice(&half::f16::from_f32(component).to_le_bytes());
            } else {
                out.push((component.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
    }
    out
}

/// Keyframe indices that display a frame, in presentation order. Reference
/// and LF keyframes are decode dependencies, not animation frames.
fn jxl_displayed_keyframes(image: &jxl_oxide::JxlImage) -> Vec<usize> {
    (0..image.num_loaded_keyframes())
        .filter(|index| {
            image
                .frame_header(*index)
                .is_some_and(|header| header.frame_type.is_normal_frame())
        })
        .collect()
}

/// Whether a JPEG XL file declares animation in its header. Cheap enough for
/// the render thread: parsing stops before frame data.
pub(crate) fn jxl_has_animation_header(path: &Path) -> bool {
    let Ok(image) = jxl_oxide::JxlImage::builder().open(path) else {
        return false;
    };
    image.image_header().metadata.animation.is_some()
}

/// Whether a JPEG XL file carries more than one displayed frame. A preload of
/// an animated JXL is cached as its still frame 0, so the cache-hit path needs
/// this to start the animation worker.
pub(crate) fn jxl_has_animation(path: &Path) -> bool {
    if !jxl_has_animation_header(path) {
        return false;
    }
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(image) = jxl_oxide::JxlImage::builder().read(std::io::BufReader::new(file)) else {
        return false;
    };
    jxl_displayed_keyframes(&image).len() > 1
}

fn open_jxl_animation(path: &Path) -> Option<AnimationStream> {
    let file = std::fs::File::open(path).ok()?;
    let mut image = jxl_oxide::JxlImage::builder()
        .alloc_tracker(jxl_oxide::AllocTracker::with_limit(1usize << 31))
        .read(std::io::BufReader::new(file))
        .map_err(|e| log::debug!("JXL animation parse failed for {:?}: {}", path, e))
        .ok()?;
    let animation = image.image_header().metadata.animation.as_ref()?;
    let (tps_numerator, tps_denominator, num_loops) = (
        animation.tps_numerator,
        animation.tps_denominator,
        animation.num_loops,
    );
    let indices = jxl_displayed_keyframes(&image);
    if indices.len() < 2 {
        return None;
    }
    let pq = image.hdr_type().is_some();
    let scrgb = jxl_linear_float(&image);
    image.request_color_encoding(if pq {
        jxl_oxide::EnumColourEncoding::bt2100_pq(jxl_oxide::RenderingIntent::Perceptual)
    } else if scrgb {
        jxl_oxide::EnumColourEncoding::srgb_linear(jxl_oxide::RenderingIntent::Perceptual)
    } else {
        jxl_oxide::EnumColourEncoding::srgb(jxl_oxide::RenderingIntent::Perceptual)
    });
    let tps = if tps_denominator > 0 {
        tps_numerator as f64 / tps_denominator as f64
    } else {
        10.0
    };
    let seconds_per_tick = if tps > 0.0 { 1.0 / tps } else { 0.1 };
    let loop_count = if num_loops == 0 {
        LoopCount::Infinite
    } else {
        LoopCount::Finite(num_loops)
    };
    let hdr = pq || scrgb;
    Some(AnimationStream {
        source: AnimationSource::Jxl(Box::new(JxlAnimationSource {
            image,
            indices,
            next: 0,
            seconds_per_tick,
            hdr,
        })),
        loop_count,
        orientation: Orientation::NoTransforms,
        format: if hdr {
            DecodedFormat::Float16
        } else {
            DecodedFormat::Rgba8
        },
        color_space: if pq {
            ColorSpace::Pq
        } else if scrgb {
            ColorSpace::Scrgb
        } else {
            ColorSpace::Srgb
        },
        width: 0,
        height: 0,
        frames_read: 0,
        bytes: 0,
        peeked: None,
        truncated: false,
        limited: true,
        done: false,
    })
}

/// Decode one JPEG XL frame to SDR RGBA8 for copy/save. The animation stream
/// may be half-float PQ or scRGB; those callers still need 8-bit bytes.
fn load_jxl_frame_rgba8(path: &Path, target: usize) -> Result<(Vec<u8>, u32, u32), DecodeError> {
    let file = std::fs::File::open(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let mut image = jxl_oxide::JxlImage::builder()
        .read(std::io::BufReader::new(file))
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    // Frame 0 of a still is the only frame; animated files carry one keyframe
    // per displayed frame.
    let indices = jxl_displayed_keyframes(&image);
    let Some(&keyframe) = indices.get(target) else {
        return Err(DecodeError::InvalidData(format!(
            "JPEG XL frame {target} is past the {}-frame stream",
            indices.len()
        )));
    };
    image.request_color_encoding(jxl_oxide::EnumColourEncoding::srgb(
        jxl_oxide::RenderingIntent::Perceptual,
    ));
    let render = image
        .render_frame(keyframe)
        .map_err(|e| DecodeError::UnsupportedFormat(e.to_string()))?;
    let mut stream = render.stream();
    let (width, height) = (stream.width(), stream.height());
    let channels = stream.channels() as usize;
    if width == 0 || height == 0 || channels == 0 {
        return Err(DecodeError::InvalidData(
            "JPEG XL frame has no pixels".into(),
        ));
    }
    let mut samples = vec![0.0f32; width as usize * height as usize * channels];
    let written = stream.write_to_buffer(&mut samples);
    if written < samples.len() {
        return Err(DecodeError::InvalidData(
            "JPEG XL frame was truncated".into(),
        ));
    }
    Ok((
        pack_animation_samples(&samples, channels, false),
        width,
        height,
    ))
}

/// Open an animation-capable file as a pull-based frame stream. Returns `None`
/// when the format carries no animation or the header is unreadable; the
/// caller then falls back to the still decoder.
pub fn open_animation(path: &Path) -> Option<AnimationStream> {
    if is_jxl(path) {
        return open_jxl_animation(path);
    }
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    let format = format_for(path, extension.as_deref())?;
    open_animation_format(path, format)
}

fn open_animation_format(path: &Path, format: ImageFormat) -> Option<AnimationStream> {
    let file = std::fs::File::open(path).ok()?;
    let reader = std::io::BufReader::new(file);

    let (frames, loop_count, orientation): (
        Box<dyn Iterator<Item = ::image::ImageResult<::image::Frame>>>,
        LoopCount,
        Orientation,
    ) = match format {
        ImageFormat::Gif => {
            let decoder = ::image::codecs::gif::GifDecoder::new(reader)
                .map_err(|e| log::debug!("GIF animation parse failed for {:?}: {}", path, e))
                .ok()?;
            let loop_count = LoopCount::from(decoder.loop_count());
            (
                Box::new(decoder.into_frames()),
                loop_count,
                Orientation::NoTransforms,
            )
        }
        ImageFormat::WebP => {
            let mut decoder = ::image::codecs::webp::WebPDecoder::new(reader)
                .map_err(|e| log::debug!("WebP animation parse failed for {:?}: {}", path, e))
                .ok()?;
            if !decoder.has_animation() {
                return None;
            }
            let loop_count = LoopCount::from(decoder.loop_count());
            // Animated WebP carries Exif at file level; every frame is rotated
            // the same way, so the dimensions stay consistent.
            let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
            (Box::new(decoder.into_frames()), loop_count, orientation)
        }
        ImageFormat::Png => {
            let decoder = ::image::codecs::png::PngDecoder::new(reader)
                .map_err(|e| log::debug!("PNG animation parse failed for {:?}: {}", path, e))
                .ok()?;
            if !decoder.is_apng().unwrap_or(false) {
                return None;
            }
            let decoder = decoder
                .apng()
                .map_err(|e| log::debug!("APNG parse failed for {:?}: {}", path, e))
                .ok()?;
            let loop_count = LoopCount::from(decoder.loop_count());
            (
                Box::new(decoder.into_frames()),
                loop_count,
                Orientation::NoTransforms,
            )
        }
        _ => return None,
    };

    Some(AnimationStream {
        source: AnimationSource::Image(frames),
        loop_count,
        orientation,
        format: DecodedFormat::Rgba8,
        color_space: ColorSpace::Srgb,
        width: 0,
        height: 0,
        frames_read: 0,
        bytes: 0,
        peeked: None,
        truncated: false,
        limited: true,
        done: false,
    })
}

/// Decode one frame by absolute index without keeping the list. Used by
/// copy/save when the frame is outside the resident window. GIF/APNG/WebP are
/// sequential, so reaching frame N decodes the prefix and drops it.
pub fn load_frame(path: &Path, target: usize) -> Result<(Vec<u8>, u32, u32), DecodeError> {
    if is_jxl(path) {
        return load_jxl_frame_rgba8(path, target);
    }
    if let Some(mut stream) = open_animation(path) {
        // Copy decodes one frame at a time; the one-shot total cap would
        // reject frames deep into a long animation.
        stream.set_limited(false);
        let mut index = 0usize;
        while let Some(item) = stream.next_frame() {
            let frame = item?;
            if index == target {
                return Ok((frame.rgba, frame.width, frame.height));
            }
            index += 1;
        }
        return Err(DecodeError::InvalidData(format!(
            "frame {} not found (stream ended after {})",
            target,
            stream.frames_read()
        )));
    }

    let decoded = load_image_opts(path, DecodeOptions::cpu())?;
    let frame = decoded
        .frames
        .first()
        .ok_or_else(|| DecodeError::InvalidData("decoded image has no frames".to_string()))?;
    let layer = frame
        .layers
        .first()
        .ok_or_else(|| DecodeError::InvalidData("decoded image has no layers".to_string()))?;
    Ok((layer.clone(), decoded.width, decoded.height))
}

/// Decode a whole animation (or its first frame) into [`DecodedImage`]. The
/// non-viewer callers use this; the loader worker streams with
/// [`open_animation`] instead.
fn load_animation(
    path: &Path,
    format: Option<ImageFormat>,
    opts: DecodeOptions,
) -> Option<DecodedImage> {
    let mut stream = open_animation_format(path, format?)?;
    let first = match stream.next_frame()? {
        Ok(frame) => frame,
        Err(e) => {
            log::debug!("Animation decode failed for {:?}: {}", path, e);
            return None;
        }
    };

    if opts.animation == AnimationMode::FirstFrameOnly {
        let more = stream.peek_more();
        let animation = more.then_some(AnimationInfo {
            loop_count: stream.loop_count(),
            truncated: false,
            incomplete: true,
            streaming: false,
            total_frames: None,
        });
        return Some(DecodedImage {
            frames: vec![Frame {
                layers: vec![first.rgba],
                delay: animation.is_some().then_some(first.delay),
            }],
            width: first.width,
            height: first.height,
            is_cubemap: false,
            format: DecodedFormat::Rgba8,
            color_space: ColorSpace::Srgb,
            icc_lut: None,
            animation,
        });
    }

    let (width, height) = (first.width, first.height);
    let mut raw_frames = vec![first];
    let mut truncated = stream.truncated;
    while let Some(item) = stream.next_frame() {
        match item {
            Ok(frame) => raw_frames.push(frame),
            Err(e) => {
                log::warn!(
                    "Animation frame decode failed after {} frame(s): {}",
                    raw_frames.len(),
                    e
                );
                truncated = true;
                break;
            }
        }
    }
    truncated |= stream.truncated;

    let animation = if raw_frames.len() > 1 || truncated {
        Some(AnimationInfo {
            loop_count: stream.loop_count(),
            truncated,
            incomplete: false,
            streaming: false,
            total_frames: (!truncated).then_some(raw_frames.len()),
        })
    } else {
        None
    };
    let frames: Vec<Frame> = raw_frames
        .into_iter()
        .map(|frame| Frame {
            layers: vec![frame.rgba],
            delay: animation.is_some().then_some(frame.delay),
        })
        .collect();

    Some(DecodedImage {
        frames,
        width,
        height,
        is_cubemap: false,
        format: DecodedFormat::Rgba8,
        color_space: ColorSpace::Srgb,
        icc_lut: None,
        animation,
    })
}

/// Apply an Exif orientation to one animation frame and return the packed
/// RGBA bytes plus the (possibly swapped) dimensions.
fn orient_rgba(buffer: ::image::RgbaImage, orientation: Orientation) -> (Vec<u8>, u32, u32) {
    if orientation == Orientation::NoTransforms {
        let (w, h) = buffer.dimensions();
        return (buffer.into_raw(), w, h);
    }
    let mut image = ::image::DynamicImage::ImageRgba8(buffer);
    image.apply_orientation(orientation);
    let (w, h) = (image.width(), image.height());
    (image.to_rgba8().into_raw(), w, h)
}

/// Pack interleaved f32 RGBA into little-endian `f16` bytes — the layout
/// [`DecodedFormat::Float16`] carries and an `Rgba16Float` texture uploads.
fn pack_f16_rgba(pixels: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 2);
    for &component in pixels {
        out.extend_from_slice(&half::f16::from_f32(component).to_le_bytes());
    }
    out
}

/// The colour space an `image`-crate format carries. Radiance HDR and OpenEXR
/// are linear-light; every other format Photon reads is display-encoded sRGB.
/// The sniffed format decides, not the file name, so a renamed EXR keeps its
/// HDR range.
fn color_space_for_format(format: Option<ImageFormat>) -> ColorSpace {
    match format {
        Some(ImageFormat::OpenExr | ImageFormat::Hdr) => ColorSpace::Linear,
        _ => ColorSpace::Srgb,
    }
}

/// Decode a `.dds` file via `image_dds`. Covers DXT1–DXT5, BC4, BC5 (ATI2/BC5U),
/// BC7, and uncompressed variants — a strict superset of `image`'s built-in
/// DDS decoder, which rejects everything past DXT5 / the legacy FourCC set.
///
/// Every layer (cubemap face or array entry) is decoded; the layers are
/// stacked vertically inside the file by `image_dds`, so we split the stack
/// back into per-face buffers here.
fn load_dds(path: &Path, opts: DecodeOptions) -> Result<DecodedImage, DecodeError> {
    let file = std::fs::File::open(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let dds = image_dds::ddsfile::Dds::read(file)
        .map_err(|e| DecodeError::InvalidData(format!("Failed to read DDS header: {}", e)))?;

    let layer_count = dds_layer_count(&dds).min(MAX_DECODED_LAYERS);
    let (w, h) = (dds.get_width(), dds.get_height());
    let is_cubemap = dds_is_cubemap(&dds);
    let color_space = dds_color_space(&dds);

    // Native path: keep the compressed mip-0 surfaces for direct GPU upload when
    // the format is a supported BC layout, the caller allows it, and the image
    // fits one texture. Chunking can't slice a compressed stream on a block
    // boundary, so anything over the limit falls through to the CPU path.
    if opts.allow_bc
        && w > 0
        && h > 0
        && w <= opts.max_dim
        && h <= opts.max_dim
        && let Some(kind) = dds.get_dxgi_format().and_then(dxgi_bc_kind)
    {
        let surface = image_dds::Surface::from_dds(&dds)
            .map_err(|e| DecodeError::InvalidData(format!("DDS surface error: {}", e)))?;
        let mut layers = Vec::with_capacity(layer_count as usize);
        for layer in 0..layer_count {
            let data = surface.get(layer, 0, 0).ok_or_else(|| {
                DecodeError::InvalidData(format!("DDS layer {} mip 0 missing", layer))
            })?;
            layers.push(data.to_vec());
        }
        return Ok(DecodedImage {
            frames: vec![Frame {
                layers,
                delay: None,
            }],
            width: w,
            height: h,
            is_cubemap,
            format: DecodedFormat::Bc(kind),
            color_space,
            icc_lut: None,
            animation: None,
        });
    }

    // Float path: BC6H and uncompressed float formats decode to f32 and are kept
    // as half-float so the HDR range survives (mip 0, all layers).
    if dds.get_dxgi_format().is_some_and(dxgi_is_float) {
        let img =
            image_dds::SurfaceRgba32Float::decode_layers_mipmaps_dds(&dds, 0..layer_count, 0..1)
                .map_err(|e| DecodeError::InvalidData(format!("DDS float decode failed: {}", e)))?
                .into_image()
                .map_err(|e| DecodeError::InvalidData(format!("DDS float decode failed: {}", e)))?;

        let layer_floats = (w as usize) * (h as usize) * 4;
        let raw = img.into_raw();
        if layer_floats == 0 || raw.len() % layer_floats != 0 {
            return Err(DecodeError::InvalidData(format!(
                "DDS float decode produced {} components, not a multiple of {}x{}x4",
                raw.len(),
                w,
                h
            )));
        }
        let layers = raw.chunks_exact(layer_floats).map(pack_f16_rgba).collect();
        return Ok(DecodedImage {
            frames: vec![Frame {
                layers,
                delay: None,
            }],
            width: w,
            height: h,
            is_cubemap,
            format: DecodedFormat::Float16,
            color_space,
            icc_lut: None,
            animation: None,
        });
    }

    // CPU fallback.
    let img = image_dds::SurfaceRgba8::decode_layers_mipmaps_dds(&dds, 0..layer_count, 0..1)
        .map_err(|e| DecodeError::InvalidData(format!("DDS decode failed: {}", e)))?
        .into_image()
        .map_err(|e| DecodeError::InvalidData(format!("DDS decode failed: {}", e)))?;

    // The decoded image stacks all layers vertically, so its reported height
    // is count × face-height; the true per-layer dimensions are in the header.
    let layer_bytes = (w as usize) * (h as usize) * 4;
    let raw = img.into_raw();
    if layer_bytes == 0 || raw.len() % layer_bytes != 0 {
        return Err(DecodeError::InvalidData(format!(
            "DDS decode produced {} bytes, not a multiple of {}x{}x4",
            raw.len(),
            w,
            h
        )));
    }
    let layers = raw.chunks_exact(layer_bytes).map(<[u8]>::to_vec).collect();

    Ok(DecodedImage {
        frames: vec![Frame {
            layers,
            delay: None,
        }],
        width: w,
        height: h,
        is_cubemap,
        format: DecodedFormat::Rgba8,
        color_space,
        icc_lut: None,
        animation: None,
    })
}

/// The colour space of a DDS's stored bytes: an `*_sRGB` DXGI format (which the
/// legacy DXT FourCCs map to) is display-encoded; everything else — non-sRGB BC,
/// uncompressed UNORM, float — is treated as linear-light.
fn dds_color_space(dds: &image_dds::ddsfile::Dds) -> ColorSpace {
    match dds.get_dxgi_format() {
        Some(f) if is_srgb_dxgi(f) => ColorSpace::Srgb,
        _ => ColorSpace::Linear,
    }
}

fn is_srgb_dxgi(format: image_dds::ddsfile::DxgiFormat) -> bool {
    use image_dds::ddsfile::DxgiFormat::*;
    matches!(
        format,
        BC1_UNorm_sRGB | BC2_UNorm_sRGB | BC3_UNorm_sRGB | BC7_UNorm_sRGB
    )
}

/// True for DXGI formats that carry float (or BC6H HDR) samples: these take the
/// `Rgba16Float` path rather than the 8-bit one. Depth/stencil float formats are
/// excluded — they are not colour images.
fn dxgi_is_float(format: image_dds::ddsfile::DxgiFormat) -> bool {
    use image_dds::ddsfile::DxgiFormat::*;
    matches!(
        format,
        R32G32B32A32_Float
            | R32G32B32_Float
            | R16G16B16A16_Float
            | R32G32_Float
            | R11G11B10_Float
            | R16G16_Float
            | R32_Float
            | R16_Float
            | BC6H_UF16
            | BC6H_SF16
    )
}

/// Map a DXGI format to the BC layout we can upload directly. `Bc6h`/float and
/// typeless formats return `None` (they fall back to the CPU decode).
fn dxgi_bc_kind(format: image_dds::ddsfile::DxgiFormat) -> Option<BcKind> {
    use image_dds::ddsfile::DxgiFormat::*;
    Some(match format {
        BC1_UNorm | BC1_UNorm_sRGB => BcKind::Bc1,
        BC2_UNorm | BC2_UNorm_sRGB => BcKind::Bc2,
        BC3_UNorm | BC3_UNorm_sRGB => BcKind::Bc3,
        BC4_UNorm => BcKind::Bc4Unorm,
        BC4_SNorm => BcKind::Bc4Snorm,
        BC5_UNorm => BcKind::Bc5Unorm,
        BC5_SNorm => BcKind::Bc5Snorm,
        BC7_UNorm | BC7_UNorm_sRGB => BcKind::Bc7,
        _ => return None,
    })
}

/// True for legacy (`caps2`) and DXGI (`misc_flag`) cubemaps.
fn dds_is_cubemap(dds: &image_dds::ddsfile::Dds) -> bool {
    dds.header
        .caps2
        .contains(image_dds::ddsfile::Caps2::CUBEMAP)
        || dds
            .header10
            .as_ref()
            .is_some_and(|h| h.misc_flag == image_dds::ddsfile::MiscFlag::TEXTURECUBE)
}

/// Number of array layers in the DDS, matching `image_dds`'s interpretation:
/// DXGI cubemaps report `array_size * 6`, legacy cubemaps 6, everything else
/// its array size.
fn dds_layer_count(dds: &image_dds::ddsfile::Dds) -> u32 {
    let dxgi_cube = dds
        .header10
        .as_ref()
        .is_some_and(|h| h.misc_flag == image_dds::ddsfile::MiscFlag::TEXTURECUBE);
    let count = dds.get_num_array_layers().max(1);
    if dxgi_cube { count * 6 } else { count }
}

/// Dimensions of `size` at mipmap `level` (the GPU rule: halve and clamp at 1).
pub(crate) fn mip_dimension(size: u32, level: usize) -> u32 {
    size.checked_shr(level as u32).unwrap_or(0).max(1)
}

/// Mipmap levels declared by a DDS header, read without decoding any pixels.
/// `None` when the file is missing, unreadable or not a DDS.
pub(crate) fn dds_mip_count(path: &Path) -> Option<usize> {
    let file = std::fs::File::open(path).ok()?;
    let dds = image_dds::ddsfile::Dds::read(file).ok()?;
    Some(dds.get_num_mipmap_levels() as usize)
}

/// Decode every array layer of a DDS at one mipmap level to a single-frame
/// [`DecodedImage`] (RGBA8, or half-float for float/BC6H sources). Used by the
/// texture sidebar to display and thumbnail non-zero mips; the native BC
/// upload stays a mip-0-only path.
pub fn load_dds_mip(path: &Path, mip: usize) -> Result<DecodedImage, DecodeError> {
    let file = std::fs::File::open(path).map_err(|e| DecodeError::FileNotFound(e.to_string()))?;
    let dds = image_dds::ddsfile::Dds::read(file)
        .map_err(|e| DecodeError::InvalidData(format!("Failed to read DDS header: {}", e)))?;

    let mips = dds.get_num_mipmap_levels() as usize;
    if mip >= mips {
        return Err(DecodeError::InvalidData(format!(
            "mip level {} not found (header declares {})",
            mip, mips
        )));
    }
    let layer_count = dds_layer_count(&dds).min(MAX_DECODED_LAYERS);
    let (w, h) = (dds.get_width(), dds.get_height());
    let (mw, mh) = (mip_dimension(w, mip), mip_dimension(h, mip));
    if mw == 0 || mh == 0 {
        return Err(DecodeError::InvalidData("DDS has zero extent".to_string()));
    }
    let is_cubemap = dds_is_cubemap(&dds);
    let color_space = dds_color_space(&dds);

    if dds.get_dxgi_format().is_some_and(dxgi_is_float) {
        let img = image_dds::SurfaceRgba32Float::decode_layers_mipmaps_dds(
            &dds,
            0..layer_count,
            mip as u32..mip as u32 + 1,
        )
        .map_err(|e| DecodeError::InvalidData(format!("DDS mip decode failed: {}", e)))?
        .into_image()
        .map_err(|e| DecodeError::InvalidData(format!("DDS mip decode failed: {}", e)))?;
        let layers = split_mip_layers_f32(img.into_raw(), mw, mh)?;
        Ok(DecodedImage {
            frames: vec![Frame {
                layers,
                delay: None,
            }],
            width: mw,
            height: mh,
            is_cubemap,
            format: DecodedFormat::Float16,
            color_space,
            icc_lut: None,
            animation: None,
        })
    } else {
        let img = image_dds::SurfaceRgba8::decode_layers_mipmaps_dds(
            &dds,
            0..layer_count,
            mip as u32..mip as u32 + 1,
        )
        .map_err(|e| DecodeError::InvalidData(format!("DDS mip decode failed: {}", e)))?
        .into_image()
        .map_err(|e| DecodeError::InvalidData(format!("DDS mip decode failed: {}", e)))?;
        let layers = split_mip_layers_rgba8(img.into_raw(), mw, mh)?;
        Ok(DecodedImage {
            frames: vec![Frame {
                layers,
                delay: None,
            }],
            width: mw,
            height: mh,
            is_cubemap,
            format: DecodedFormat::Rgba8,
            color_space,
            icc_lut: None,
            animation: None,
        })
    }
}

/// Split a mip-level decode (all layers stacked) into per-layer buffers. The
/// float form packs each RGBA32F layer to half-float.
fn split_mip_layers_rgba8(raw: Vec<u8>, w: u32, h: u32) -> Result<Vec<Vec<u8>>, DecodeError> {
    let layer_bytes = w as usize * h as usize * 4;
    if layer_bytes == 0 || !raw.len().is_multiple_of(layer_bytes) {
        return Err(DecodeError::InvalidData(format!(
            "DDS mip decode produced {} bytes, not a multiple of {}x{}x4",
            raw.len(),
            w,
            h
        )));
    }
    Ok(raw.chunks_exact(layer_bytes).map(<[u8]>::to_vec).collect())
}

fn split_mip_layers_f32(raw: Vec<f32>, w: u32, h: u32) -> Result<Vec<Vec<u8>>, DecodeError> {
    let layer_floats = w as usize * h as usize * 4;
    if layer_floats == 0 || !raw.len().is_multiple_of(layer_floats) {
        return Err(DecodeError::InvalidData(format!(
            "DDS mip decode produced {} components, not a multiple of {}x{}x4",
            raw.len(),
            w,
            h
        )));
    }
    Ok(raw.chunks_exact(layer_floats).map(pack_f16_rgba).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "diagnostic: set PHOTON_JXL_INSPECT to a .jxl path"]
    fn inspect_jxl_path() {
        let path = std::env::var("PHOTON_JXL_INSPECT").expect("PHOTON_JXL_INSPECT");
        let mut image = jxl_oxide::JxlImage::builder()
            .open(&path)
            .expect("open JXL");
        let hdr = image.hdr_type();
        let (w, h) = (image.width(), image.height());
        let header = image.image_header();
        let metadata = &header.metadata;
        println!(
            "hdr={hdr:?} size={w}x{h} intensity_target={} bit_depth={:?} colour={:?}",
            metadata.tone_mapping.intensity_target, metadata.bit_depth, metadata.colour_encoding,
        );

        image.request_color_encoding(if hdr.is_some() {
            jxl_oxide::EnumColourEncoding::bt2100_pq(jxl_oxide::RenderingIntent::Perceptual)
        } else {
            jxl_oxide::EnumColourEncoding::srgb(jxl_oxide::RenderingIntent::Perceptual)
        });
        let render = image.render_frame(0).expect("render");
        let mut stream = render.stream();
        let channels = stream.channels() as usize;
        let mut samples = vec![0f32; w as usize * h as usize * channels];
        stream.write_to_buffer(&mut samples);
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        let mut sum = 0.0f64;
        let mut count = 0u64;
        for px in samples.chunks_exact(channels) {
            for c in &px[..3.min(channels)] {
                min = min.min(*c);
                max = max.max(*c);
                sum += f64::from(*c);
                count += 1;
            }
        }
        let mean = sum / count as f64;
        println!("code min={min} max={max} mean={mean}");
        if hdr.is_some() {
            println!(
                "nits min={} max={} mean={}",
                crate::image_loader::pq_eotf_f32(min) * 10000.0,
                crate::image_loader::pq_eotf_f32(max) * 10000.0,
                crate::image_loader::pq_eotf_f32(mean as f32) * 10000.0,
            );
        }

        let decoded = load_image_for_viewer(std::path::Path::new(&path), DecodeOptions::cpu())
            .expect("Photon decode");
        println!(
            "photon: format={:?} color={:?} bytes={}",
            decoded.format,
            decoded.color_space,
            decoded.frames[0].layers[0].len()
        );

        let (rgb, w, h, peak, _) =
            load_linear_f32(std::path::Path::new(&path)).expect("Photon linear f32");
        println!(
            "photon linear: {w}x{h} peak={peak} first={:?}",
            &rgb[..3.min(rgb.len())]
        );
    }

    /// A committed JXL fixture decodes without the AGPL encoder feature:
    /// the decoder path stays testable in the default build.
    #[test]
    fn jxl_sdr_fixture_decodes_to_rgba8() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_sdr.jxl");
        let decoded = load_image(&path).expect("JXL SDR fixture should decode");
        assert_eq!((decoded.width, decoded.height), (4, 4));
        assert_eq!(decoded.format, DecodedFormat::Rgba8);
        assert_eq!(decoded.color_space, ColorSpace::Srgb);
        assert_eq!(decoded.frames[0].layers[0].len(), 4 * 4 * 4);
    }

    /// A PQ fixture reaches the viewer as half-float/PQ, while the non-viewer
    /// callers (batch, clipboard, save) still get the SDR conversion.
    #[test]
    fn jxl_pq_fixture_keeps_pq_for_the_viewer() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_pq.jxl");

        let viewer = load_image_for_viewer(&path, DecodeOptions::cpu())
            .expect("JXL PQ fixture should decode for the viewer");
        assert_eq!(viewer.format, DecodedFormat::Float16);
        assert_eq!(viewer.color_space, ColorSpace::Pq);
        assert_eq!(viewer.frames[0].layers[0].len(), 4 * 4 * 8);

        let sdr = load_image(&path).expect("JXL PQ fixture should decode to SDR");
        assert_eq!(sdr.format, DecodedFormat::Rgba8);
        assert_eq!(sdr.color_space, ColorSpace::Srgb);
    }

    #[test]
    #[ignore = "writes src/testdata JXR fixtures; run manually"]
    fn write_jxr_fixtures() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata");
        let (width, height) = (4u32, 4u32);

        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for i in 0..(width * height) {
            rgba.extend_from_slice(&[(i * 7) as u8, (i * 13) as u8, (i * 29) as u8, 255]);
        }
        let image = jxr::SourceImage::new(
            width,
            height,
            jxr::PixelFormat::U8(jxr::ChannelLayout::Rgba),
            jxr::SourceSamples::U8(&rgba),
        )
        .expect("JXR SDR source");
        let bytes = jxr::encode(&image, &jxr::EncodeRequest::lossless()).expect("encode SDR JXR");
        std::fs::write(dir.join("tiny_sdr.jxr"), bytes).expect("write SDR JXR");

        let mut rgba32 = Vec::with_capacity((width * height * 4) as usize);
        for i in 0..(width * height) {
            let value = i as f32 / 8.0;
            rgba32.extend_from_slice(&[value, value * 0.5, 1.0 - value, 1.0]);
        }
        // One value above scRGB white, so the fixture exercises the HDR path.
        rgba32[0] = 2.0;
        let rgba16 = rgba32
            .iter()
            .map(|value| half::f16::from_f32(*value).to_bits())
            .collect::<Vec<_>>();
        let image = jxr::SourceImage::new(
            width,
            height,
            jxr::PixelFormat::F16(jxr::ChannelLayout::Rgba),
            jxr::SourceSamples::F16(&rgba16),
        )
        .expect("JXR float source");
        let bytes = jxr::encode(&image, &jxr::EncodeRequest::lossless()).expect("encode float JXR");
        std::fs::write(dir.join("tiny_scrgb.jxr"), bytes).expect("write float JXR");
    }

    #[test]
    fn jxr_sdr_fixture_decodes_to_rgba8() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_sdr.jxr");
        assert!(is_jxr(&path));
        let decoded = load_image_for_viewer(&path, DecodeOptions::cpu())
            .expect("JXR SDR fixture should decode");
        assert_eq!((decoded.width, decoded.height), (4, 4));
        assert_eq!(decoded.format, DecodedFormat::Rgba8);
        assert_eq!(decoded.color_space, ColorSpace::Srgb);
        assert_eq!(decoded.frames[0].layers[0].len(), 4 * 4 * 4);
    }

    #[test]
    fn jxr_float_fixture_keeps_scrgb_for_the_viewer() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_scrgb.jxr");
        let viewer = load_image_for_viewer(&path, DecodeOptions::cpu())
            .expect("JXR float fixture should decode for the viewer");
        assert_eq!(viewer.format, DecodedFormat::Float16);
        assert_eq!(viewer.color_space, ColorSpace::Scrgb);
        assert_eq!(viewer.frames[0].layers[0].len(), 4 * 4 * 8);
        let first = half::f16::from_le_bytes([
            viewer.frames[0].layers[0][0],
            viewer.frames[0].layers[0][1],
        ]);
        assert!(
            first.to_f32() > 1.0,
            "the float fixture should keep values above scRGB white, got {}",
            first.to_f32()
        );

        let sdr = load_image(&path).expect("JXR float fixture should decode to SDR");
        assert_eq!(sdr.format, DecodedFormat::Rgba8);
        assert_eq!(sdr.color_space, ColorSpace::Srgb);
    }

    /// The committed three-frame JXL animation streams frames on demand, with
    /// its tps-scaled delays and finite loop count.
    #[test]
    fn jxl_animation_stream_yields_frames_delays_and_loop() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_anim.jxl");
        let mut stream = open_animation(&path).expect("animated JXL should open");
        assert_eq!(stream.loop_count(), LoopCount::Finite(3));
        assert_eq!(stream.format, DecodedFormat::Rgba8);
        assert_eq!(stream.color_space, ColorSpace::Srgb);

        let first = stream
            .next_frame()
            .expect("frame 0 exists")
            .expect("frame 0 decodes");
        assert_eq!((first.width, first.height), (4, 4));
        assert_eq!(first.delay, Duration::from_millis(100));
        assert_eq!(&first.rgba[..4], &[255, 0, 0, 255]);

        let second = stream
            .next_frame()
            .expect("frame 1 exists")
            .expect("frame 1 decodes");
        assert_eq!(second.delay, Duration::from_millis(200));
        assert_eq!(&second.rgba[..4], &[0, 255, 0, 255]);

        assert!(stream.peek_more());
        let third = stream
            .next_frame()
            .expect("frame 2 exists")
            .expect("frame 2 decodes");
        assert_eq!(third.delay, Duration::from_millis(300));
        assert_eq!(&third.rgba[..4], &[0, 0, 255, 255]);
        assert!(!stream.peek_more());
        assert!(stream.next_frame().is_none());
    }

    #[test]
    fn jxl_still_is_not_an_animation() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_sdr.jxl");
        assert!(open_animation(&path).is_none());
    }

    #[test]
    fn animation_sample_packing_keeps_hdr_and_sdr_ranges() {
        let hdr = pack_animation_samples(&[2.0, 0.5, 0.0, 1.0], 4, true);
        assert_eq!(hdr.len(), 8);
        assert_eq!(
            half::f16::from_le_bytes([hdr[0], hdr[1]]).to_f32(),
            2.0,
            "HDR samples must not clamp to SDR"
        );
        let sdr = pack_animation_samples(&[2.0, 0.5, 0.0, 1.0], 4, false);
        assert_eq!(sdr, vec![255, 128, 0, 255]);
        let gray = pack_animation_samples(&[0.25, 0.5], 2, false);
        assert_eq!(gray, vec![64, 64, 64, 128]);
    }

    #[test]
    fn jxl_animation_linear_frame_uses_requested_frame() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_anim.jxl");
        let (first, _, _, _, is_hdr) =
            load_linear_f32_frame(&path, 0).expect("frame 0 linear source");
        assert!(!is_hdr);
        assert!(first[0] > first[1], "frame 0 is red");

        let (second, _, _, _, _) =
            load_linear_f32_frame(&path, 1).expect("frame 1 linear source");
        assert!(
            second[1] > second[0],
            "frame 1 is green, got {:?}",
            &second[..3.min(second.len())]
        );
        assert!(load_linear_f32_frame(&path, 3).is_err());
    }

    #[test]
    fn jxl_animation_detection_reads_header() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata");
        assert!(jxl_has_animation(&dir.join("tiny_anim.jxl")));
        assert!(!jxl_has_animation(&dir.join("tiny_sdr.jxl")));
        assert!(!jxl_has_animation(&dir.join("tiny_pq.jxl")));
    }

    #[test]
    fn jxl_animation_load_frame_returns_sdr_bytes() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_anim.jxl");
        let (rgba, width, height) = load_frame(&path, 1).expect("frame 1 copy source");
        assert_eq!((width, height), (4, 4));
        assert_eq!(&rgba[..4], &[0, 255, 0, 255]);
    }

    #[test]
    fn jxl_hlg_fixture_converts_to_pq_for_the_viewer() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_hlg.jxl");
        let viewer = load_image_for_viewer(&path, DecodeOptions::cpu())
            .expect("JXL HLG fixture should decode for the viewer");
        assert_eq!(viewer.format, DecodedFormat::Float16);
        assert_eq!(viewer.color_space, ColorSpace::Pq);
        assert_eq!(viewer.frames[0].layers[0].len(), 4 * 4 * 8);
        let max = viewer.frames[0].layers[0]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| half::f16::from_le_bytes(*pair).to_f32())
            .fold(0.0f32, f32::max);
        assert!(
            max > 0.5,
            "HLG should convert to a PQ code above mid-scale, got {max}"
        );

        let sdr = load_image(&path).expect("JXL HLG fixture should decode to SDR");
        assert_eq!(sdr.format, DecodedFormat::Rgba8);
        assert_eq!(sdr.color_space, ColorSpace::Srgb);
    }

    /// A real TGA decodes: TGA carries no magic bytes, so a content-sniffing
    /// reader can never find it — the extension must select the decoder.
    #[test]
    fn test_load_tga_by_extension() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("frame.tga");

        let (w, h) = (4u32, 3u32);
        let rgba: Vec<u8> = (0..(w * h * 4)).map(|i| (i * 3) as u8).collect();
        let mut file = std::fs::File::create(&path).expect("create file");
        ::image::codecs::tga::TgaEncoder::new(&mut file)
            .encode(&rgba, w, h, ::image::ExtendedColorType::Rgba8)
            .expect("encode tga");

        let decoded = load_image(&path).expect("tga loads");
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers[0].len(), (w * h * 4) as usize);
    }

    /// Load whatever `PHOTON_PROBE_IMAGE` names: a no-op unless the variable
    /// is set, so a "can Photon load this file?" question costs one command:
    /// `PHOTON_PROBE_IMAGE=/path/to/file cargo test --release probe_real_image -- --nocapture`
    #[test]
    fn probe_real_image_if_asked() {
        let Ok(path) = std::env::var("PHOTON_PROBE_IMAGE") else {
            return;
        };
        let path = std::path::PathBuf::from(path);
        let decoded = load_image(&path).expect("probe image loads");
        eprintln!(
            "{}: {}x{}, {} frame(s), {} layer(s), {:?} in the first layer",
            path.display(),
            decoded.width,
            decoded.height,
            decoded.frames.len(),
            decoded.frames[0].layers.len(),
            decoded.format
        );
    }

    /// A PAM (Netpbm P7) image decodes: the extension names the format, and
    /// the crate's PNM decoder handles the P7 header with an RGB_ALPHA tuple.
    #[test]
    fn test_load_pam() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ui-frame.pam");

        let (w, h) = (3u32, 2u32);
        let mut bytes =
            format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n")
                .into_bytes();
        for i in 0..(w * h * 4) {
            bytes.push((i * 5) as u8);
        }
        std::fs::write(&path, &bytes).expect("write pam");

        let decoded = load_image(&path).expect("pam loads");
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers[0].len(), (w * h * 4) as usize);
    }

    /// A mislabeled file still loads: PNG content under a `.tga` name fails
    /// the extension's decoder and is retried with the content's own format.
    #[test]
    fn test_load_mislabeled_png_named_tga() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("frame-0020.png.tga");

        let (w, h) = (3u32, 2u32);
        let rgba: Vec<u8> = (0..(w * h * 4)).map(|i| (255 - i) as u8).collect();
        let mut file = std::fs::File::create(&path).expect("create file");
        use ::image::ImageEncoder as _;
        ::image::codecs::png::PngEncoder::new(&mut file)
            .write_image(&rgba, w, h, ::image::ExtendedColorType::Rgba8)
            .expect("encode png");

        let decoded = load_image(&path).expect("mislabeled png loads");
        assert_eq!((decoded.width, decoded.height), (w, h));
    }

    /// Build a small uncompressed RGBA8 DDS in memory, write it to a tempdir,
    /// and verify `load_image` round-trips it back to the same pixels.
    #[test]
    fn test_load_dds_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("rgba8.dds");

        let (w, h) = (4u32, 2u32);
        let pixels: Vec<u8> = (0..(w * h * 4)).map(|i| i as u8).collect();

        let mut dds = image_dds::ddsfile::Dds::new_d3d(image_dds::ddsfile::NewD3dParams {
            height: h,
            width: w,
            depth: None,
            format: image_dds::ddsfile::D3DFormat::A8B8G8R8,
            mipmap_levels: Some(1),
            caps2: None,
        })
        .expect("build dds");
        dds.data = pixels.clone();
        let mut f = std::fs::File::create(&path).expect("create file");
        dds.write(&mut f).expect("write dds");

        let decoded = load_image(&path).expect("load_image ok");
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(decoded.frames[0].layers[0], pixels);
        assert!(!decoded.frames[0].layers[0].is_empty());
    }

    /// Build a 6-face cubemap DDS with distinct faces and verify `load_image`
    /// returns all six, in file order, each as its own buffer.
    #[test]
    fn test_load_dds_cubemap_returns_all_faces() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("cubemap.dds");

        let (w, h) = (4u32, 4u32);
        let faces: Vec<Vec<u8>> = (0..6)
            .map(|face| {
                (0..(w * h * 4))
                    .map(|i| ((i % 251) as u8).wrapping_add(face as u8 * 7))
                    .collect()
            })
            .collect();

        let mut dds = image_dds::ddsfile::Dds::new_d3d(image_dds::ddsfile::NewD3dParams {
            height: h,
            width: w,
            depth: None,
            format: image_dds::ddsfile::D3DFormat::A8B8G8R8,
            mipmap_levels: Some(1),
            caps2: Some(
                image_dds::ddsfile::Caps2::CUBEMAP | image_dds::ddsfile::Caps2::CUBEMAP_ALLFACES,
            ),
        })
        .expect("build dds");
        dds.data = faces.iter().flatten().copied().collect();
        let mut f = std::fs::File::create(&path).expect("create file");
        dds.write(&mut f).expect("write dds");

        let decoded = load_image(&path).expect("load_image ok");
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers, faces);
        assert!(decoded.is_cubemap);
    }

    /// Build a 3-entry DX10 texture array and verify all three layers decode,
    /// labeled as an array (not a cubemap).
    #[test]
    fn test_load_dds_dx10_array_returns_all_layers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("array.dds");

        let (w, h) = (4u32, 4u32);
        let layers_px: Vec<Vec<u8>> = (0..3)
            .map(|layer| vec![layer as u8 + 1; (w * h * 4) as usize])
            .collect();

        let mut dds = image_dds::ddsfile::Dds::new_dxgi(image_dds::ddsfile::NewDxgiParams {
            height: h,
            width: w,
            depth: None,
            format: image_dds::ddsfile::DxgiFormat::R8G8B8A8_UNorm,
            mipmap_levels: Some(1),
            array_layers: Some(3),
            caps2: None,
            is_cubemap: false,
            resource_dimension: image_dds::ddsfile::D3D10ResourceDimension::Texture2D,
            alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
        })
        .expect("build dds");
        dds.data = layers_px.iter().flatten().copied().collect();
        let mut f = std::fs::File::create(&path).expect("create file");
        dds.write(&mut f).expect("write dds");

        let decoded = load_image(&path).expect("load_image ok");
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers, layers_px);
        assert!(!decoded.is_cubemap);
    }

    /// A missing file is an open failure, not a format error.
    #[test]
    fn test_missing_file_is_not_format_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("does-not-exist.png");

        let err = match load_image(&path) {
            Ok(_) => panic!("missing file must fail"),
            Err(e) => e,
        };
        assert!(matches!(err, DecodeError::FileNotFound(_)));
        assert!(
            !err.is_unsupported_format(),
            "open failure is not a format error"
        );
        assert!(err.to_string().starts_with("Failed to open file:"));
    }

    /// Malformed DDS bytes reach the header/decode path and classify as a
    /// format error.
    #[test]
    fn test_corrupt_dds_is_format_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("corrupt.dds");
        std::fs::write(&path, b"not a real dds file").expect("write");

        let err = match load_image(&path) {
            Ok(_) => panic!("corrupt dds must fail"),
            Err(e) => e,
        };
        assert!(matches!(err, DecodeError::InvalidData(_)));
        assert!(
            err.is_unsupported_format(),
            "decode failure is a format error"
        );
    }

    /// Encode a small RGBA8 PNG in memory, optionally tagged with a raw Exif
    /// chunk (little-endian TIFF header) via the PNG `eXIf` chunk.
    fn encode_rgba_png(pixels: &[u8], w: u32, h: u32, exif: Option<Vec<u8>>) -> Vec<u8> {
        use ::image::codecs::png::PngEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};

        let mut out = Vec::new();
        {
            let mut encoder = PngEncoder::new(&mut out);
            if let Some(exif) = exif {
                encoder.set_exif_metadata(exif).expect("set exif");
            }
            encoder
                .write_image(pixels, w, h, ExtendedColorType::Rgba8)
                .expect("encode png");
        }
        out
    }

    /// A minimal big-endian-free (little-endian) TIFF Exif chunk carrying only
    /// an orientation entry (tag 0x112). Layout: "II*\0", IFD offset 8, one
    /// entry, the orientation, then a null next-IFD pointer.
    fn exif_chunk_with_orientation(orientation: u8) -> Vec<u8> {
        let mut chunk = Vec::new();
        chunk.extend_from_slice(b"II\x2a\x00"); // little-endian TIFF magic
        chunk.extend_from_slice(&8u32.to_le_bytes()); // IFD offset
        chunk.extend_from_slice(&1u16.to_le_bytes()); // entry count
        chunk.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation tag
        chunk.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        chunk.extend_from_slice(&1u32.to_le_bytes()); // count
        chunk.extend_from_slice(&(orientation as u16).to_le_bytes()); // value
        chunk.extend_from_slice(&0u16.to_le_bytes()); // padding
        chunk.extend_from_slice(&0u32.to_le_bytes()); // next IFD = none
        chunk
    }

    /// Pin the Exif byte <-> `Orientation` mapping the wiring relies on.
    #[test]
    fn test_orientation_exif_mapping() {
        assert_eq!(Orientation::from_exif(1), Some(Orientation::NoTransforms));
        assert_eq!(Orientation::from_exif(6), Some(Orientation::Rotate90));
        assert_eq!(Orientation::from_exif(8), Some(Orientation::Rotate270));
        assert_eq!(Orientation::from_exif(9), None);

        for orient in [
            Orientation::NoTransforms,
            Orientation::Rotate90,
            Orientation::Rotate180,
            Orientation::Rotate270,
            Orientation::FlipHorizontal,
            Orientation::FlipVertical,
            Orientation::Rotate90FlipH,
            Orientation::Rotate270FlipH,
        ] {
            assert_eq!(
                Orientation::from_exif(orient.to_exif()),
                Some(orient),
                "to_exif/from_exif round-trip for {orient:?}"
            );
        }
    }

    /// An ordinary image with no Exif decodes with unchanged dimensions and
    /// pixels (orientation falls back to `NoTransforms`).
    #[test]
    fn test_no_exif_png_unchanged() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("plain.png");

        let (w, h) = (3u32, 2u32);
        let pixels: Vec<u8> = (0..(w * h)).flat_map(|i| [i as u8, 0, 0, 255]).collect();
        let png = encode_rgba_png(&pixels, w, h, None);
        std::fs::write(&path, png).expect("write");

        let decoded = load_image(&path).expect("load_image ok");
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(
            decoded.frames[0].layers[0], pixels,
            "no-Exif pixels must be untouched"
        );
        assert!(!decoded.is_cubemap);
    }

    /// An image tagged Exif orientation 6 (rotate 90° CW) decodes upright: the
    /// reported dimensions swap and the pixels are rotated, not dropped.
    #[test]
    fn test_exif_orientation_rotates_and_swaps_dimensions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("rotated.png");

        let (w, h) = (3u32, 2u32);
        // Distinct pixel values so a rotation is detectable as a permutation.
        let pixels: Vec<u8> = (0..(w * h)).flat_map(|i| [i as u8, 0, 0, 255]).collect();
        let exif = exif_chunk_with_orientation(6);
        let png = encode_rgba_png(&pixels, w, h, Some(exif));
        std::fs::write(&path, png).expect("write");

        let decoded = load_image(&path).expect("load_image ok");
        // Rotate90 swaps width and height.
        assert_eq!((decoded.width, decoded.height), (h, w));

        // Every source pixel survives, just relocated.
        let mut got: Vec<[u8; 4]> = decoded.frames[0].layers[0]
            .chunks(4)
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect();
        let mut want: Vec<[u8; 4]> = pixels.chunks(4).map(|p| [p[0], p[1], p[2], p[3]]).collect();
        got.sort_unstable();
        want.sort_unstable();
        assert_eq!(
            got, want,
            "rotation must preserve pixel data as a permutation"
        );
    }

    /// The variant -> classification mapping for the whole vocabulary.
    #[test]
    fn test_unsupported_format_classification() {
        let format_errors = [
            DecodeError::UnsupportedFormat("x".into()),
            DecodeError::InvalidData("x".into()),
        ];
        for e in &format_errors {
            assert!(e.is_unsupported_format(), "{e:?} should be a format error");
        }

        let other_errors = [
            DecodeError::UnknownFormat("x".into()),
            DecodeError::FileNotFound("x".into()),
            DecodeError::OutOfMemory,
            DecodeError::ColorNotSupported,
            DecodeError::ReadError,
            DecodeError::WriteError,
            DecodeError::Aborted,
            DecodeError::GrayscaleOnly,
            DecodeError::OtherComponentsRequired,
            DecodeError::SizeNotSupported,
            DecodeError::CantGetInformation,
        ];
        for e in &other_errors {
            assert!(!e.is_unsupported_format(), "{e:?} is not a format error");
        }
    }

    #[test]
    fn color_space_is_srgb_except_hdr_formats() {
        use ::image::ImageFormat as F;
        assert_eq!(color_space_for_format(Some(F::Png)), ColorSpace::Srgb);
        assert_eq!(color_space_for_format(Some(F::Jpeg)), ColorSpace::Srgb);
        assert_eq!(color_space_for_format(Some(F::Dds)), ColorSpace::Srgb);
        assert_eq!(color_space_for_format(Some(F::OpenExr)), ColorSpace::Linear);
        assert_eq!(color_space_for_format(Some(F::Hdr)), ColorSpace::Linear);
        assert_eq!(color_space_for_format(None), ColorSpace::Srgb);
    }

    #[test]
    fn dxgi_bc_kind_maps_the_uploadable_layouts() {
        use image_dds::ddsfile::DxgiFormat::*;
        assert_eq!(dxgi_bc_kind(BC1_UNorm), Some(BcKind::Bc1));
        assert_eq!(dxgi_bc_kind(BC1_UNorm_sRGB), Some(BcKind::Bc1));
        assert_eq!(dxgi_bc_kind(BC2_UNorm_sRGB), Some(BcKind::Bc2));
        assert_eq!(dxgi_bc_kind(BC3_UNorm), Some(BcKind::Bc3));
        assert_eq!(dxgi_bc_kind(BC4_UNorm), Some(BcKind::Bc4Unorm));
        assert_eq!(dxgi_bc_kind(BC4_SNorm), Some(BcKind::Bc4Snorm));
        assert_eq!(dxgi_bc_kind(BC5_UNorm), Some(BcKind::Bc5Unorm));
        assert_eq!(dxgi_bc_kind(BC5_SNorm), Some(BcKind::Bc5Snorm));
        assert_eq!(dxgi_bc_kind(BC7_UNorm_sRGB), Some(BcKind::Bc7));
        // Float and typeless layouts are not uploadable; they fall back to CPU.
        assert_eq!(dxgi_bc_kind(BC6H_UF16), None);
        assert_eq!(dxgi_bc_kind(BC6H_SF16), None);
        assert_eq!(dxgi_bc_kind(R8G8B8A8_UNorm), None);
    }

    #[test]
    fn is_srgb_dxgi_flags_only_the_srgb_variants() {
        use image_dds::ddsfile::DxgiFormat::*;
        assert!(is_srgb_dxgi(BC1_UNorm_sRGB));
        assert!(is_srgb_dxgi(BC3_UNorm_sRGB));
        assert!(is_srgb_dxgi(BC7_UNorm_sRGB));
        assert!(!is_srgb_dxgi(BC1_UNorm));
        assert!(!is_srgb_dxgi(BC5_UNorm));
        assert!(!is_srgb_dxgi(R8G8B8A8_UNorm));
    }

    /// Write an in-memory DDS to `path`, overwriting its `data` with `data`.
    fn write_dds_with_data(
        path: &std::path::Path,
        mut dds: image_dds::ddsfile::Dds,
        data: Vec<u8>,
    ) {
        dds.data = data;
        let mut f = std::fs::File::create(path).expect("create file");
        dds.write(&mut f).expect("write dds");
    }

    /// Build a DXGI DDS (single array layer, mip 0 only) for a BC format.
    fn new_dxgi_dds(
        w: u32,
        h: u32,
        format: image_dds::ddsfile::DxgiFormat,
    ) -> image_dds::ddsfile::Dds {
        image_dds::ddsfile::Dds::new_dxgi(image_dds::ddsfile::NewDxgiParams {
            height: h,
            width: w,
            depth: None,
            format,
            mipmap_levels: Some(1),
            array_layers: Some(1),
            caps2: None,
            is_cubemap: false,
            resource_dimension: image_dds::ddsfile::D3D10ResourceDimension::Texture2D,
            alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
        })
        .expect("build dds")
    }

    /// A BC1 DDS loaded with `allow_bc` keeps its raw block bytes compressed
    /// instead of decoding to RGBA8. 8x8 BC1 = 2x2 blocks of 8 bytes = 32 bytes.
    #[test]
    fn dds_bc1_allowed_keeps_compressed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bc1.dds");

        let (w, h) = (8u32, 8u32);
        let blocks: Vec<u8> = (0..32u8).collect();
        let dds = new_dxgi_dds(w, h, image_dds::ddsfile::DxgiFormat::BC1_UNorm);
        write_dds_with_data(&path, dds, blocks.clone());

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: true,
                max_dim: 16384,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");

        assert_eq!(decoded.format, DecodedFormat::Bc(BcKind::Bc1));
        assert_eq!(
            decoded.color_space,
            ColorSpace::Linear,
            "BC1_UNorm is non-sRGB"
        );
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(decoded.frames[0].layers[0].len(), 32);
        assert_eq!(
            decoded.frames[0].layers[0], blocks,
            "raw block bytes must survive"
        );
    }

    /// The sRGB variant of BC1 keeps the same BC1 layout but reports sRGB bytes.
    #[test]
    fn dds_bc1_srgb_reads_as_srgb() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bc1_srgb.dds");

        let (w, h) = (8u32, 8u32);
        let blocks: Vec<u8> = (0..32u8).collect();
        let dds = new_dxgi_dds(w, h, image_dds::ddsfile::DxgiFormat::BC1_UNorm_sRGB);
        write_dds_with_data(&path, dds, blocks.clone());

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: true,
                max_dim: 16384,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");

        assert_eq!(decoded.format, DecodedFormat::Bc(BcKind::Bc1));
        assert_eq!(decoded.color_space, ColorSpace::Srgb);
        assert_eq!(decoded.frames[0].layers, vec![blocks]);
    }

    /// Without `allow_bc` the same BC1 DDS falls back to a CPU RGBA8 decode.
    #[test]
    fn dds_bc_disallowed_decodes_to_rgba8() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bc1_cpu.dds");

        let (w, h) = (8u32, 8u32);
        let blocks: Vec<u8> = (0..32u8).collect();
        let dds = new_dxgi_dds(w, h, image_dds::ddsfile::DxgiFormat::BC1_UNorm);
        write_dds_with_data(&path, dds, blocks);

        let decoded = load_image_opts(&path, DecodeOptions::cpu()).expect("load_image_opts ok");

        assert!(matches!(decoded.format, DecodedFormat::Rgba8));
        assert!(
            !matches!(decoded.format, DecodedFormat::Bc(_)),
            "CPU path must not return compressed bytes"
        );
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(decoded.frames[0].layers[0].len() as u32, w * h * 4);
    }

    /// A BC image larger than `max_dim` cannot be kept compressed (chunking
    /// can't slice a block stream), so it falls back to the CPU decode.
    #[test]
    fn dds_bc_over_max_dim_falls_back() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bc1_big.dds");

        let (w, h) = (8u32, 8u32);
        let blocks: Vec<u8> = (0..32u8).collect();
        let dds = new_dxgi_dds(w, h, image_dds::ddsfile::DxgiFormat::BC1_UNorm);
        write_dds_with_data(&path, dds, blocks);

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: true,
                max_dim: 4,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");

        assert!(matches!(decoded.format, DecodedFormat::Rgba8));
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(decoded.frames[0].layers[0].len() as u32, w * h * 4);
    }

    /// A legacy DXT1 FourCC DDS maps through `get_dxgi_format` to
    /// `BC1_UNorm_sRGB` (ddsfile's `try_from_pixel_format`), so it comes back as
    /// a BC1 layout tagged sRGB. 4x4 = a single 8-byte block.
    #[test]
    fn dds_legacy_dxt1_maps_to_bc1() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("dxt1.dds");

        let (w, h) = (4u32, 4u32);
        let blocks: Vec<u8> = (0..8u8).collect();
        let dds = image_dds::ddsfile::Dds::new_d3d(image_dds::ddsfile::NewD3dParams {
            height: h,
            width: w,
            depth: None,
            format: image_dds::ddsfile::D3DFormat::DXT1,
            mipmap_levels: Some(1),
            caps2: None,
        })
        .expect("build dds");
        write_dds_with_data(&path, dds, blocks.clone());

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: true,
                max_dim: 16384,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");

        assert_eq!(decoded.format, DecodedFormat::Bc(BcKind::Bc1));
        assert_eq!(
            decoded.color_space,
            ColorSpace::Srgb,
            "ddsfile maps the DXT1 FourCC to BC1_UNorm_sRGB"
        );
        assert_eq!(decoded.frames[0].layers, vec![blocks]);
    }

    /// BC5_UNorm (ATI2) is a two-channel 16-byte block layout; it maps to
    /// `BcKind::Bc5Unorm` with linear bytes. 8x8 = 2x2 blocks of 16 = 64 bytes.
    #[test]
    fn dds_bc5_unorm_maps_to_bc5_and_keeps_blocks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bc5.dds");

        let (w, h) = (8u32, 8u32);
        let blocks: Vec<u8> = (0..64u8).collect();
        let dds = new_dxgi_dds(w, h, image_dds::ddsfile::DxgiFormat::BC5_UNorm);
        write_dds_with_data(&path, dds, blocks.clone());

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: true,
                max_dim: 16384,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");

        assert_eq!(decoded.format, DecodedFormat::Bc(BcKind::Bc5Unorm));
        assert_eq!(decoded.color_space, ColorSpace::Linear);
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(decoded.frames[0].layers[0].len(), 16 * 2 * 2);
        assert_eq!(decoded.frames[0].layers[0], blocks);
    }

    #[test]
    fn dxgi_is_float_detects_float_and_bc6h_only() {
        use image_dds::ddsfile::DxgiFormat::*;
        assert!(dxgi_is_float(R32G32B32A32_Float));
        assert!(dxgi_is_float(R16G16B16A16_Float));
        assert!(dxgi_is_float(R32_Float));
        assert!(dxgi_is_float(BC6H_UF16));
        assert!(dxgi_is_float(BC6H_SF16));
        assert!(!dxgi_is_float(BC1_UNorm));
        assert!(!dxgi_is_float(BC7_UNorm_sRGB));
        assert!(!dxgi_is_float(R8G8B8A8_UNorm));
    }

    /// f32 -> little-endian f16 bytes, half precision preserved for the values
    /// HDR tonemapping cares about (including > 1.0).
    #[test]
    fn pack_f16_rgba_packs_little_endian_half_floats() {
        let packed = pack_f16_rgba(&[1.0, 0.5, 2.0, -1.0]);
        assert_eq!(packed.len(), 8, "4 components * 2 bytes");

        let decoded: Vec<f32> = packed
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| half::f16::from_le_bytes(*b).to_f32())
            .collect();
        assert_eq!(decoded, vec![1.0, 0.5, 2.0, -1.0]);

        // Exact bit patterns, catching endianness flips.
        assert_eq!(&packed[0..2], &half::f16::from_f32(1.0).to_le_bytes());
        assert_eq!(&packed[4..6], &half::f16::from_f32(2.0).to_le_bytes());
    }

    /// Build an `R32G32B32A32_Float` DDS whose `data` is `w*h*4` little-endian
    /// f32 values cycling `pattern`, and write it to `path`.
    fn write_float32_dds(path: &std::path::Path, w: u32, h: u32, pattern: &[f32]) {
        let data: Vec<u8> = (0..(w * h * 4) as usize)
            .flat_map(|i| pattern[i % pattern.len()].to_le_bytes())
            .collect();
        assert_eq!(data.len(), (w * h * 4 * 4) as usize);
        let dds = new_dxgi_dds(w, h, image_dds::ddsfile::DxgiFormat::R32G32B32A32_Float);
        write_dds_with_data(path, dds, data);
    }

    /// An uncompressed float DDS decodes to `Float16` linear pixels: 8 bytes per
    /// texel, and the HDR values (> 1.0) survive the f32 -> f16 round-trip.
    #[test]
    fn dds_float32_decodes_to_float16() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("hdr_f32.dds");

        let (w, h) = (8u32, 8u32);
        // Round values (exact in f16) including one above 1.0.
        let pattern = [2.0f32, 0.5, 4.0, 1.0];
        let floats: Vec<f32> = (0..(w * h * 4) as usize)
            .map(|i| pattern[i % pattern.len()])
            .collect();
        write_float32_dds(&path, w, h, &pattern);

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: false,
                max_dim: u32::MAX,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");

        assert_eq!(decoded.format, DecodedFormat::Float16);
        assert_eq!(
            decoded.color_space,
            ColorSpace::Linear,
            "float DDS is linear-light regardless of allow_bc"
        );
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(
            decoded.frames[0].layers[0].len(),
            (w * h * 8) as usize,
            "8 bytes/texel"
        );

        let got: Vec<f32> = decoded.frames[0].layers[0]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| half::f16::from_le_bytes(*b).to_f32())
            .collect();
        assert_eq!(got, floats, "f16 round-trip must reproduce the f32 input");
    }

    /// A BC6H (HDR) DDS takes the float path: shape is `Float16`/linear with 8
    /// bytes per texel. Only the shape is asserted — the block bytes are opaque.
    #[test]
    fn dds_bc6h_hdr_decodes_to_float16() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("bc6h.dds");

        let (w, h) = (4u32, 4u32);
        // One 16-byte BC6H block covers the whole 4x4 image.
        let block: Vec<u8> = (0..16u8).collect();
        let dds = new_dxgi_dds(w, h, image_dds::ddsfile::DxgiFormat::BC6H_UF16);
        write_dds_with_data(&path, dds, block);

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: false,
                max_dim: u32::MAX,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");

        assert_eq!(decoded.format, DecodedFormat::Float16);
        assert_eq!(decoded.color_space, ColorSpace::Linear);
        assert_eq!((decoded.width, decoded.height), (w, h));
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(decoded.frames[0].layers[0].len(), (w * h * 8) as usize);
    }

    /// `max_dim`/`allow_bc` gate only the BC native path; a float DDS still
    /// returns `Float16` when both are set so as to exclude a compressed upload.
    #[test]
    fn dds_float_max_dim_does_not_affect_float_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("hdr_f32_small_max.dds");

        let (w, h) = (8u32, 8u32);
        let pattern = [2.0f32, 0.5, 4.0, 1.0];
        write_float32_dds(&path, w, h, &pattern);

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: true,
                max_dim: 4,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");

        assert_eq!(decoded.format, DecodedFormat::Float16);
        assert_eq!(decoded.color_space, ColorSpace::Linear);
        assert_eq!(decoded.frames[0].layers.len(), 1);
        assert_eq!(decoded.frames[0].layers[0].len(), (w * h * 8) as usize);
    }

    // --- Animation (Roadmap §2) ---

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/testdata")
            .join(name)
    }

    fn all_frames() -> DecodeOptions {
        DecodeOptions {
            allow_bc: false,
            max_dim: u32::MAX,
            animation: AnimationMode::AllFrames,
        }
    }

    fn first_frame_only() -> DecodeOptions {
        DecodeOptions {
            animation: AnimationMode::FirstFrameOnly,
            ..all_frames()
        }
    }

    /// Encode an animated GIF in memory from solid-colour frames.
    fn encode_animated_gif(colors: &[[u8; 4]], w: u32, h: u32, delay_ms: u16) -> Vec<u8> {
        use ::image::codecs::gif::GifEncoder;
        use ::image::{Delay, Frame as ImageFrame, RgbaImage};

        let mut out = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut out);
            let frames = colors.iter().map(|color| {
                ImageFrame::from_parts(
                    RgbaImage::from_pixel(w, h, ::image::Rgba(*color)),
                    0,
                    0,
                    Delay::from_numer_denom_ms(u32::from(delay_ms), 1),
                )
            });
            encoder.encode_frames(frames).expect("encode gif");
        }
        out
    }

    /// An animated GIF yields every frame with its delay and the loop count.
    #[test]
    fn animated_gif_decodes_frames_delays_and_loop() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("anim.gif");
        let gif = encode_animated_gif(
            &[[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]],
            2,
            2,
            40,
        );
        std::fs::write(&path, gif).expect("write");

        let decoded = load_image_opts(&path, all_frames()).expect("load_image_opts ok");
        assert_eq!(decoded.frames.len(), 3);
        assert_eq!((decoded.width, decoded.height), (2, 2));
        let animation = decoded.animation.expect("animated");
        assert_eq!(animation.loop_count, LoopCount::Infinite);
        assert!(!animation.truncated && !animation.incomplete);
        assert_eq!(decoded.frames[0].delay, Some(Duration::from_millis(40)));
        assert_eq!(&decoded.frames[0].layers[0][..4], &[255, 0, 0, 255]);
        assert_eq!(&decoded.frames[1].layers[0][..4], &[0, 255, 0, 255]);
        assert_eq!(&decoded.frames[2].layers[0][..4], &[0, 0, 255, 255]);
    }

    /// A preload keeps the first frame but records that the list is partial.
    #[test]
    fn first_frame_only_marks_the_animation_incomplete() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("anim.gif");
        let gif = encode_animated_gif(&[[255, 0, 0, 255], [0, 255, 0, 255]], 2, 2, 40);
        std::fs::write(&path, gif).expect("write");

        let decoded = load_image_opts(&path, first_frame_only()).expect("load_image_opts ok");
        assert_eq!(decoded.frames.len(), 1);
        let animation = decoded.animation.expect("animated");
        assert!(animation.incomplete);
        assert!(!animation.truncated);
    }

    /// A single-frame GIF is a still: no animation metadata, no delays.
    #[test]
    fn static_gif_is_not_an_animation() {
        let decoded = load_image(&fixture("still.gif")).expect("load_image ok");
        assert_eq!(decoded.frames.len(), 1);
        assert!(decoded.animation.is_none());
        assert!(decoded.frames[0].delay.is_none());
    }

    /// APNG frames carry ratio delays and the loop count.
    #[test]
    fn animated_apng_decodes_all_frames() {
        let decoded =
            load_image_opts(&fixture("anim_3frame.png"), all_frames()).expect("load_image_opts ok");
        assert_eq!(decoded.frames.len(), 3);
        let animation = decoded.animation.expect("animated");
        assert_eq!(animation.loop_count, LoopCount::Finite(2));
        assert_eq!(decoded.frames[1].delay, Some(Duration::from_millis(100)));
        assert_eq!(&decoded.frames[0].layers[0][..4], &[255, 0, 0, 255]);
        assert_eq!(&decoded.frames[2].layers[0][..4], &[0, 0, 255, 255]);
    }

    /// Animated WebP (lossless) decodes every frame.
    #[test]
    fn animated_webp_decodes_all_frames() {
        let decoded = load_image_opts(&fixture("anim_3frame.webp"), all_frames())
            .expect("load_image_opts ok");
        assert_eq!(decoded.frames.len(), 3);
        let animation = decoded.animation.expect("animated");
        assert_eq!(animation.loop_count, LoopCount::Infinite);
        assert_eq!(decoded.frames[2].delay, Some(Duration::from_millis(150)));
        // WebP's colour conversion rounds; allow a one-step difference.
        let green = &decoded.frames[1].layers[0][..4];
        assert!(
            green[0] <= 2 && (green[1] as i32 - 255).abs() <= 2 && green[2] <= 2,
            "frame 1 should be green, got {green:?}"
        );
    }

    /// The one-shot caps stop a drain at 512 frames; the windowed session
    /// lifts them, so a 480-frame GIF is never truncated part-way through.
    #[test]
    fn animation_stream_caps_are_liftable() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("long.gif");
        let colors: Vec<[u8; 4]> = (0..520u32).map(|i| [i as u8, 0, 0, 255]).collect();
        std::fs::write(&path, encode_animated_gif(&colors, 2, 2, 40)).expect("write");

        let mut stream = open_animation(&path).expect("animation stream");
        while stream.next_frame().is_some() {}
        assert!(stream.truncated, "the one-shot cap truncates a long drain");
        assert_eq!(stream.frames_read(), MAX_ANIMATION_FRAMES);

        let mut stream = open_animation(&path).expect("animation stream");
        stream.set_limited(false);
        while let Some(item) = stream.next_frame() {
            item.expect("frame decodes");
        }
        assert_eq!(stream.frames_read(), 520);
        assert!(!stream.truncated, "the lifted caps decode every frame");
    }

    /// The pull-based stream yields one frame at a time, then ends without
    /// marking a complete animation truncated.
    #[test]
    fn animation_stream_yields_frames_one_at_a_time() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("anim.gif");
        let gif = encode_animated_gif(
            &[[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]],
            2,
            2,
            40,
        );
        std::fs::write(&path, gif).expect("write");

        let mut stream = open_animation(&path).expect("animation stream");
        let first = stream.next_frame().expect("first").expect("decoded");
        assert_eq!((first.width, first.height), (2, 2));
        assert_eq!(first.delay, Duration::from_millis(40));
        assert_eq!(&first.rgba[..4], &[255, 0, 0, 255]);
        assert!(stream.next_frame().is_some(), "second frame");
        assert!(stream.next_frame().is_some(), "third frame");
        assert!(stream.next_frame().is_none(), "end of stream");
        assert_eq!(stream.frames_read(), 3);
        assert!(!stream.truncated);
    }

    /// A peek distinguishes a still GIF from an animation without losing the
    /// second frame.
    #[test]
    fn animation_stream_peek_distinguishes_still_from_animated() {
        let still = fixture("still.gif");
        let mut stream = open_animation(&still).expect("still is a GIF stream");
        assert!(stream.next_frame().is_some());
        assert!(!stream.peek_more(), "a one-frame GIF has nothing to peek");

        let animated = fixture("anim_3frame.gif");
        let mut stream = open_animation(&animated).expect("animation stream");
        assert!(stream.next_frame().is_some());
        assert!(stream.peek_more(), "the second frame exists");
        let second = stream.next_frame().expect("peeked frame").expect("decoded");
        assert_eq!(
            &second.rgba[..4],
            &[0, 255, 0, 255],
            "the peeked frame is consumed in order"
        );
    }

    #[test]
    fn decode_error_display_messages() {
        assert_eq!(
            DecodeError::UnsupportedFormat("bad".into()).to_string(),
            "Failed to decode image: bad"
        );
        assert_eq!(
            DecodeError::UnknownFormat("x".into()).to_string(),
            "Failed to guess format: x"
        );
        assert_eq!(
            DecodeError::OutOfMemory.to_string(),
            "Out of memory while decoding image"
        );
        assert_eq!(
            DecodeError::ColorNotSupported.to_string(),
            "Image colour type is not supported"
        );
        assert_eq!(
            DecodeError::ReadError.to_string(),
            "Failed to read image data"
        );
        assert_eq!(
            DecodeError::WriteError.to_string(),
            "Failed to write image data"
        );
        assert_eq!(
            DecodeError::InvalidData("bad header".into()).to_string(),
            "Failed to decode image: bad header"
        );
        assert_eq!(
            DecodeError::FileNotFound("missing.png".into()).to_string(),
            "Failed to open file: missing.png"
        );
        assert_eq!(
            DecodeError::Aborted.to_string(),
            "Image decoding was aborted"
        );
        assert_eq!(
            DecodeError::GrayscaleOnly.to_string(),
            "Only grayscale images are supported"
        );
        assert_eq!(
            DecodeError::OtherComponentsRequired.to_string(),
            "Image requires other colour components"
        );
        assert_eq!(
            DecodeError::SizeNotSupported.to_string(),
            "Image dimensions are not supported"
        );
        assert_eq!(
            DecodeError::CantGetInformation.to_string(),
            "Could not read image information"
        );
    }

    // --- Mipmap levels (texture sidebar) ---

    #[test]
    fn mip_dimension_halves_and_clamps_at_one() {
        assert_eq!(mip_dimension(8, 0), 8);
        assert_eq!(mip_dimension(8, 1), 4);
        assert_eq!(mip_dimension(8, 3), 1);
        assert_eq!(mip_dimension(8, 4), 1, "clamped at 1 past the last level");
        assert_eq!(mip_dimension(1, 0), 1);
        assert_eq!(mip_dimension(5, 1), 2);
    }

    /// Build an RGBA8 DXGI DDS with a full 3-level mip chain (8x8, 4x4, 2x2)
    /// whose mip `level` is filled with `fill`.
    fn write_mip_chain_dds(path: &std::path::Path, fills: [u8; 3]) {
        let data: Vec<u8> = [0u32, 1, 2]
            .iter()
            .flat_map(|&level| {
                let dim = mip_dimension(8, level as usize) as usize;
                vec![fills[level as usize]; dim * dim * 4]
            })
            .collect();
        let dds = image_dds::ddsfile::Dds::new_dxgi(image_dds::ddsfile::NewDxgiParams {
            height: 8,
            width: 8,
            depth: None,
            format: image_dds::ddsfile::DxgiFormat::R8G8B8A8_UNorm,
            mipmap_levels: Some(3),
            array_layers: Some(1),
            caps2: None,
            is_cubemap: false,
            resource_dimension: image_dds::ddsfile::D3D10ResourceDimension::Texture2D,
            alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
        })
        .expect("build dds");
        write_dds_with_data(path, dds, data);
    }

    #[test]
    fn dds_mip_count_reads_the_header_without_decoding() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("mips.dds");
        write_mip_chain_dds(&path, [10, 20, 30]);
        assert_eq!(dds_mip_count(&path), Some(3));
        assert_eq!(dds_mip_count(&dir.path().join("missing.dds")), None);
        assert_eq!(dds_mip_count(dir.path().join("nope.png").as_path()), None);
    }

    #[test]
    fn load_dds_mip_decodes_the_requested_level() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("mips.dds");
        write_mip_chain_dds(&path, [10, 20, 30]);

        for (mip, (dim, fill)) in [(0usize, (8u32, 10u8)), (1, (4, 20)), (2, (2, 30))] {
            let decoded = load_dds_mip(&path, mip).expect("load mip");
            assert_eq!((decoded.width, decoded.height), (dim, dim), "mip {mip}");
            assert_eq!(decoded.frames.len(), 1);
            assert_eq!(decoded.frames[0].layers.len(), 1);
            assert_eq!(
                decoded.frames[0].layers[0],
                vec![fill; (dim * dim * 4) as usize]
            );
            assert_eq!(decoded.format, DecodedFormat::Rgba8);
        }

        let err = match load_dds_mip(&path, 3) {
            Ok(_) => panic!("mip past the last level must fail"),
            Err(e) => e,
        };
        assert!(matches!(err, DecodeError::InvalidData(_)));
        assert!(err.is_unsupported_format());
    }

    /// A 2-layer texture array with a mip chain: a mip decode returns both
    /// layers at that level, in file order.
    #[test]
    fn load_dds_mip_returns_all_array_layers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("array_mips.dds");
        // layer byte fills differ per (layer, mip).
        let mut data = Vec::new();
        for layer in 0u8..2 {
            for level in 0u32..2 {
                let dim = mip_dimension(4, level as usize) as usize;
                data.extend(
                    std::iter::repeat(layer * 10 + level as u8 * 1 + 1).take(dim * dim * 4),
                );
            }
        }
        let dds = image_dds::ddsfile::Dds::new_dxgi(image_dds::ddsfile::NewDxgiParams {
            height: 4,
            width: 4,
            depth: None,
            format: image_dds::ddsfile::DxgiFormat::R8G8B8A8_UNorm,
            mipmap_levels: Some(2),
            array_layers: Some(2),
            caps2: None,
            is_cubemap: false,
            resource_dimension: image_dds::ddsfile::D3D10ResourceDimension::Texture2D,
            alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
        })
        .expect("build dds");
        write_dds_with_data(&path, dds, data);

        let decoded = load_dds_mip(&path, 1).expect("load mip 1");
        assert_eq!((decoded.width, decoded.height), (2, 2));
        assert_eq!(decoded.frames[0].layers.len(), 2);
        assert_eq!(decoded.frames[0].layers[0], vec![2u8; 2 * 2 * 4]);
        assert_eq!(decoded.frames[0].layers[1], vec![12u8; 2 * 2 * 4]);
    }

    /// A float DDS keeps the HDR path at non-zero mips: half-float layers with
    /// the values preserved through the f32 -> f16 round-trip.
    #[test]
    fn load_dds_mip_float_stays_float16() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("hdr_mips.dds");
        // mip 0: 8x8, mip 1: 4x4; pattern value 2.0 everywhere.
        let mut data = Vec::new();
        for level in 0u32..2 {
            let dim = mip_dimension(8, level as usize);
            for _ in 0..dim * dim * 4 {
                data.extend_from_slice(&2.0f32.to_le_bytes());
            }
        }
        let dds = image_dds::ddsfile::Dds::new_dxgi(image_dds::ddsfile::NewDxgiParams {
            height: 8,
            width: 8,
            depth: None,
            format: image_dds::ddsfile::DxgiFormat::R32G32B32A32_Float,
            mipmap_levels: Some(2),
            array_layers: Some(1),
            caps2: None,
            is_cubemap: false,
            resource_dimension: image_dds::ddsfile::D3D10ResourceDimension::Texture2D,
            alpha_mode: image_dds::ddsfile::AlphaMode::Unknown,
        })
        .expect("build dds");
        write_dds_with_data(&path, dds, data);

        let decoded = load_dds_mip(&path, 1).expect("load mip 1");
        assert_eq!(decoded.format, DecodedFormat::Float16);
        assert_eq!(decoded.color_space, ColorSpace::Linear);
        assert_eq!((decoded.width, decoded.height), (4, 4));
        let got: Vec<f32> = decoded.frames[0].layers[0]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| half::f16::from_le_bytes(*b).to_f32())
            .collect();
        assert_eq!(got, vec![2.0f32; 4 * 4 * 4]);
    }

    #[test]
    fn load_frame_animation_frame0_and_out_of_range() {
        let path = fixture("anim_3frame.gif");
        let (rgba, w, h) = load_frame(&path, 0).expect("frame 0");
        assert!(w > 0 && h > 0);
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
        let err = load_frame(&path, 99).expect_err("out of range");
        assert!(matches!(err, DecodeError::InvalidData(_)));
        let msg = err.to_string();
        assert!(msg.contains("frame 99 not found"));
    }

    // --- Content-based format detection (Roadmap §5) ---

    /// Encode RGB pixels to a JPEG in memory.
    fn encode_rgb_jpeg(pixels: &[u8], w: u32, h: u32) -> Vec<u8> {
        use ::image::codecs::jpeg::JpegEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};
        let mut out = Vec::new();
        JpegEncoder::new(&mut out)
            .write_image(pixels, w, h, ExtendedColorType::Rgb8)
            .expect("encode jpeg");
        out
    }

    /// Encode RGBA pixels to a TGA in memory (the format the magic-byte
    /// sniffer cannot recognise).
    fn encode_rgba_tga(pixels: &[u8], w: u32, h: u32) -> Vec<u8> {
        use ::image::codecs::tga::TgaEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};
        let mut out = Vec::new();
        TgaEncoder::new(&mut out)
            .write_image(pixels, w, h, ExtendedColorType::Rgba8)
            .expect("encode tga");
        out
    }

    /// A JPEG named `.png` decodes by its content: correct dimensions and
    /// approximately the encoded pixels.
    #[test]
    fn jpeg_content_decodes_despite_a_lying_png_extension() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("photo.png");
        let pixels: Vec<u8> = [200, 10, 30, 5, 100, 250].repeat(2); // 2x2 RGB
        std::fs::write(&path, encode_rgb_jpeg(&pixels, 2, 2)).expect("write");

        let decoded = load_image(&path).expect("lying extension must still decode");
        assert_eq!((decoded.width, decoded.height), (2, 2));
        assert!(matches!(decoded.format, DecodedFormat::Rgba8));
        // JPEG is lossy; the tint must survive, not the exact bytes.
        assert!(
            (decoded.frames[0].layers[0][0] as i32 - 200).abs() <= 8
                && (decoded.frames[0].layers[0][2] as i32 - 30).abs() <= 8,
            "decoded as JPEG pixels, got {:?}",
            &decoded.frames[0].layers[0][..4]
        );
    }

    /// A file with no (or an unknown) extension still decodes when the magic
    /// bytes identify it.
    #[test]
    fn content_decodes_without_any_extension() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pixels: Vec<u8> = [10, 20, 30, 255].repeat(4);
        for name in ["noext", "odd.txt"] {
            let path = dir.path().join(name);
            std::fs::write(&path, encode_rgba_png(&pixels, 2, 2, None)).expect("write");
            let decoded = load_image(&path).expect("content decides, not the extension");
            assert_eq!((decoded.width, decoded.height), (2, 2), "{name}");
        }
    }

    /// A TGA (no header magic) still decodes via its extension — the fallback
    /// when the sniff is silent.
    #[test]
    fn tga_decodes_through_its_extension() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("still.tga");
        let pixels: Vec<u8> = [10, 20, 30, 255, 40, 50, 60, 255].repeat(2);
        std::fs::write(&path, encode_rgba_tga(&pixels, 2, 2)).expect("write");

        assert_eq!(sniff_format(&path), None, "TGA carries no magic bytes");
        let decoded = load_image(&path).expect("extension fallback must decode TGA");
        assert_eq!((decoded.width, decoded.height), (2, 2));
        assert_eq!(decoded.frames[0].layers[0], pixels);
    }

    /// Unknown bytes keep today's failure and classification: the decoder runs
    /// with no format and fails as an unsupported-format error.
    #[test]
    fn unknown_bytes_still_fail_as_unsupported_format() {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in ["blob.png", "blob"] {
            let path = dir.path().join(name);
            std::fs::write(&path, b"this is not an image format at all").expect("write");
            let err = match load_image(&path) {
                Ok(_) => panic!("{name} must fail"),
                Err(e) => e,
            };
            assert!(
                matches!(err, DecodeError::UnsupportedFormat(_)),
                "{name}: {err:?}"
            );
            assert!(err.is_unsupported_format(), "{name}: {err:?}");
        }
    }

    /// A real DDS named `.png` routes to the `image_dds` path: the BC blocks
    /// stay compressed when allowed, exactly as for a `.dds` file.
    #[test]
    fn dds_content_routes_to_the_dds_path_regardless_of_extension() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("tex.png");
        let blocks: Vec<u8> = (0..32u8).collect();
        let dds = new_dxgi_dds(8, 8, image_dds::ddsfile::DxgiFormat::BC1_UNorm);
        write_dds_with_data(&path, dds, blocks);

        let decoded = load_image_opts(
            &path,
            DecodeOptions {
                allow_bc: true,
                max_dim: 16384,
                animation: AnimationMode::AllFrames,
            },
        )
        .expect("load_image_opts ok");
        assert_eq!(decoded.format, DecodedFormat::Bc(BcKind::Bc1));
        assert_eq!(decoded.color_space, ColorSpace::Linear);
    }

    /// A JPEG named `.dds` falls back to its content instead of failing the
    /// DDS header parse.
    #[test]
    fn lying_dds_extension_decodes_the_real_format() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("photo.dds");
        std::fs::write(&path, encode_rgb_jpeg(&[9, 9, 9], 1, 1)).expect("write");

        let decoded = load_image(&path).expect("lying .dds must decode by content");
        assert_eq!((decoded.width, decoded.height), (1, 1));
    }

    /// An EXR named `.png` keeps its linear colour space and HDR range: the
    /// sniffed format, not the file name, picks the colour space.
    #[test]
    fn hdr_content_keeps_linear_despite_a_lying_extension() {
        use ::image::codecs::openexr::OpenExrEncoder;
        use ::image::{ExtendedColorType, ImageEncoder};

        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("scene.png");
        let pixels: [f32; 3] = [2.0, 0.5, 0.25];
        // f32 pixels as the byte buffer `write_image` expects (Rgb32F, 1x1).
        let bytes: Vec<u8> = pixels.iter().flat_map(|f| f.to_le_bytes()).collect();
        let mut out = std::io::Cursor::new(Vec::new());
        OpenExrEncoder::new(&mut out)
            .write_image(&bytes, 1, 1, ExtendedColorType::Rgb32F)
            .expect("encode exr");
        std::fs::write(&path, out.into_inner()).expect("write");

        assert_eq!(sniff_format(&path), Some(ImageFormat::OpenExr));
        let decoded = load_image(&path).expect("lying extension must still decode");
        assert_eq!(decoded.color_space, ColorSpace::Linear);
        assert_eq!(decoded.format, DecodedFormat::Float16);
        // The >1.0 value survives the f16 HDR path.
        let value =
            half::f16::from_le_bytes(decoded.frames[0].layers[0][0..2].try_into().expect("f16"))
                .to_f32();
        assert_eq!(value, 2.0);
    }

    /// A renamed GIF still animates: the frame stream sniffs the content, not
    /// the extension.
    #[test]
    fn renamed_gif_still_animates() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("anim.jpg");
        let gif = encode_animated_gif(
            &[[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]],
            2,
            2,
            40,
        );
        std::fs::write(&path, gif).expect("write");

        assert_eq!(sniff_format(&path), Some(ImageFormat::Gif));
        let decoded = load_image_opts(&path, all_frames()).expect("load_image_opts ok");
        assert_eq!(decoded.frames.len(), 3);
        assert!(decoded.animation.is_some());
    }

    /// `detect_format`: content first, extension fallback, `None` when both
    /// are silent.
    #[test]
    fn detect_format_sniffs_then_falls_back_to_the_extension() {
        let dir = tempfile::tempdir().expect("tempdir");

        let path = dir.path().join("lying.png");
        std::fs::write(&path, encode_rgb_jpeg(&[1, 2, 3], 1, 1)).expect("write");
        assert_eq!(detect_format(&path), Some(ImageFormat::Jpeg));

        let path = dir.path().join("plain.tga");
        std::fs::write(&path, encode_rgba_tga(&[1, 2, 3, 255], 1, 1)).expect("write");
        assert_eq!(detect_format(&path), Some(ImageFormat::Tga));

        let path = dir.path().join("garbage");
        std::fs::write(&path, b"not an image").expect("write");
        assert_eq!(detect_format(&path), None);

        let path = dir.path().join("garbage.png");
        std::fs::write(&path, b"not an image").expect("write");
        assert_eq!(detect_format(&path), Some(ImageFormat::Png));
    }

    #[test]
    fn load_frame_falls_back_to_the_still_decoder() {
        // A plain PNG never opens an animation stream; frame indices other
        // than 0 hit the "not found" arm, not the animation path.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("plain.png");
        std::fs::write(
            &path,
            encode_rgba_png(&[1, 2, 3, 255, 4, 5, 6, 255], 2, 1, None),
        )
        .expect("write fixture");
        let (rgba, w, h) = load_frame(&path, 0).expect("still frame");
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, vec![1, 2, 3, 255, 4, 5, 6, 255]);
        // A still has one frame; the still decoder returns it for any index.
        // The only caller passes current_frame, which is 0 for stills.
        assert_eq!(load_frame(&path, 1).expect("still frame"), (rgba, 2, 1));
        // A missing file surfaces as FileNotFound, not InvalidData.
        assert!(matches!(
            load_frame(&dir.path().join("gone.png"), 0),
            Err(DecodeError::FileNotFound(_))
        ));
    }

    #[test]
    fn decode_error_display_covers_every_arm() {
        let cases: &[(DecodeError, &str)] = &[
            (
                DecodeError::UnsupportedFormat("no".into()),
                "Failed to decode image: no",
            ),
            (
                DecodeError::UnknownFormat("huh".into()),
                "Failed to guess format: huh",
            ),
            (
                DecodeError::OutOfMemory,
                "Out of memory while decoding image",
            ),
            (
                DecodeError::ColorNotSupported,
                "Image colour type is not supported",
            ),
            (DecodeError::ReadError, "Failed to read image data"),
            (DecodeError::WriteError, "Failed to write image data"),
            (
                DecodeError::InvalidData("bad".into()),
                "Failed to decode image: bad",
            ),
            (
                DecodeError::FileNotFound("gone".into()),
                "Failed to open file: gone",
            ),
            (DecodeError::Aborted, "Image decoding was aborted"),
            (
                DecodeError::GrayscaleOnly,
                "Only grayscale images are supported",
            ),
            (
                DecodeError::OtherComponentsRequired,
                "Image requires other colour components",
            ),
            (
                DecodeError::SizeNotSupported,
                "Image dimensions are not supported",
            ),
            (
                DecodeError::CantGetInformation,
                "Could not read image information",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(&err.to_string(), expected, "{err:?}");
        }
    }
}
