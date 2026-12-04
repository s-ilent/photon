//! Batch conversion engine (Roadmap.md §5): file list × operation chain ×
//! target format → output folder.
//!
//! This is deliberately the GPU-free core: it decodes through
//! [`crate::image_loader::load_image`] (CPU), applies a chain of pure
//! operations, and encodes with the `image` crate. JPEG XL HDR output is the
//! exception: a float source goes through the lossless PQ encoder with the
//! chain applied to the f32 buffer. There is no UI, no `PhotonApp`, and no wgpu
//! here.
//!
//! **[`run_batch`] fans the jobs out across CPU cores with `rayon`.**
//!
//! Scope: the cheap chain steps (format, resize, rotate/flip,
//! grayscale/negative). Convolution filters run on CPU until a `wgpu`
//! compute pass replaces them (Roadmap §5b); CPU stays as the fallback.

use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use ::image::codecs::bmp::BmpEncoder;
use ::image::codecs::gif::GifEncoder;
use ::image::codecs::jpeg::JpegEncoder;
use ::image::codecs::png::{CompressionType, PngEncoder};
use ::image::codecs::tga::TgaEncoder;
use ::image::codecs::tiff::TiffEncoder;
use ::image::codecs::webp::WebPEncoder;
use ::image::{ExtendedColorType, ImageEncoder};

use crate::app::image_op::{self, ImageOp};
use crate::image_loader::load_image;

/// Per-format encoder settings, threaded into [`OutputFormat::encode`] and the
/// conversion entry points. WebP output is lossless-only in `image` 0.25 and
/// `TiffEncoder` exposes no compression selector, so neither has a knob here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SaveOptions {
    /// JPEG quality, 1..=100.
    pub jpeg_quality: u8,
    /// PNG DEFLATE effort.
    pub png_compression: CompressionType,
    /// Carry the source's Exif/XMP/IPTC/ICC blocks into the output (Roadmap
    /// §9). JPEG and PNG only; see [`crate::app::metadata`].
    pub preserve_metadata: bool,
    /// Keep an HDR source's float range when the target is JPEG XL. The
    /// operation chain runs on the float buffer. Without this, the batch clips
    /// through RGBA8.
    pub preserve_hdr: bool,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self {
            jpeg_quality: 90,
            png_compression: CompressionType::Default,
            preserve_metadata: true,
            preserve_hdr: true,
        }
    }
}

/// Output format for a converted file, with the extension used for the target
/// path and the matching `image`-crate encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputFormat {
    Png,
    Jpeg,
    Gif,
    Bmp,
    Tiff,
    Webp,
    Tga,
    /// JPEG XL. Encodable only when the `jxl-encode` feature is on; the
    /// variant still exists so config/serialized recipes stay stable.
    #[allow(dead_code)]
    Jxl,
}

impl OutputFormat {
    pub(crate) fn extension(&self) -> &'static str {
        match self {
            OutputFormat::Png => "png",
            OutputFormat::Jpeg => "jpg",
            OutputFormat::Gif => "gif",
            OutputFormat::Bmp => "bmp",
            OutputFormat::Tiff => "tiff",
            OutputFormat::Webp => "webp",
            OutputFormat::Tga => "tga",
            OutputFormat::Jxl => "jxl",
        }
    }

    /// The container format the encoder produces, for metadata injection.
    /// `None` means the encoder writes its own boxes (JPEG XL).
    fn image_format(&self) -> Option<::image::ImageFormat> {
        Some(match self {
            OutputFormat::Png => ::image::ImageFormat::Png,
            OutputFormat::Jpeg => ::image::ImageFormat::Jpeg,
            OutputFormat::Gif => ::image::ImageFormat::Gif,
            OutputFormat::Bmp => ::image::ImageFormat::Bmp,
            OutputFormat::Tiff => ::image::ImageFormat::Tiff,
            OutputFormat::Webp => ::image::ImageFormat::WebP,
            OutputFormat::Tga => ::image::ImageFormat::Tga,
            OutputFormat::Jxl => return None,
        })
    }

    /// Encode an RGBA8 buffer to `writer`, honouring the per-format knobs in
    /// `options`. GIF output is a single frame; an animated source only ever
    /// reaches here as its first frame because `load_image` decodes one frame.
    fn encode<W: Write + Seek>(
        &self,
        rgba: &[u8],
        width: u32,
        height: u32,
        options: &SaveOptions,
        metadata: Option<&crate::app::metadata::MetadataBlocks>,
        mut writer: W,
    ) -> Result<(), String> {
        let _ = metadata;
        let rgba_color = ExtendedColorType::Rgba8;
        let result = match self {
            OutputFormat::Png => PngEncoder::new_with_quality(
                writer,
                options.png_compression,
                ::image::codecs::png::FilterType::Adaptive,
            )
            .write_image(rgba, width, height, rgba_color),
            OutputFormat::Jpeg => {
                // JPEG has no alpha channel; drop it.
                let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
                for px in rgba.as_chunks::<4>().0 {
                    rgb.extend_from_slice(&px[..3]);
                }
                JpegEncoder::new_with_quality(writer, options.jpeg_quality).write_image(
                    &rgb,
                    width,
                    height,
                    ExtendedColorType::Rgb8,
                )
            }
            OutputFormat::Gif => {
                GifEncoder::new(writer).write_image(rgba, width, height, rgba_color)
            }
            OutputFormat::Bmp => {
                BmpEncoder::new(&mut writer).write_image(rgba, width, height, rgba_color)
            }
            OutputFormat::Tiff => {
                TiffEncoder::new(writer).write_image(rgba, width, height, rgba_color)
            }
            OutputFormat::Webp => {
                WebPEncoder::new_lossless(writer).write_image(rgba, width, height, rgba_color)
            }
            OutputFormat::Tga => {
                TgaEncoder::new(writer).write_image(rgba, width, height, rgba_color)
            }
            OutputFormat::Jxl => {
                #[cfg(feature = "jxl-encode")]
                {
                    crate::app::saver::encode_jxl_bytes(rgba, width, height, metadata)
                        .map_err(|e| {
                            ::image::ImageError::IoError(std::io::Error::other(e))
                        })
                        .and_then(|bytes| {
                            writer
                                .write_all(&bytes)
                                .map_err(::image::ImageError::IoError)
                        })
                }
                #[cfg(not(feature = "jxl-encode"))]
                {
                    Err(::image::ImageError::IoError(std::io::Error::other(
                        "JPEG XL output is not built into this binary",
                    )))
                }
            }
        };
        result.map_err(|e| e.to_string())
    }
}

/// Outcome of one file's conversion. Mirrors the Roadmap Appendix A status
/// vocabulary (Success / Skipped / Failed) minus the interactive `Aborted`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileStatus {
    Success,
    /// Intentionally not converted (e.g. target already exists under `Skip`).
    Skipped(String),
    /// The file could not be converted; the batch keeps going.
    Failed(String),
}

/// What to do when a target file already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OverwritePolicy {
    Overwrite,
    Skip,
    /// Resolved by the batch UI's dialog (yes / yes-to-all / no / cancel).
    /// Headlessly there is no one to ask, so a pre-existing target is treated
    /// as [`FileStatus::Skipped`].
    Ask,
}

/// Answer at one interactive overwrite prompt (Roadmap §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OverwriteDecision {
    /// Overwrite this target only.
    Overwrite,
    /// Overwrite this and every later target without asking again.
    OverwriteAll,
    /// Skip this target only.
    Skip,
    /// Skip this and every later existing target without asking again.
    SkipAll,
    /// Stop the run; this and every later job report `Skipped("cancelled")`.
    Cancel,
}

/// One unit of work: convert `source` into `target_dir` as `format`, after
/// applying `operations`. Encoder settings come from [`SaveOptions`].
#[derive(Debug, Clone)]
pub(crate) struct ConversionJob {
    pub source: PathBuf,
    pub target_dir: PathBuf,
    pub format: OutputFormat,
    pub operations: Vec<ImageOp>,
}

/// Target path for a job: the source stem plus the output extension in the
/// target folder. Appending keeps a dot in the stem (`a.v2` stays `a.v2.png`
/// rather than losing `.v2` to `with_extension`).
fn target_path(job: &ConversionJob) -> Result<PathBuf, FileStatus> {
    let Some(stem) = job.source.file_stem() else {
        return Err(FileStatus::Failed(format!(
            "source has no file name: {}",
            job.source.display()
        )));
    };
    let mut file_name = stem.to_os_string();
    file_name.push(".");
    file_name.push(job.format.extension());
    Ok(job.target_dir.join(file_name))
}

/// Convert a single file. Never panics on I/O or decode failure — every failure
/// comes back as [`FileStatus::Failed`] (or [`FileStatus::Skipped`]) so one bad
/// file cannot abort a batch.
pub(crate) fn convert_file(
    job: &ConversionJob,
    policy: OverwritePolicy,
    options: &SaveOptions,
) -> FileStatus {
    let target = match target_path(job) {
        Ok(target) => target,
        Err(status) => return status,
    };

    // Never write over an input, however the overwrite policy is set: the
    // alongside-input default collides when the format is unchanged.
    if target == job.source {
        return FileStatus::Skipped("output equals input".to_string());
    }

    if target.exists() {
        match policy {
            OverwritePolicy::Overwrite => {}
            // `Ask` cannot be answered headlessly; treat it as `Skip`.
            OverwritePolicy::Skip | OverwritePolicy::Ask => {
                return FileStatus::Skipped("exists".to_string());
            }
        }
    }

    write_converted(job, options, &target)
}

/// As [`convert_file`], but asks `ask` about each existing target and keeps the
/// session decision (`OverwriteAll` / `SkipAll` / `Cancel`) in `session`.
fn convert_file_ask<G>(
    job: &ConversionJob,
    options: &SaveOptions,
    session: &mut Option<OverwriteDecision>,
    ask: &mut G,
) -> FileStatus
where
    G: FnMut(PathBuf) -> OverwriteDecision,
{
    let target = match target_path(job) {
        Ok(target) => target,
        Err(status) => return status,
    };

    if target == job.source {
        return FileStatus::Skipped("output equals input".to_string());
    }

    if target.exists() {
        let decision = match *session {
            Some(decision) => decision,
            None => {
                let answer = ask(target.clone());
                if matches!(
                    answer,
                    OverwriteDecision::OverwriteAll
                        | OverwriteDecision::SkipAll
                        | OverwriteDecision::Cancel
                ) {
                    *session = Some(answer);
                }
                answer
            }
        };
        match decision {
            OverwriteDecision::Overwrite | OverwriteDecision::OverwriteAll => {}
            OverwriteDecision::Skip | OverwriteDecision::SkipAll => {
                return FileStatus::Skipped("exists".to_string());
            }
            OverwriteDecision::Cancel => {
                return FileStatus::Skipped("cancelled".to_string());
            }
        }
    }

    write_converted(job, options, &target)
}

/// Decode, apply the chain and encode one job into `target`.
fn write_converted(job: &ConversionJob, options: &SaveOptions, target: &Path) -> FileStatus {
    // Probe before writing: the source can never be the target, but a failure
    // here must not cost the conversion.
    let metadata = if options.preserve_metadata {
        crate::app::image_info::read_blocks(&job.source)
    } else {
        None
    };

    // HDR JXL keeps the float range. The operation chain runs on the f32
    // buffer; only an HDR source takes this route.
    #[cfg(feature = "jxl-encode")]
    if job.format == OutputFormat::Jxl
        && options.preserve_hdr
        && let Ok((rgb, width, height, peak, true)) =
            crate::image_loader::load_linear_f32(&job.source)
    {
        if let Err(e) = std::fs::create_dir_all(&job.target_dir) {
            return FileStatus::Failed(format!(
                "failed to create {}: {}",
                job.target_dir.display(),
                e
            ));
        }
        let (rgb, width, height) =
            image_op::apply_rgb_f32(rgb, width, height, &job.operations);
        return match crate::app::saver::encode_hdr_jxl_bytes(
            &rgb,
            width,
            height,
            peak,
            metadata.as_ref(),
        ) {
            Ok(encoded) => match std::fs::write(target, encoded) {
                Ok(()) => FileStatus::Success,
                Err(e) => FileStatus::Failed(format!("failed to write {}: {}", target.display(), e)),
            },
            Err(e) => FileStatus::Failed(e),
        };
    }

    let decoded = match load_image(&job.source) {
        Ok(decoded) => decoded,
        Err(e) => return FileStatus::Failed(e.to_string()),
    };
    // Batch conversion is single-image: an animated source flattens to its
    // first frame, matching the first-frame-only decode options.
    let Some(layer) = decoded
        .frames
        .into_iter()
        .next()
        .and_then(|frame| frame.layers.into_iter().next())
    else {
        return FileStatus::Failed("decoded image has no layers".to_string());
    };
    let (rgba, width, height) =
        image_op::apply(layer, decoded.width, decoded.height, &job.operations);

    if let Err(e) = std::fs::create_dir_all(&job.target_dir) {
        return FileStatus::Failed(format!(
            "failed to create {}: {}",
            job.target_dir.display(),
            e
        ));
    }

    // Encode into memory so metadata can be spliced in before the file exists.
    let mut encoded = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut encoded);
        if let Err(e) = job
            .format
            .encode(&rgba, width, height, options, metadata.as_ref(), &mut cursor)
        {
            return FileStatus::Failed(e);
        }
    }
    if let Some(format) = job.format.image_format()
        && let Some(blocks) = metadata.as_ref()
    {
        crate::app::metadata::inject(&mut encoded, format, blocks, width, height);
    }
    if let Err(e) = std::fs::write(target, encoded) {
        return FileStatus::Failed(format!("failed to write {}: {}", target.display(), e));
    }

    FileStatus::Success
}

/// Serial run with an interactive overwrite handshake. Used when the policy is
/// [`OverwritePolicy::Ask`]: the worker must block on the user, so `rayon`
/// parallelism would buy nothing. `ask` receives each conflicting target and
/// returns the user's choice; a dropped reply is the caller's business (the UI
/// passes `Skip`).
///
/// Reports progress after every job, including ones skipped after `Cancel`, so
/// the bar still reaches `total`. `Cancel` stops all further work.
pub(crate) fn run_batch_with_ask<F, G>(
    jobs: &[ConversionJob],
    options: &SaveOptions,
    mut on_progress: F,
    mut ask: G,
) -> Vec<FileStatus>
where
    F: FnMut(usize, usize),
    G: FnMut(PathBuf) -> OverwriteDecision,
{
    let total = jobs.len();
    let mut statuses = Vec::with_capacity(total);
    let mut session: Option<OverwriteDecision> = None;
    for (index, job) in jobs.iter().enumerate() {
        let status = match session {
            Some(OverwriteDecision::Cancel) => FileStatus::Skipped("cancelled".to_string()),
            Some(OverwriteDecision::OverwriteAll) => {
                convert_file(job, OverwritePolicy::Overwrite, options)
            }
            Some(OverwriteDecision::SkipAll) => convert_file(job, OverwritePolicy::Skip, options),
            _ => convert_file_ask(job, options, &mut session, &mut ask),
        };
        statuses.push(status);
        on_progress(index + 1, total);
    }
    statuses
}

/// Convert every job, in parallel, returning one status per job in the same
/// order as `jobs`. Failures are per-file and never abort the batch.
///
/// `rayon`'s work-stealing `par_iter` bounds (and reuses) the thread pool;
/// `collect` preserves input order, so callers can zip statuses to jobs.
///
/// The Batch Convert window drives [`run_batch_with_progress`] directly so it
/// can show a progress bar; this headless entry stays for tests and callers
/// with no UI.
#[allow(dead_code)]
pub(crate) fn run_batch(
    jobs: &[ConversionJob],
    policy: OverwritePolicy,
    options: &SaveOptions,
) -> Vec<FileStatus> {
    run_batch_with_progress(jobs, policy, options, |_, _| {})
}

/// As [`run_batch`], but calls `on_progress(done, total)` from the worker
/// threads as each job completes. `done` counts completions across all
/// threads (not per-thread), so progress is determinate and monotonic.
pub(crate) fn run_batch_with_progress<F: Fn(usize, usize) + Sync>(
    jobs: &[ConversionJob],
    policy: OverwritePolicy,
    options: &SaveOptions,
    on_progress: F,
) -> Vec<FileStatus> {
    use rayon::prelude::*;
    let total = jobs.len();
    let done = AtomicUsize::new(0);
    jobs.par_iter()
        .map(|job| {
            let status = convert_file(job, policy, options);
            let completed = done.fetch_add(1, Ordering::Relaxed) + 1;
            on_progress(completed, total);
            status
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Batch rename (Roadmap §5): mask tokens over the queued source files.
// ---------------------------------------------------------------------------

/// Per-file data a rename mask expands against: the file name parts and
/// filesystem metadata, plus the headers-only image probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenameData {
    /// File stem (`photo` for `photo.png`).
    pub stem: String,
    /// Extension without the dot (`png`).
    pub ext: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// `None` when the header probe failed; the image-attribute tokens then
    /// report an error instead of renaming with wrong values.
    pub image: Option<RenameImage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RenameImage {
    pub width: u32,
    pub height: u32,
    /// Stored bits per pixel; `None` when the format does not expose it.
    pub bpp: Option<u32>,
}

/// The asynchronous probe cache entry the window keeps per queued file.
#[derive(Debug, Clone)]
pub(crate) enum RenameProbeState {
    Pending,
    Ready(RenameData),
    Failed(String),
}

/// Outcome of one row's rename after Apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RenameStatus {
    Renamed,
    /// The computed name equals the current one; nothing was touched.
    Unchanged,
    Failed(String),
}

/// Collect the filesystem metadata and header probe for one queued file.
pub(crate) fn probe_rename_data(path: &Path) -> Result<RenameData, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| format!("source has no file name: {}", path.display()))?;
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let image = crate::app::image_info::probe(path)
        .ok()
        .map(|info| RenameImage {
            width: info.width,
            height: info.height,
            bpp: (info.bits_per_pixel > 0).then_some(u32::from(info.bits_per_pixel)),
        });
    Ok(RenameData {
        stem,
        ext,
        size: meta.len(),
        modified: meta.modified().ok(),
        image,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenameToken {
    Name,
    Ext,
    Size,
    Date,
    Time,
    Width,
    Height,
    Bpp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MaskPiece {
    Text(String),
    Token(RenameToken),
    Counter {
        start: u64,
        step: u64,
        digits: usize,
    },
}

/// A validated mask. Parse once per frame, then expand it per file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedMask {
    pieces: Vec<MaskPiece>,
    uses_ext: bool,
    needs_image: bool,
}

impl ParsedMask {
    /// True when the mask references `{width}`, `{height}` or `{bpp}`, so the
    /// preview must wait for the header probe.
    pub(crate) fn needs_image(&self) -> bool {
        self.needs_image
    }

    /// Expand the mask for the file at `index` (0-based, for counters). The
    /// source extension is appended unless the mask already carries `{ext}`.
    pub(crate) fn expand(&self, data: &RenameData, index: usize) -> Result<String, String> {
        let mut out = String::new();
        for piece in &self.pieces {
            match piece {
                MaskPiece::Text(text) => out.push_str(text),
                MaskPiece::Token(token) => match token {
                    RenameToken::Name => out.push_str(&data.stem),
                    RenameToken::Ext => out.push_str(&data.ext),
                    RenameToken::Size => {
                        out.push_str(&crate::app::image_info::format_size(data.size))
                    }
                    RenameToken::Date => out.push_str(&crate::app::image_info::format_date(
                        data.modified
                            .ok_or_else(|| format!("{} has no modification time", data.stem))?,
                    )),
                    RenameToken::Time => out.push_str(&crate::app::image_info::format_time(
                        data.modified
                            .ok_or_else(|| format!("{} has no modification time", data.stem))?,
                    )),
                    RenameToken::Width => {
                        out.push_str(&self.image(data)?.width.to_string());
                    }
                    RenameToken::Height => {
                        out.push_str(&self.image(data)?.height.to_string());
                    }
                    RenameToken::Bpp => {
                        let bpp = self.image(data)?.bpp.ok_or_else(|| {
                            "image format does not report bits per pixel".to_string()
                        })?;
                        out.push_str(&bpp.to_string());
                    }
                },
                MaskPiece::Counter {
                    start,
                    step,
                    digits,
                } => {
                    let value = start.saturating_add(step.saturating_mul(index as u64));
                    if *digits == 0 {
                        out.push_str(&value.to_string());
                    } else {
                        out.push_str(&format!("{value:0width$}", width = *digits));
                    }
                }
            }
        }
        if !self.uses_ext && !data.ext.is_empty() {
            out.push('.');
            out.push_str(&data.ext);
        }
        Ok(out)
    }

    /// Expand, apply the literal search/replace to the computed name, then
    /// validate it as a single path component.
    pub(crate) fn compute(
        &self,
        data: &RenameData,
        index: usize,
        search: &str,
        replace: &str,
    ) -> Result<String, String> {
        let mut name = self.expand(data, index)?;
        if !search.is_empty() {
            name = name.replace(search, replace);
        }
        validate_file_name(&name)?;
        Ok(name)
    }

    fn image<'a>(&self, data: &'a RenameData) -> Result<&'a RenameImage, String> {
        data.image.as_ref().ok_or_else(|| {
            format!(
                "image attributes unavailable for {} (probe failed)",
                data.stem
            )
        })
    }
}

/// Parse a mask. Unknown or malformed tokens are errors, so a typo can never
/// silently produce a name: nothing is renamed until the mask parses.
pub(crate) fn parse_mask(mask: &str) -> Result<ParsedMask, String> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut uses_ext = false;
    let mut needs_image = false;
    let mut rest = mask;

    while let Some(index) = rest.find(['{', '<']) {
        let opener = rest[index..].chars().next().expect("find matched a char");
        text.push_str(&rest[..index]);
        let after = &rest[index + opener.len_utf8()..];
        if opener == '{' {
            let Some(end) = after.find('}') else {
                return Err(format!("unclosed token in mask: {}", &mask[index..]));
            };
            let name = after[..end].trim();
            let token = match name.to_ascii_lowercase().as_str() {
                "name" => RenameToken::Name,
                "ext" => RenameToken::Ext,
                "size" => RenameToken::Size,
                "date" => RenameToken::Date,
                "time" => RenameToken::Time,
                "width" => RenameToken::Width,
                "height" => RenameToken::Height,
                "bpp" => RenameToken::Bpp,
                _ => return Err(format!("unknown token {{{name}}}")),
            };
            if token == RenameToken::Ext {
                uses_ext = true;
            }
            if matches!(
                token,
                RenameToken::Width | RenameToken::Height | RenameToken::Bpp
            ) {
                needs_image = true;
            }
            if !text.is_empty() {
                pieces.push(MaskPiece::Text(std::mem::take(&mut text)));
            }
            pieces.push(MaskPiece::Token(token));
            rest = &after[end + 1..];
        } else {
            let Some(end) = after.find('>') else {
                return Err(format!("unclosed counter in mask: {}", &mask[index..]));
            };
            let body = &after[..end];
            if !text.is_empty() {
                pieces.push(MaskPiece::Text(std::mem::take(&mut text)));
            }
            pieces.push(parse_counter(body)?);
            rest = &after[end + 1..];
        }
    }
    text.push_str(rest);
    if !text.is_empty() {
        pieces.push(MaskPiece::Text(text));
    }
    Ok(ParsedMask {
        pieces,
        uses_ext,
        needs_image,
    })
}

/// Parse the `<start,step,digits>` counter token body.
fn parse_counter(body: &str) -> Result<MaskPiece, String> {
    let parts: Vec<&str> = body.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return Err(format!(
            "invalid counter <{body}>: expected <start,step,digits>"
        ));
    }
    let parse = |value: &str, what: &str| {
        value
            .parse::<u64>()
            .map_err(|_| format!("invalid counter {what} in <{body}>"))
    };
    let start = parse(parts[0], "start")?;
    let step = parse(parts[1], "step")?;
    let digits: usize = parts[2]
        .parse()
        .map_err(|_| format!("invalid counter digits in <{body}>"))?;
    if digits > 12 {
        return Err(format!("invalid counter <{body}>: digits must be 0..=12"));
    }
    Ok(MaskPiece::Counter {
        start,
        step,
        digits,
    })
}

/// One-shot helper for tests and non-UI callers.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn compute_new_name(
    mask: &str,
    search: &str,
    replace: &str,
    data: &RenameData,
    index: usize,
) -> Result<String, String> {
    parse_mask(mask)?.compute(data, index, search, replace)
}

/// A rename target must be one path component: a mask that produces a
/// separator would otherwise move the file into another folder.
pub(crate) fn validate_file_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("the mask produced an empty file name".to_string());
    }
    if name == "." || name == ".." {
        return Err(format!("invalid file name: {name}"));
    }
    if name.contains('/') || name.contains('\\') {
        return Err(format!(
            "file name must not contain a path separator: {name}"
        ));
    }
    if name.contains('\0') {
        return Err("file name must not contain a NUL byte".to_string());
    }
    Ok(())
}

/// Compute every target and refuse the whole plan when any target is unsafe:
/// duplicate targets, or a target that exists on disk and is not itself a
/// source that is moving away. A target equal to its own source is a no-op.
pub(crate) fn plan_renames(files: &[PathBuf], names: &[String]) -> Result<Vec<PathBuf>, String> {
    if files.len() != names.len() {
        return Err(format!(
            "rename plan has {} names for {} files",
            names.len(),
            files.len()
        ));
    }
    let mut targets = Vec::with_capacity(files.len());
    for (file, name) in files.iter().zip(names) {
        validate_file_name(name)?;
        let dir = file
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        targets.push(dir.join(name));
    }

    let mut seen = std::collections::HashMap::new();
    for (index, target) in targets.iter().enumerate() {
        if let Some(previous) = seen.insert(target.clone(), index) {
            return Err(format!(
                "two files would be renamed to “{}” (rows {} and {})",
                target.display(),
                previous + 1,
                index + 1
            ));
        }
    }

    let moving: std::collections::HashMap<&Path, bool> = files
        .iter()
        .zip(&targets)
        .map(|(source, target)| (source.as_path(), source != target))
        .collect();
    for (source, target) in files.iter().zip(&targets) {
        if source == target {
            continue;
        }
        if target.exists() && moving.get(target.as_path()) != Some(&true) {
            return Err(format!("target already exists: {}", target.display()));
        }
    }
    Ok(targets)
}

/// Rename every file whose target differs from its source, in two phases so
/// swaps and chains work: stage all sources under temporary names in their own
/// folder, then move each staged file onto its target. Any phase-1 failure
/// rolls the staged files back; a phase-2 failure puts that file back under its
/// old name when possible and reports where it was left otherwise.
pub(crate) fn run_renames(files: &[PathBuf], targets: &[PathBuf]) -> Vec<RenameStatus> {
    let mut statuses = vec![RenameStatus::Unchanged; files.len()];
    let mut staged: Vec<Option<PathBuf>> = vec![None; files.len()];

    for (index, (source, target)) in files.iter().zip(targets).enumerate() {
        if source == target {
            continue;
        }
        let temp = temporary_name(source, index);
        match std::fs::rename(source, &temp) {
            Ok(()) => staged[index] = Some(temp),
            Err(e) => {
                for (done, source) in files.iter().enumerate().take(index) {
                    if let Some(temp) = staged[done].take() {
                        let _ = std::fs::rename(&temp, source);
                    }
                }
                statuses[index] = RenameStatus::Failed(format!("{}: {e}", source.display()));
                return statuses;
            }
        }
    }

    for (index, (source, target)) in files.iter().zip(targets).enumerate() {
        let Some(temp) = staged[index].take() else {
            continue;
        };
        match std::fs::rename(&temp, target) {
            Ok(()) => statuses[index] = RenameStatus::Renamed,
            Err(e) => {
                statuses[index] = if std::fs::rename(&temp, source).is_ok() {
                    RenameStatus::Failed(format!("{}: {e}", target.display()))
                } else {
                    RenameStatus::Failed(format!(
                        "{}: {e} (file left at {})",
                        target.display(),
                        temp.display()
                    ))
                };
            }
        }
    }
    statuses
}

/// A temporary name in the source's own folder, so the rename stays on one
/// filesystem. The pid and nanos keep concurrent runs apart.
fn temporary_name(source: &Path, slot: usize) -> PathBuf {
    let dir = source
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos())
        .unwrap_or(0);
    for attempt in 0..1000 {
        let candidate = dir.join(format!(".photon-rename-{pid}-{slot}-{nanos}-{attempt}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!(".photon-rename-{pid}-{slot}-{nanos}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::image::{Rgba, RgbaImage};

    #[test]
    fn output_format_extensions() {
        assert_eq!(OutputFormat::Png.extension(), "png");
        assert_eq!(OutputFormat::Jpeg.extension(), "jpg");
        assert_eq!(OutputFormat::Gif.extension(), "gif");
        assert_eq!(OutputFormat::Bmp.extension(), "bmp");
        assert_eq!(OutputFormat::Tiff.extension(), "tiff");
        assert_eq!(OutputFormat::Webp.extension(), "webp");
        assert_eq!(OutputFormat::Tga.extension(), "tga");
        assert_eq!(OutputFormat::Jxl.extension(), "jxl");
    }

    #[test]
    fn convert_never_writes_over_its_own_input() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("in.png");
        RgbaImage::from_pixel(2, 2, Rgba([1, 2, 3, 255]))
            .save(&source)
            .expect("save source");

        // Same folder, same format: the target IS the input.
        let job = ConversionJob {
            source: source.clone(),
            target_dir: dir.path().to_path_buf(),
            format: OutputFormat::Png,
            operations: Vec::new(),
        };

        assert_eq!(
            convert_file(&job, OverwritePolicy::Overwrite, &SaveOptions::default()),
            FileStatus::Skipped("output equals input".to_string()),
            "even Overwrite must not touch the input"
        );
        let before = std::fs::read(&source).expect("read source");
        assert_eq!(
            std::fs::metadata(&source)
                .expect("source still there")
                .len() as usize,
            before.len()
        );
    }

    #[test]
    fn overwrite_skip_leaves_existing_target() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("in.png");
        RgbaImage::from_pixel(2, 2, Rgba([1, 2, 3, 255]))
            .save(&source)
            .expect("save source");

        let out_dir = dir.path().join("out");
        std::fs::create_dir_all(&out_dir).expect("create out dir");
        let existing = out_dir.join("in.jpg");
        std::fs::write(&existing, b"already here").expect("seed target");

        let job = ConversionJob {
            source,
            target_dir: out_dir,
            format: OutputFormat::Jpeg,
            operations: Vec::new(),
        };

        assert_eq!(
            convert_file(&job, OverwritePolicy::Skip, &SaveOptions::default()),
            FileStatus::Skipped("exists".to_string())
        );
        assert_eq!(
            std::fs::read(&existing).expect("read target"),
            b"already here",
            "skip must not modify the existing target"
        );
        assert_eq!(
            convert_file(&job, OverwritePolicy::Ask, &SaveOptions::default()),
            FileStatus::Skipped("exists".to_string())
        );
    }

    #[test]
    fn convert_file_png_to_jpeg_end_to_end() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("photo.png");
        RgbaImage::from_pixel(4, 3, Rgba([10, 20, 30, 255]))
            .save(&source)
            .expect("save source");

        let out_dir = dir.path().join("converted");
        let job = ConversionJob {
            source,
            target_dir: out_dir.clone(),
            format: OutputFormat::Jpeg,
            operations: Vec::new(),
        };

        let options = SaveOptions {
            jpeg_quality: 85,
            ..Default::default()
        };
        assert_eq!(
            convert_file(&job, OverwritePolicy::Overwrite, &options),
            FileStatus::Success
        );

        let target = out_dir.join("photo.jpg");
        assert!(
            target.exists(),
            "target {} was not written",
            target.display()
        );
        let decoded = ::image::open(&target).expect("decode jpeg result");
        assert_eq!((decoded.width(), decoded.height()), (4, 3));
    }

    #[test]
    fn run_batch_reports_one_status_per_job() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out_dir = dir.path().join("out");

        let sources: Vec<PathBuf> = (0..4)
            .map(|i| {
                let path = dir.path().join(format!("img{i}.png"));
                RgbaImage::from_pixel(2, 2, Rgba([i as u8, 0, 0, 255]))
                    .save(&path)
                    .expect("save source");
                path
            })
            .collect();
        // Last job points at a missing file: it must fail without aborting.
        let missing = dir.path().join("missing.png");

        let mut jobs: Vec<ConversionJob> = sources
            .into_iter()
            .map(|source| ConversionJob {
                source,
                target_dir: out_dir.clone(),
                format: OutputFormat::Png,
                operations: Vec::new(),
            })
            .collect();
        jobs.push(ConversionJob {
            source: missing,
            target_dir: out_dir.clone(),
            format: OutputFormat::Png,
            operations: Vec::new(),
        });

        let statuses = run_batch(&jobs, OverwritePolicy::Overwrite, &SaveOptions::default());
        assert_eq!(statuses.len(), jobs.len());
        assert!(matches!(statuses[0], FileStatus::Success));
        assert!(matches!(statuses[1], FileStatus::Success));
        assert!(matches!(statuses[2], FileStatus::Success));
        assert!(matches!(statuses[3], FileStatus::Success));
        assert!(matches!(statuses[4], FileStatus::Failed(_)));
    }

    #[test]
    fn save_options_default_matches_the_ui_defaults() {
        let options = SaveOptions::default();
        assert_eq!(options.jpeg_quality, 90);
        assert_eq!(options.png_compression, CompressionType::Default);
        assert!(options.preserve_metadata);
    }

    #[test]
    fn run_batch_with_progress_counts_every_job() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out_dir = dir.path().join("out");
        let jobs: Vec<ConversionJob> = (0..3)
            .map(|i| {
                let source = dir.path().join(format!("p{i}.png"));
                RgbaImage::from_pixel(2, 2, Rgba([i as u8, 0, 0, 255]))
                    .save(&source)
                    .expect("save source");
                ConversionJob {
                    source,
                    target_dir: out_dir.clone(),
                    format: OutputFormat::Png,
                    operations: Vec::new(),
                }
            })
            .collect();

        let max_done = AtomicUsize::new(0);
        let seen_total = AtomicUsize::new(0);
        let statuses = run_batch_with_progress(
            &jobs,
            OverwritePolicy::Overwrite,
            &SaveOptions::default(),
            |done, total| {
                max_done.fetch_max(done, Ordering::Relaxed);
                seen_total.store(total, Ordering::Relaxed);
            },
        );

        assert_eq!(statuses.len(), jobs.len());
        assert!(statuses.iter().all(|s| matches!(s, FileStatus::Success)));
        assert_eq!(max_done.load(Ordering::Relaxed), 3);
        assert_eq!(seen_total.load(Ordering::Relaxed), 3);
    }

    // --- Interactive overwrite (Ask) --------------------------------------

    fn source_png(path: &Path) {
        RgbaImage::from_pixel(2, 2, Rgba([1, 2, 3, 255]))
            .save(path)
            .expect("save source");
    }

    fn conflict_job(source: &Path, out_dir: &Path) -> ConversionJob {
        ConversionJob {
            source: source.to_path_buf(),
            target_dir: out_dir.to_path_buf(),
            format: OutputFormat::Png,
            operations: Vec::new(),
        }
    }

    #[test]
    fn ask_overwrite_yes_replaces_the_target() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("in.png");
        source_png(&source);
        let out_dir = dir.path().join("out");
        std::fs::create_dir_all(&out_dir).expect("create out dir");
        let target = out_dir.join("in.png");
        std::fs::write(&target, b"old").expect("seed target");

        let mut asked = Vec::new();
        let statuses = run_batch_with_ask(
            &[conflict_job(&source, &out_dir)],
            &SaveOptions::default(),
            |_, _| {},
            |target| {
                asked.push(target);
                OverwriteDecision::Overwrite
            },
        );

        assert_eq!(asked, vec![out_dir.join("in.png")]);
        assert_eq!(statuses, vec![FileStatus::Success]);
        assert!(
            ::image::open(&target).is_ok(),
            "the target should have been replaced by a valid image"
        );
    }

    #[test]
    fn ask_no_leaves_the_target_alone() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("in.png");
        source_png(&source);
        let out_dir = dir.path().join("out");
        std::fs::create_dir_all(&out_dir).expect("create out dir");
        let target = out_dir.join("in.png");
        std::fs::write(&target, b"keep me").expect("seed target");

        let statuses = run_batch_with_ask(
            &[conflict_job(&source, &out_dir)],
            &SaveOptions::default(),
            |_, _| {},
            |_| OverwriteDecision::Skip,
        );

        assert_eq!(statuses, vec![FileStatus::Skipped("exists".to_string())]);
        assert_eq!(std::fs::read(&target).expect("read target"), b"keep me");
    }

    #[test]
    fn ask_yes_to_all_answers_once_for_every_later_conflict() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out_dir = dir.path().join("out");
        std::fs::create_dir_all(&out_dir).expect("create out dir");
        let jobs: Vec<ConversionJob> = (0..2)
            .map(|index| {
                let source = dir.path().join(format!("img{index}.png"));
                source_png(&source);
                std::fs::write(out_dir.join(format!("img{index}.png")), b"old").expect("seed");
                conflict_job(&source, &out_dir)
            })
            .collect();

        let mut calls = 0;
        let statuses = run_batch_with_ask(
            &jobs,
            &SaveOptions::default(),
            |_, _| {},
            |_| {
                calls += 1;
                OverwriteDecision::OverwriteAll
            },
        );

        assert_eq!(calls, 1, "Yes to all should settle every later conflict");
        assert!(statuses.iter().all(|status| status == &FileStatus::Success));
    }

    #[test]
    fn ask_no_to_all_answers_once_for_every_later_conflict() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out_dir = dir.path().join("out");
        std::fs::create_dir_all(&out_dir).expect("create out dir");
        let jobs: Vec<ConversionJob> = (0..2)
            .map(|index| {
                let source = dir.path().join(format!("img{index}.png"));
                source_png(&source);
                std::fs::write(out_dir.join(format!("img{index}.png")), b"old").expect("seed");
                conflict_job(&source, &out_dir)
            })
            .collect();

        let mut calls = 0;
        let statuses = run_batch_with_ask(
            &jobs,
            &SaveOptions::default(),
            |_, _| {},
            |_| {
                calls += 1;
                OverwriteDecision::SkipAll
            },
        );

        assert_eq!(calls, 1, "No to all should settle every later conflict");
        assert!(
            statuses
                .iter()
                .all(|status| status == &FileStatus::Skipped("exists".to_string()))
        );
    }

    #[test]
    fn ask_cancel_stops_the_run_and_skips_the_rest() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out_dir = dir.path().join("out");
        std::fs::create_dir_all(&out_dir).expect("create out dir");
        let jobs: Vec<ConversionJob> = (0..3)
            .map(|index| {
                let source = dir.path().join(format!("img{index}.png"));
                source_png(&source);
                if index > 0 {
                    std::fs::write(out_dir.join(format!("img{index}.png")), b"old").expect("seed");
                }
                conflict_job(&source, &out_dir)
            })
            .collect();

        let mut calls = 0;
        let mut progress = Vec::new();
        let statuses = run_batch_with_ask(
            &jobs,
            &SaveOptions::default(),
            |done, total| progress.push((done, total)),
            |_| {
                calls += 1;
                OverwriteDecision::Cancel
            },
        );

        assert_eq!(calls, 1, "cancel stops asking for later conflicts");
        assert_eq!(
            statuses,
            vec![
                FileStatus::Success,
                FileStatus::Skipped("cancelled".to_string()),
                FileStatus::Skipped("cancelled".to_string()),
            ]
        );
        assert_eq!(progress, vec![(1, 3), (2, 3), (3, 3)]);
        assert_eq!(
            std::fs::read(out_dir.join("img1.png")).expect("read target"),
            b"old",
            "cancelled conflicts must not be written"
        );
    }

    // --- Batch rename -----------------------------------------------------

    fn rename_data() -> RenameData {
        RenameData {
            stem: "photo".to_string(),
            ext: "png".to_string(),
            size: 2048,
            modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)),
            image: Some(RenameImage {
                width: 640,
                height: 480,
                bpp: Some(24),
            }),
        }
    }

    fn name(mask: &str, index: usize) -> String {
        compute_new_name(mask, "", "", &rename_data(), index).expect("mask should expand")
    }

    #[test]
    fn mask_expands_the_file_and_image_tokens() {
        let expanded = name("{name}.{ext}_{width}x{height}_{bpp}", 0);
        assert_eq!(expanded, "photo.png_640x480_24");
        assert!(name("{size}", 0).contains(&crate::app::image_info::format_size(2048)));
    }

    #[test]
    fn date_and_time_tokens_are_filesystem_safe() {
        // The source extension is appended after the token, so strip it first.
        let date = name("{date}", 0);
        let date = date.strip_suffix(".png").expect("extension is kept");
        assert_eq!(date.len(), 10, "date should be YYYY-MM-DD: {date}");
        assert_eq!(date.chars().filter(|c| *c == '-').count(), 2);
        let time = name("{time}", 0);
        let time = time.strip_suffix(".png").expect("extension is kept");
        assert_eq!(time.len(), 8, "time should be HH-MM-SS: {time}");
        assert!(!time.contains(':'), "colons are invalid on Windows");
    }

    #[test]
    fn counter_tokens_zero_pad_and_step() {
        assert_eq!(name("img_<1,1,3>", 0), "img_001.png");
        assert_eq!(name("img_<1,1,3>", 4), "img_005.png");
        assert_eq!(name("img_<10,5,3>", 2), "img_020.png");
        assert_eq!(name("img_<0,0,4>", 7), "img_0000.png");
        assert_eq!(name("img_<1,1,0>", 0), "img_1.png");
    }

    #[test]
    fn unknown_tokens_and_malformed_counters_are_errors() {
        assert!(
            parse_mask("{nope}")
                .expect_err("unknown token")
                .contains("unknown token")
        );
        assert!(
            parse_mask("{name")
                .expect_err("unclosed")
                .contains("unclosed")
        );
        assert!(
            parse_mask("<1,2>")
                .expect_err("too few fields")
                .contains("start,step,digits")
        );
        assert!(
            parse_mask("<a,1,2>")
                .expect_err("bad start")
                .contains("invalid counter start")
        );
        assert!(
            parse_mask("<1,1,99>")
                .expect_err("too many digits")
                .contains("0..=12")
        );
    }

    #[test]
    fn search_and_replace_runs_on_the_computed_name() {
        let data = rename_data();
        let parsed = parse_mask("{name}").expect("mask");
        assert_eq!(
            parsed.compute(&data, 0, "_", "-").expect("name"),
            "photo.png"
        );

        let mut data = rename_data();
        data.stem = "my_photo".to_string();
        let parsed = parse_mask("{name}").expect("mask");
        assert_eq!(
            parsed.compute(&data, 0, "_", "-").expect("name"),
            "my-photo.png"
        );
        assert_eq!(
            parsed.compute(&data, 0, ".png", ".jpg").expect("name"),
            "my_photo.jpg"
        );
    }

    #[test]
    fn the_source_extension_is_kept_unless_the_mask_has_ext() {
        assert_eq!(name("renamed", 0), "renamed.png");
        assert_eq!(name("renamed.{ext}", 0), "renamed.png");
        assert_eq!(name("{ext}_{name}", 0), "png_photo");
    }

    #[test]
    fn a_path_separator_in_the_computed_name_is_rejected() {
        let data = rename_data();
        let parsed = parse_mask("{name}/x").expect("mask");
        let error = parsed.compute(&data, 0, "", "").expect_err("separator");
        assert!(error.contains("path separator"), "{error}");
    }

    #[test]
    fn plan_rejects_duplicate_targets() {
        let dir = tempfile::tempdir().expect("tempdir");
        let files = vec![dir.path().join("a.png"), dir.path().join("b.png")];
        let names = vec!["same.png".to_string(), "same.png".to_string()];
        let error = plan_renames(&files, &names).expect_err("duplicate");
        assert!(error.contains("two files"), "{error}");
    }

    #[test]
    fn plan_allows_swaps_between_queued_sources() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = dir.path().join("a.png");
        let b = dir.path().join("b.png");
        std::fs::write(&a, b"A").expect("write a");
        std::fs::write(&b, b"B").expect("write b");
        let targets = plan_renames(
            &[a.clone(), b.clone()],
            &["b.png".to_string(), "a.png".to_string()],
        )
        .expect("a swap is a legal plan");
        assert_eq!(targets, vec![b, a]);
    }

    #[test]
    fn plan_rejects_a_target_that_is_not_in_the_queue() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = dir.path().join("a.png");
        let foreign = dir.path().join("keep.png");
        std::fs::write(&a, b"A").expect("write a");
        std::fs::write(&foreign, b"K").expect("write foreign");
        let error = plan_renames(&[a], &["keep.png".to_string()]).expect_err("existing");
        assert!(error.contains("already exists"), "{error}");
    }

    #[test]
    fn run_renames_swaps_files_in_place() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = dir.path().join("a.png");
        let b = dir.path().join("b.png");
        std::fs::write(&a, b"A").expect("write a");
        std::fs::write(&b, b"B").expect("write b");

        let statuses = run_renames(&[a.clone(), b.clone()], &[b.clone(), a.clone()]);
        assert_eq!(statuses, vec![RenameStatus::Renamed, RenameStatus::Renamed]);
        assert_eq!(std::fs::read(&a).expect("read a"), b"B");
        assert_eq!(std::fs::read(&b).expect("read b"), b"A");
    }

    #[test]
    fn run_renames_reports_unchanged_rows() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = dir.path().join("a.png");
        std::fs::write(&a, b"A").expect("write a");
        let statuses = run_renames(std::slice::from_ref(&a), std::slice::from_ref(&a));
        assert_eq!(statuses, vec![RenameStatus::Unchanged]);
    }

    #[test]
    fn probe_rename_data_supplies_metadata_and_image_attributes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("pixel.png");
        RgbaImage::from_pixel(3, 2, Rgba([1, 2, 3, 255]))
            .save(&path)
            .expect("save");
        let data = probe_rename_data(&path).expect("probe");
        assert_eq!(data.stem, "pixel");
        assert_eq!(data.ext, "png");
        assert!(data.size > 0);
        assert!(data.modified.is_some());
        let image = data.image.expect("image attributes");
        assert_eq!((image.width, image.height), (3, 2));
        assert_eq!(image.bpp, Some(32));
    }

    #[test]
    fn convert_preserves_source_metadata_by_setting() {
        use crate::app::image_info::probe;
        use crate::app::metadata::{self, MetadataBlocks};

        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("photo.png");
        let mut bytes = Vec::new();
        ::image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&[9, 8, 7, 255], 1, 1, ::image::ExtendedColorType::Rgba8)
            .expect("encode source");
        metadata::inject(
            &mut bytes,
            ::image::ImageFormat::Png,
            &MetadataBlocks {
                exif: Some(b"II\x2a\x00\x08\x00\x00\x00\x00\x00\x00\x00".to_vec()),
                xmp: Some(b"<x:xmpmeta/>".to_vec()),
                iptc: None,
                icc: Some(vec![1, 2, 3, 4]),
            },
            1,
            1,
        );
        std::fs::write(&source, bytes).expect("write source");

        let out_dir = dir.path().join("out");
        let job = ConversionJob {
            source: source.clone(),
            target_dir: out_dir.clone(),
            format: OutputFormat::Png,
            operations: Vec::new(),
        };
        let target = out_dir.join("photo.png");

        assert_eq!(
            convert_file(&job, OverwritePolicy::Overwrite, &SaveOptions::default()),
            FileStatus::Success
        );
        let saved = probe(&target).expect("probe saved");
        assert!(saved.metadata.exif.is_some());
        assert!(saved.metadata.xmp.is_some());
        assert!(saved.metadata.icc.is_some());

        let off = SaveOptions {
            preserve_metadata: false,
            ..SaveOptions::default()
        };
        assert_eq!(
            convert_file(&job, OverwritePolicy::Overwrite, &off),
            FileStatus::Success
        );
        assert!(probe(&target).expect("probe saved").metadata.is_empty());
    }

    #[cfg(feature = "jxl-encode")]
    #[test]
    fn hdr_batch_preserves_the_float_range_for_jxl_without_operations() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("capture.jxr");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_scrgb.jxr"),
            &source,
        )
        .expect("copy fixture");
        let target_dir = dir.path().join("out");
        let job = ConversionJob {
            source,
            target_dir: target_dir.clone(),
            format: OutputFormat::Jxl,
            operations: Vec::new(),
        };

        assert_eq!(
            convert_file(&job, OverwritePolicy::Overwrite, &SaveOptions::default()),
            FileStatus::Success
        );
        let target = target_dir.join("capture.jxl");
        let decoded = crate::image_loader::load_image_for_viewer(
            &target,
            crate::image_loader::DecodeOptions::cpu(),
        )
        .expect("HDR batch output should decode");
        assert_eq!(decoded.format, crate::image_loader::DecodedFormat::Float16);
        assert_eq!(decoded.color_space, crate::image_loader::ColorSpace::Pq);
    }

    #[cfg(feature = "jxl-encode")]
    #[test]
    fn hdr_batch_applies_crop_on_the_float_buffer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let source = dir.path().join("capture.jxr");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_scrgb.jxr"),
            &source,
        )
        .expect("copy fixture");
        let target_dir = dir.path().join("out");
        let job = ConversionJob {
            source,
            target_dir: target_dir.clone(),
            format: OutputFormat::Jxl,
            operations: vec![ImageOp::Crop {
                left: 1,
                top: 1,
                right: 1,
                bottom: 1,
            }],
        };

        assert_eq!(
            convert_file(&job, OverwritePolicy::Overwrite, &SaveOptions::default()),
            FileStatus::Success
        );
        let decoded = crate::image_loader::load_image_for_viewer(
            &target_dir.join("capture.jxl"),
            crate::image_loader::DecodeOptions::cpu(),
        )
        .expect("cropped HDR batch output should decode");
        assert_eq!((decoded.width, decoded.height), (2, 2));
        assert_eq!(decoded.color_space, crate::image_loader::ColorSpace::Pq);
    }
}
