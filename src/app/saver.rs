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
/// is intentionally absent.
const SAVE_FILTERS: &[(&str, &[&str])] = &[
    ("PNG", &["png"]),
    ("JPEG", &["jpg", "jpeg"]),
    ("WebP", &["webp"]),
    ("BMP", &["bmp"]),
    ("TIFF", &["tiff", "tif"]),
];

impl PhotonApp {
    /// Save the full currently displayed image as a new file.
    /// Always uses a save-as dialog; never overwrites the original unless the
    /// user explicitly points at it. Encodes in a background thread so the UI
    /// doesn't stall on a large file write.
    pub(crate) fn save_image_as(&mut self) {
        let (rgba, width, height) = match current_rgba(self) {
            Some(v) => v,
            None => return,
        };

        let suggested = self.suggested_save_name();
        self.save_dialog_and_encode(rgba, width, height, suggested);
    }

    /// Save the current selection crop as a new file. A no-op (returns) when
    /// there is no active selection or no image to crop from.
    pub(crate) fn save_selection_as(&mut self) {
        let Some(selection_image_rect) = self.selection_image_rect else {
            return;
        };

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

        for (name, exts) in SAVE_FILTERS {
            dialog = dialog.add_filter(*name, exts);
        }

        if let Some(dir) = self.suggested_save_dir() {
            dialog = dialog.set_directory(dir);
        }

        let Some(path) = dialog.save_file() else {
            return;
        };

        self.encode_in_background(path, rgba, width, height);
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
}
