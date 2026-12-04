use crate::app::clipboard::{crop_rgba, current_rgba};
use crate::app::image_info::read_blocks;
use crate::app::metadata::{self, MetadataBlocks};
use crate::app::{PhotonApp, SaveStatus};
use eframe::egui;
use image::ExtendedColorType;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// How long a save success/failure message stays in the bottom bar.
const SAVE_STATUS_DURATION: Duration = Duration::from_secs(4);

/// One entry in the save-as dialog's format dropdown. The first entry is the
/// default selection. The `image` crate infers the on-disk format from the
/// file extension the OS appends based on the chosen filter.
///
/// Anything the `image` crate can't reliably encode from RGBA8 (gif, dds, exr)
/// is intentionally absent. JPEG XL is only listed when the `jxl-encode`
/// feature is compiled in.
fn save_filters() -> Vec<(&'static str, &'static [&'static str])> {
    #[allow(unused_mut)]
    let mut filters: Vec<(&'static str, &'static [&'static str])> = vec![
        ("PNG", &["png"]),
        ("JPEG", &["jpg", "jpeg"]),
        ("WebP", &["webp"]),
        ("BMP", &["bmp"]),
        ("TIFF", &["tiff", "tif"]),
    ];
    #[cfg(feature = "jxl-encode")]
    filters.push(("JPEG XL", &["jxl"]));
    filters
}

impl PhotonApp {
    /// Save the full currently displayed image as a new file.
    /// Always uses a save-as dialog; never overwrites the original unless the
    /// user explicitly points at it. Encodes in a background thread so the UI
    /// doesn't stall on a large file write.
    pub(crate) fn save_image_as(&mut self) {
        let suggested = self.suggested_save_name();

        // HDR sources cannot go through the RGBA8 saver: that would re-decode
        // and clip them. Read linear f32 and encode a PQ JXL instead.
        if self.displayed_image.as_ref().is_some_and(|image| image.hdr) {
            let Some(path) = self.images.get(self.current_index).cloned() else {
                return;
            };
            match crate::image_loader::load_linear_f32_frame(&path, self.current_frame) {
                Ok((rgb, width, height, peak, _)) => {
                    self.save_dialog_and_encode_hdr(rgb, width, height, peak, suggested);
                }
                Err(e) => {
                    log::warn!("HDR save: cannot decode {:?}: {}", path, e);
                    self.save_status = Some(SaveStatus {
                        message: format!("Save failed: {e}"),
                        expires: Instant::now() + SAVE_STATUS_DURATION,
                    });
                }
            }
            return;
        }

        let (rgba, width, height) = match current_rgba(self) {
            Some(v) => v,
            None => return,
        };
        self.save_dialog_and_encode(rgba, width, height, suggested);
    }

    /// Save the current selection crop as a new file. A no-op (returns) when
    /// there is no active selection or no image to crop from.
    pub(crate) fn save_selection_as(&mut self) {
        let Some(selection_image_rect) = self.selection_image_rect else {
            return;
        };

        // HDR selections crop the linear source; the RGBA8 buffer would clip
        // the range before the encoder ever sees it.
        if self.displayed_image.as_ref().is_some_and(|image| image.hdr) {
            let Some(path) = self.images.get(self.current_index).cloned() else {
                return;
            };
            match crate::image_loader::load_linear_f32_frame(&path, self.current_frame) {
                Ok((rgb, width, height, peak, _)) => {
                    let (cropped, crop_w, crop_h) = crate::app::clipboard::crop_rgb_f32(
                        &rgb,
                        width as usize,
                        height as usize,
                        selection_image_rect,
                    );
                    if cropped.is_empty() || crop_w == 0 || crop_h == 0 {
                        return;
                    }
                    self.save_dialog_and_encode_hdr(
                        cropped,
                        crop_w as u32,
                        crop_h as u32,
                        peak,
                        self.suggested_save_name(),
                    );
                }
                Err(e) => {
                    log::warn!("HDR selection save: cannot decode {:?}: {}", path, e);
                    self.save_status = Some(SaveStatus {
                        message: format!("Save failed: {e}"),
                        expires: Instant::now() + SAVE_STATUS_DURATION,
                    });
                }
            }
            return;
        }

        let (rgba, width, height) = match current_rgba(self) {
            Some(v) => v,
            None => return,
        };
        let (cropped, crop_w, crop_h) =
            crop_rgba(&rgba, width as usize, height as usize, selection_image_rect);

        if cropped.is_empty() || crop_w == 0 || crop_h == 0 {
            return;
        }

        let suggested = self.suggested_save_name();
        self.save_dialog_and_encode(cropped, crop_w as u32, crop_h as u32, suggested);
    }

    /// A reasonable default filename for the save dialog: the displayed
    /// image's file stem (or "pasted" if the image came from the clipboard).
    fn suggested_save_name(&self) -> String {
        if self.is_pasted {
            return "pasted".to_string();
        }
        self.images
            .get(self.current_index)
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "image".to_string())
    }

    /// The directory the save dialog opens in. Defaults to the displayed
    /// image's parent directory; falls back to the OS default for pasted
    /// images (which have no on-disk location).
    fn suggested_save_dir(&self) -> Option<PathBuf> {
        self.images
            .get(self.current_index)
            .and_then(|p| p.parent())
            .filter(|d| !d.as_os_str().is_empty())
            .map(std::path::Path::to_path_buf)
    }

    /// The silent twin of the save-as path: encode the currently displayed
    /// image to an exact path (command-line `--save`, Roadmap §10), skipping
    /// the dialog. Reports through the same status channel, so the bottom bar
    /// surfaces success/failure like any other save.
    pub(crate) fn save_to_path(&mut self, path: PathBuf) {
        let Some((rgba, width, height)) = current_rgba(self) else {
            return;
        };
        self.encode_in_background(path, rgba, width, height);
    }

    fn save_dialog_and_encode(
        &mut self,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
        suggested: String,
    ) {
        let mut dialog = rfd::FileDialog::new().set_file_name(suggested);

        for (name, exts) in save_filters() {
            dialog = dialog.add_filter(name, exts);
        }

        if let Some(dir) = self.suggested_save_dir() {
            dialog = dialog.set_directory(dir);
        }

        let Some(path) = dialog.save_file() else {
            return;
        };

        self.encode_in_background(path, rgba, width, height);
    }

    /// Save dialog for an HDR source. JPEG XL is the only offered format
    /// because every other encoder in the app takes RGBA8.
    fn save_dialog_and_encode_hdr(
        &mut self,
        rgb: Vec<f32>,
        width: u32,
        height: u32,
        peak_nits: f32,
        suggested: String,
    ) {
        #[cfg(not(feature = "jxl-encode"))]
        {
            let _ = (rgb, width, height, peak_nits, suggested);
            self.save_status = Some(SaveStatus {
                message: "HDR save needs the jxl-encode feature".to_string(),
                expires: Instant::now() + SAVE_STATUS_DURATION,
            });
        }

        #[cfg(feature = "jxl-encode")]
        {
            let mut dialog = rfd::FileDialog::new()
                .set_file_name(suggested)
                .add_filter("JPEG XL", &["jxl"]);
            if let Some(dir) = self.suggested_save_dir() {
                dialog = dialog.set_directory(dir);
            }
            let Some(path) = dialog.save_file() else {
                return;
            };
            self.encode_hdr_in_background(path, rgb, width, height, peak_nits);
        }
    }

    #[cfg(feature = "jxl-encode")]
    fn encode_hdr_in_background(
        &mut self,
        path: PathBuf,
        rgb: Vec<f32>,
        width: u32,
        height: u32,
        peak_nits: f32,
    ) {
        let preserve_metadata = self.settings.preserve_metadata;
        let source = (!self.is_pasted)
            .then(|| self.images.get(self.current_index).cloned())
            .flatten();
        let (tx, rx) = channel();
        self.save_status_receiver = Some(rx);

        std::thread::spawn(move || {
            let metadata = if preserve_metadata {
                source.as_deref().and_then(read_blocks)
            } else {
                None
            };
            let result = encode_hdr_to_path(
                &path,
                &rgb,
                width,
                height,
                peak_nits,
                metadata.as_ref(),
            )
            .map(|()| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string())
            });
            if let Err(e) = &result {
                log::error!("Failed to save HDR image to {:?}: {}", path, e);
            }
            let _ = tx.send(result);
        });
    }

    /// Encoding/IO runs in a background thread so it doesn't freeze the
    /// render loop. The format is inferred from the file extension. When the
    /// metadata setting is on, the source file's raw blocks are probed in the
    /// same thread and re-injected after encode. The result is reported
    /// through `save_status_receiver` and surfaced in the bottom bar; failures
    /// also keep the existing log.
    fn encode_in_background(&mut self, path: PathBuf, rgba: Vec<u8>, width: u32, height: u32) {
        let preserve_metadata = self.settings.preserve_metadata;
        // Pasted images have no source file, so there is nothing to carry.
        let source = (!self.is_pasted)
            .then(|| self.images.get(self.current_index).cloned())
            .flatten();
        // Saving an animation writes the displayed frame only; say so instead
        // of silently flattening. A mip level or ICO page picked in the
        // texture sidebar is saved as shown too, with the same caveat.
        let frame_note = if self.is_animation() && self.frame_count() > 1 {
            format!(
                " (frame {} of {})",
                self.current_frame + 1,
                self.frame_count()
            )
        } else if self.current_mip > 0 {
            let total = self
                .subimage_info
                .as_ref()
                .filter(|(path, _)| self.target_path.as_ref() == Some(path))
                .and_then(|(_, info)| info.mips)
                .unwrap_or(self.current_mip + 1);
            format!(" (mipmap level {} of {})", self.current_mip, total)
        } else if let Some(page) = self.current_page {
            format!(" (page {})", page + 1)
        } else {
            String::new()
        };

        let (tx, rx) = channel();
        self.save_status_receiver = Some(rx);

        std::thread::spawn(move || {
            let metadata = if preserve_metadata {
                source.as_deref().and_then(read_blocks)
            } else {
                None
            };
            let result = match encode_to_path(&path, &rgba, width, height, metadata.as_ref()) {
                Ok(()) => Ok(format!(
                    "{}{}",
                    path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string()),
                    frame_note
                )),
                Err(e) => {
                    log::error!("Failed to save image to {:?}: {}", path, e);
                    Err(e)
                }
            };
            let _ = tx.send(result);
        });
    }

    /// Poll the background encoder for a finished save and start the
    /// transient status message. Also schedules the repaint that lets the
    /// message clear itself when it expires. Called once per frame.
    pub(crate) fn check_save_status(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = self.save_status_receiver.take() {
            if let Ok(result) = receiver.try_recv() {
                let message = match result {
                    Ok(name) => format!("Saved {}", name),
                    Err(e) => format!("Save failed: {}", e),
                };
                self.save_status = Some(SaveStatus {
                    message,
                    expires: Instant::now() + SAVE_STATUS_DURATION,
                });
                ctx.request_repaint();
            } else {
                // Still encoding; put the receiver back for next frame.
                self.save_status_receiver = Some(receiver);
            }
        }

        if let Some(status) = &self.save_status {
            let remaining = status.expires.saturating_duration_since(Instant::now());
            if remaining == Duration::ZERO {
                self.save_status = None;
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
    }
}

/// Encode RGBA8 bytes to a file at `path`, then inject `metadata` when given.
/// The format is chosen by the file extension. For JPEG (which has no alpha
/// channel) the alpha is dropped and the buffer is re-packed as RGB8; every
/// other supported format keeps alpha.
pub(crate) fn encode_to_path(
    path: &Path,
    rgba: &[u8],
    width: u32,
    height: u32,
    metadata: Option<&MetadataBlocks>,
) -> Result<(), String> {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jxl"))
    {
        return encode_jxl_file(path, rgba, width, height, metadata);
    }

    let format =
        image::ImageFormat::from_path(path).map_err(|e| format!("Failed to encode: {}", e))?;

    let mut encoded = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut encoded);
        if format == image::ImageFormat::Jpeg {
            // JPEG can't represent alpha; flatten RGBA → RGB (alpha discarded).
            let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
            for chunk in rgba.as_chunks::<4>().0 {
                rgb.push(chunk[0]);
                rgb.push(chunk[1]);
                rgb.push(chunk[2]);
            }
            image::write_buffer_with_format(
                &mut cursor,
                &rgb,
                width,
                height,
                ExtendedColorType::Rgb8,
                format,
            )
        } else {
            image::write_buffer_with_format(
                &mut cursor,
                rgba,
                width,
                height,
                ExtendedColorType::Rgba8,
                format,
            )
        }
        .map_err(|e| format!("Failed to encode: {}", e))?;
    }

    if let Some(blocks) = metadata {
        metadata::inject(&mut encoded, format, blocks, width, height);
    }
    std::fs::write(path, encoded).map_err(|e| format!("Failed to write: {}", e))
}

/// HDR save target: only JPEG XL carries the wide range. The f32 samples are
/// linear BT.2020 normalised to `peak_nits`, which is exactly what the
/// encoder's f32 path expects when signalling BT.2100/PQ.
#[cfg(feature = "jxl-encode")]
fn encode_hdr_to_path(
    path: &Path,
    rgb: &[f32],
    width: u32,
    height: u32,
    peak_nits: f32,
    metadata: Option<&MetadataBlocks>,
) -> Result<(), String> {
    if !path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jxl"))
    {
        return Err("HDR output requires a .jxl target".to_string());
    }

    #[cfg(feature = "jxl-encode")]
    {
        let encoded = encode_hdr_jxl_bytes(rgb, width, height, peak_nits, metadata)?;
        std::fs::write(path, encoded).map_err(|e| format!("Failed to write: {e}"))
    }
    #[cfg(not(feature = "jxl-encode"))]
    {
        let _ = (rgb, width, height, peak_nits, metadata);
        Err("JPEG XL output is not built into this binary".to_string())
    }
}

#[cfg(feature = "jxl-encode")]
pub(crate) fn encode_hdr_jxl_bytes(
    rgb: &[f32],
    width: u32,
    height: u32,
    peak_nits: f32,
    metadata: Option<&MetadataBlocks>,
) -> Result<Vec<u8>, String> {
    use jxl_encoder::{
        ColorEncoding, ImageMetadata, LosslessConfig, PixelLayout, Primaries, TransferFunction,
    };

    let mut meta = ImageMetadata::new().with_intensity_target(peak_nits);
    if let Some(blocks) = metadata {
        if let Some(exif) = blocks.exif.as_deref() {
            meta = meta.with_exif(exif.strip_prefix(b"Exif\0\0").unwrap_or(exif));
        }
        if let Some(xmp) = blocks.xmp.as_deref() {
            meta = meta.with_xmp(xmp);
        }
    }

    // Lossless modular + 16-bit PQ. The crate's lossy f32 path (0.3.4) does
    // not premultiply XYB by `intensity_target` and visibly compresses
    // highlights above roughly 500 nits, so HDR saving uses the exact path.
    // PQ quantisation is the conventional HDR coding and keeps the range.
    let mut quantised = Vec::with_capacity(rgb.len());
    for sample in rgb {
        let nits = (sample * peak_nits / 10000.0).clamp(0.0, 1.0);
        let code = pq_oetf_f32(nits);
        quantised.push((code * 65535.0 + 0.5) as u16);
    }
    let bytes = bytemuck::cast_slice(&quantised);

    LosslessConfig::new()
        .encode_request(width, height, PixelLayout::Rgb16)
        .with_color_encoding(ColorEncoding {
            primaries: Primaries::Bt2100,
            transfer_function: TransferFunction::Pq,
            ..ColorEncoding::srgb()
        })
        .with_metadata(&meta)
        .encode(bytes)
        .map_err(|e| format!("Failed to encode JPEG XL: {e}"))
}

/// ST 2084 inverse EOTF (PQ OETF): linear 0..1 relative to 10,000 nits ->
/// encoded 0..1. The exact inverse of `image_loader::pq_eotf_f32`.
#[cfg(feature = "jxl-encode")]
fn pq_oetf_f32(linear: f32) -> f32 {
    const M1: f32 = 0.159_301_76;
    const M2: f32 = 78.843_75;
    const C1: f32 = 0.835_937_5;
    const C2: f32 = 18.851_562;
    const C3: f32 = 18.687_5;
    let y = linear.max(0.0).powf(M1);
    ((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)
}

/// Encode an RGBA8 buffer as lossless JPEG XL, carrying Exif/XMP when present.
/// `jxl-encoder` writes the container boxes itself; the `image` metadata
/// injector does not know the format.
#[cfg(feature = "jxl-encode")]
pub(crate) fn encode_jxl_bytes(
    rgba: &[u8],
    width: u32,
    height: u32,
    metadata: Option<&MetadataBlocks>,
) -> Result<Vec<u8>, String> {
    use jxl_encoder::{ImageMetadata, LosslessConfig, PixelLayout};

    let mut meta = ImageMetadata::new();
    if let Some(blocks) = metadata {
        if let Some(exif) = blocks.exif.as_deref() {
            // `image` hands back the APP1 payload with its marker; JXL wants
            // the TIFF block itself.
            meta = meta.with_exif(exif.strip_prefix(b"Exif\0\0").unwrap_or(exif));
        }
        if let Some(xmp) = blocks.xmp.as_deref() {
            meta = meta.with_xmp(xmp);
        }
    }

    LosslessConfig::new()
        .encode_request(width, height, PixelLayout::Rgba8)
        .with_metadata(&meta)
        .encode(rgba)
        .map_err(|e| format!("Failed to encode JPEG XL: {e}"))
}

fn encode_jxl_file(
    path: &Path,
    rgba: &[u8],
    width: u32,
    height: u32,
    metadata: Option<&MetadataBlocks>,
) -> Result<(), String> {
    #[cfg(feature = "jxl-encode")]
    {
        let encoded = encode_jxl_bytes(rgba, width, height, metadata)?;
        std::fs::write(path, encoded).map_err(|e| format!("Failed to write: {e}"))
    }
    #[cfg(not(feature = "jxl-encode"))]
    {
        let _ = (path, rgba, width, height, metadata);
        Err("JPEG XL output is not built into this binary".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_to_path_png_writes_file() {
        // 2x2 solid-red RGBA
        let rgba: Vec<u8> = vec![
            255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
        ];
        let dir = std::env::temp_dir();
        let path = dir.join("photon_saver_test.png");
        encode_to_path(&path, &rgba, 2, 2, None).expect("png encode should succeed");
        let loaded = image::open(&path).expect("round-trip load should succeed");
        assert_eq!(loaded.width(), 2);
        assert_eq!(loaded.height(), 2);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_encode_to_path_jpeg_drops_alpha() {
        // 1x1 RGBA with alpha 128; jpeg encodes and decodes back as opaque RGB
        // with the pixel value preserved.
        let rgba: Vec<u8> = vec![255, 0, 0, 128];
        let dir = std::env::temp_dir();
        let path = dir.join("photon_saver_test_jpeg.jpg");
        encode_to_path(&path, &rgba, 1, 1, None).expect("jpeg encode should succeed");
        let loaded = image::open(&path).expect("round-trip load should succeed");
        assert_eq!(loaded.width(), 1);
        assert_eq!(loaded.height(), 1);
        let pixel = loaded.to_rgb8().into_raw();
        // JPEG is lossy; the red survives within a small tolerance.
        assert!(
            pixel.iter().zip([255, 0, 0]).all(|(got, want)| {
                (i32::from(*got) - i32::from(want)).abs() <= 2
            })
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_encode_to_path_jpeg_decoded_is_rgb8() {
        let rgba: Vec<u8> = vec![10, 20, 30, 64];
        let dir = std::env::temp_dir();
        let path = dir.join("photon_saver_test_jpeg_rgb8.jpg");
        encode_to_path(&path, &rgba, 1, 1, None).expect("jpeg encode should succeed");
        let loaded = image::open(&path).expect("round-trip load should succeed");
        assert_eq!(loaded.color(), image::ColorType::Rgb8);
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(feature = "jxl-encode")]
    #[test]
    #[ignore = "regenerates the src/testdata JXL fixtures; run once with --ignored"]
    fn write_jxl_fixtures() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata");
        let rgba: Vec<u8> = (0..4 * 4 * 4).map(|i| (i * 7) as u8).collect();
        std::fs::write(
            dir.join("tiny_sdr.jxl"),
            encode_jxl_bytes(&rgba, 4, 4, None).expect("SDR fixture encode"),
        )
        .expect("write SDR fixture");

        let rgb: Vec<f32> = (0..4 * 4 * 3).map(|i| (i as f32) / 64.0).collect();
        std::fs::write(
            dir.join("tiny_pq.jxl"),
            encode_hdr_jxl_bytes(&rgb, 4, 4, 1000.0, None).expect("HDR fixture encode"),
        )
        .expect("write HDR fixture");

        // HLG fixture: the samples are HLG signal values (the OETF applied to
        // a 0..1 scene ramp), signalled as BT.2100 HLG. The viewer requests
        // PQ, so jxl-oxide performs the HLG-to-PQ conversion.
        use jxl_encoder::{
            ColorEncoding, ImageMetadata, LosslessConfig, PixelLayout, Primaries,
            TransferFunction,
        };
        let hlg: Vec<u16> = (0..4 * 4 * 3)
            .map(|i| {
                let linear = i as f32 / 64.0;
                (hlg_oetf_f32(linear) * 65535.0 + 0.5) as u16
            })
            .collect();
        let bytes = LosslessConfig::new()
            .encode_request(4, 4, PixelLayout::Rgb16)
            .with_color_encoding(ColorEncoding {
                primaries: Primaries::Bt2100,
                transfer_function: TransferFunction::Hlg,
                ..ColorEncoding::srgb()
            })
            .with_metadata(&ImageMetadata::new().with_intensity_target(1000.0))
            .encode(bytemuck::cast_slice(&hlg))
            .expect("HLG fixture encode");
        std::fs::write(dir.join("tiny_hlg.jxl"), bytes).expect("write HLG fixture");

        // Three solid frames, 100/200/300 ms at 100 ticks per second, looping
        // three times. Exercises the JXL animation stream, delays and loop
        // count without a large fixture.
        use jxl_encoder::{AnimationFrame, AnimationParams};
        let frame_pixels: Vec<Vec<u8>> = [[255u8, 0, 0], [0, 255, 0], [0, 0, 255]]
            .iter()
            .map(|color| {
                (0..4 * 4)
                    .flat_map(|_| [color[0], color[1], color[2], 255])
                    .collect()
            })
            .collect();
        let animation_frames: Vec<AnimationFrame<'_>> = frame_pixels
            .iter()
            .enumerate()
            .map(|(index, pixels)| AnimationFrame {
                pixels,
                duration: 10 * (index as u32 + 1),
            })
            .collect();
        let animation = AnimationParams {
            tps_numerator: 100,
            tps_denominator: 1,
            num_loops: 3,
        };
        let bytes = LosslessConfig::new()
            .encode_animation(4, 4, PixelLayout::Rgba8, &animation, &animation_frames)
            .expect("animated fixture encode");
        std::fs::write(dir.join("tiny_anim.jxl"), bytes).expect("write animated fixture");
    }

    /// HLG OETF: linear scene light 0..1 -> HLG signal 0..1.
    #[cfg(feature = "jxl-encode")]
    fn hlg_oetf_f32(linear: f32) -> f32 {
        const A: f32 = 0.178_832_77;
        const B: f32 = 0.284_668_92;
        const C: f32 = 0.559_910_73;
        let l = linear.clamp(0.0, 1.0);
        if l <= 1.0 / 12.0 {
            (3.0 * l).sqrt()
        } else {
            A * (12.0 * l - B).ln() + C
        }
    }

    #[cfg(feature = "jxl-encode")]
    #[test]
    #[ignore = "writes target/jxl-demo for visual checks; run manually"]
    fn write_jxl_demo() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/jxl-demo");
        std::fs::create_dir_all(&dir).expect("create demo dir");
        let (w, h) = (512u32, 512u32);

        // SDR: colour bars on top, grey ramp below, opaque alpha.
        const BARS: [[u8; 3]; 8] = [
            [255, 0, 0],
            [255, 255, 0],
            [0, 255, 0],
            [0, 255, 255],
            [0, 0, 255],
            [255, 0, 255],
            [255, 255, 255],
            [0, 0, 0],
        ];
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let [r, g, b] = if y < h / 2 {
                    BARS[(x * 8 / w) as usize]
                } else {
                    let v = (x * 255 / (w - 1)) as u8;
                    [v, v, v]
                };
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        std::fs::write(
            dir.join("sdr.jxl"),
            encode_jxl_bytes(&rgba, w, h, None).expect("encode SDR demo"),
        )
        .expect("write SDR JXL");
        image::save_buffer(
            dir.join("sdr.png"),
            &rgba,
            w,
            h,
            image::ExtendedColorType::Rgba8,
        )
        .expect("write SDR PNG");

        // HDR: left third SDR white (423 nits), middle 1000 nits, right a
        // 0..1000-nit ramp. Values are linear BT.2020 normalised to the peak.
        let peak = 1000.0f32;
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                let v = if x < w / 3 {
                    423.0 / peak
                } else if x < 2 * w / 3 {
                    1.0
                } else {
                    y as f32 / (h - 1) as f32
                };
                rgb.extend_from_slice(&[v, v, v]);
            }
        }
        std::fs::write(
            dir.join("pq.jxl"),
            encode_hdr_jxl_bytes(&rgb, w, h, peak, None).expect("encode HDR demo"),
        )
        .expect("write HDR JXL");
    }

    #[cfg(feature = "jxl-encode")]
    #[test]
    fn jxl_sdr_roundtrip_preserves_rgba() {
        let rgba: Vec<u8> = (0..4 * 4 * 4).map(|i| (i * 3) as u8).collect();
        let encoded = encode_jxl_bytes(&rgba, 4, 4, None).expect("JXL encode");
        let file = tempfile::NamedTempFile::new().expect("temp file");
        std::fs::write(file.path(), &encoded).expect("write JXL");
        assert!(crate::image_loader::is_jxl(file.path()));

        let decoded = crate::image_loader::load_image(file.path()).expect("JXL decode");
        assert_eq!((decoded.width, decoded.height), (4, 4));
        assert_eq!(
            decoded.format,
            crate::image_loader::DecodedFormat::Rgba8
        );
        assert_eq!(decoded.frames[0].layers[0], rgba);

        let info = crate::app::image_info::probe(file.path()).expect("JXL probe");
        assert_eq!(info.format, "JXL");
        assert_eq!((info.width, info.height), (4, 4));
        assert!(info.alpha);
    }

    #[cfg(feature = "jxl-encode")]
    #[test]
    fn jxl_preserves_the_xmp_box() {
        let rgba = vec![10u8; 4 * 4 * 4];
        let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>".to_vec();
        let blocks = MetadataBlocks {
            xmp: Some(xmp.clone()),
            ..Default::default()
        };
        let encoded =
            encode_jxl_bytes(&rgba, 4, 4, Some(&blocks)).expect("encode with XMP");
        let file = tempfile::NamedTempFile::new().expect("temp file");
        std::fs::write(file.path(), &encoded).expect("write JXL");

        let image = jxl_oxide::JxlImage::builder()
            .open(file.path())
            .expect("open encoded JXL");
        match image.aux_boxes().first_xml() {
            jxl_oxide::AuxBoxData::Data(bytes) => assert_eq!(bytes, xmp.as_slice()),
            other => panic!("XMP box missing: {other:?}"),
        }
    }

    #[cfg(feature = "jxl-encode")]
    #[test]
    fn jxl_hdr_roundtrip_preserves_linear_range() {
        // Linear BT.2020 relative to a 1000-nit peak. 0.8 is a bright highlight,
        // not a clipped value.
        let rgb: Vec<f32> = vec![
            0.18, 0.18, 0.18, 0.9, 0.1, 0.05, 0.4, 0.5, 0.6, 0.0, 0.0, 0.0,
        ];
        let encoded = encode_hdr_jxl_bytes(&rgb, 2, 2, 1000.0, None).expect("HDR encode");
        let file = tempfile::NamedTempFile::new().expect("temp file");
        std::fs::write(file.path(), &encoded).expect("write JXL");

        let (decoded, width, height, peak, _) =
            crate::image_loader::load_linear_f32(file.path()).expect("HDR decode");
        assert_eq!((width, height), (2, 2));
        assert!(peak >= 1000.0);
        assert_eq!(decoded.len(), rgb.len());
        for (got, want) in decoded.iter().zip(&rgb) {
            assert!(
                (got - want).abs() < 0.02,
                "linear round trip: got {got}, want {want}"
            );
        }
    }
}
