use crate::app::{PhotonApp, WorkerMessage};
use crate::image_loader;
use arboard::Clipboard;
use eframe::egui;

/// Crop an RGBA buffer to the given image-space rect, clamped to image bounds.
/// Returns `(cropped_rgba, width, height)`. If the rect is empty/non-positive,
/// or the buffer length disagrees with the dimensions (cropping is not defined
/// against bytes the dims don't describe), returns the full buffer unchanged.
///
/// Pure function; safe to unit-test.
pub(crate) fn crop_rgba(
    rgba: &[u8],
    width: usize,
    height: usize,
    rect: egui::Rect,
) -> (Vec<u8>, usize, usize) {
    if rgba.len() != width * height * 4 {
        return (rgba.to_vec(), width, height);
    }

    let crop_x = rect.min.x.max(0.0) as usize;
    let crop_y = rect.min.y.max(0.0) as usize;
    let crop_w = rect.width() as usize;
    let crop_h = rect.height() as usize;

    let x = crop_x.min(width);
    let y = crop_y.min(height);
    let w = crop_w.min(width.saturating_sub(x));
    let h = crop_h.min(height.saturating_sub(y));

    if w == 0 || h == 0 {
        return (rgba.to_vec(), width, height);
    }

    let mut cropped = Vec::with_capacity(w * h * 4);
    for row in y..(y + h) {
        for col in x..(x + w) {
            let idx = (row * width + col) * 4;
            cropped.push(rgba[idx]);
            cropped.push(rgba[idx + 1]);
            cropped.push(rgba[idx + 2]);
            cropped.push(rgba[idx + 3]);
        }
    }
    (cropped, w, h)
}

/// Crop a linear f32 RGB buffer to the given image-space rect, clamped to
/// image bounds. Returns `(cropped_rgb, width, height)`. If the rect is
/// empty/non-positive, or the buffer length disagrees with the dimensions,
/// returns the full buffer unchanged.
///
/// Pure function; safe to unit-test.
pub(crate) fn crop_rgb_f32(
    rgb: &[f32],
    width: usize,
    height: usize,
    rect: egui::Rect,
) -> (Vec<f32>, usize, usize) {
    if rgb.len() != width * height * 3 {
        return (rgb.to_vec(), width, height);
    }

    let crop_x = rect.min.x.max(0.0) as usize;
    let crop_y = rect.min.y.max(0.0) as usize;
    let crop_w = rect.width() as usize;
    let crop_h = rect.height() as usize;

    let x = crop_x.min(width);
    let y = crop_y.min(height);
    let w = crop_w.min(width.saturating_sub(x));
    let h = crop_h.min(height.saturating_sub(y));

    if w == 0 || h == 0 {
        return (rgb.to_vec(), width, height);
    }

    let mut cropped = Vec::with_capacity(w * h * 3);
    for row in y..(y + h) {
        for col in x..(x + w) {
            let idx = (row * width + col) * 3;
            cropped.extend_from_slice(&rgb[idx..idx + 3]);
        }
    }
    (cropped, w, h)
}

/// The displayed layer of the resident window: `frame`/`layer` if present.
/// Frames outside the window are handled by re-decoding the target frame.
fn displayed_layer(frames: &[Vec<Vec<u8>>], frame: usize, layer: usize) -> Option<&Vec<u8>> {
    let frame = frames.get(frame)?;
    frame.get(layer).or_else(|| frame.last())
}

/// Convert an egui [`egui::ColorImage`] to straight (un-premultiplied) RGBA8,
/// the layout the loader worker, the savers and arboard expect. `Color32`
/// stores premultiplied bytes, so an alpha-255 source round-trips exactly and
/// a translucent one is re-derived (losing RGB under alpha 0, where the
/// premultiplied representation holds no colour).
pub(crate) fn color_image_to_rgba(image: &egui::ColorImage) -> (Vec<u8>, u32, u32) {
    let [width, height] = image.size;
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in &image.pixels {
        rgba.extend_from_slice(&pixel.to_srgba_unmultiplied());
    }
    (rgba, width as u32, height as u32)
}

/// Resolve the "current" RGBA bytes + dimensions for the displayed image —
/// specifically the displayed layer (cubemap face / array entry). Uses
/// `pasted_rgba` for pasted images, `active_rgba` for the loaded image the
/// worker already decoded, and only re-reads from disk as a fallback
/// (e.g. a cache hit that never went through the worker).
/// Returns `None` when there is nothing to save or the error overlay is up
/// (a failed load leaves no image to copy — without the guard, Ctrl+C would
/// silently copy the previous image's bytes).
pub(crate) fn current_rgba(app: &PhotonApp) -> Option<(Vec<u8>, u32, u32)> {
    if app.error_overlay.is_some() {
        return None;
    }
    if app.is_pasted {
        let rgba = app.pasted_rgba.clone()?;
        let (w, h) = app.image_dimensions?;
        Some((rgba, w, h))
    } else {
        let path = app.images.get(app.current_index)?;

        // A mip level or ICO page displayed from the texture sidebar:
        // copy/save write those pixels, re-decoded from disk (the sub-image
        // bytes never live in `active_rgba`).
        if app.current_mip > 0 {
            let decoded = image_loader::load_dds_mip(path, app.current_mip).ok()?;
            let frame = decoded.frames.first()?;
            let layer = frame
                .layers
                .get(app.current_layer)
                .or_else(|| frame.layers.last())?;
            return Some((layer.clone(), decoded.width, decoded.height));
        }
        if let Some(page) = app.current_page {
            let bytes = std::fs::read(path).ok()?;
            let (rgba, width, height) = crate::ico::decode_page(&bytes, page).ok()?;
            return Some((rgba, width, height));
        }

        if app.target_path.as_ref() == Some(path)
            && let Some(frames) = &app.active_rgba
        {
            let window_start = app
                .displayed_image
                .as_ref()
                .map_or(0, |image| image.window_start);
            if let Some(local) = app.current_frame.checked_sub(window_start)
                && let Some(rgba) = displayed_layer(frames, local, app.current_layer)
            {
                let (w, h) = app.image_dimensions?;
                return Some((rgba.clone(), w, h));
            }
        }

        // The current frame is outside the resident window (or this was a
        // cache hit): decode just that frame.
        match image_loader::load_frame(path, app.current_frame) {
            Ok((rgba, w, h)) => Some((rgba, w, h)),
            Err(e) => {
                log::warn!("Failed to load image: {}", e);
                None
            }
        }
    }
}

impl PhotonApp {
    pub(crate) fn copy_to_clipboard(&self) {
        // While the error overlay is up there is no image to copy; Ctrl+C
        // copies the error message text instead (it's what's on screen).
        if let Some(overlay) = &self.error_overlay {
            let message = match overlay {
                crate::app::StatusOverlay::Error(msg) => msg.clone(),
                crate::app::StatusOverlay::UnsupportedFormat(name) => {
                    format!("Unsupported format: {name}")
                }
                crate::app::StatusOverlay::Loading(msg) => msg.clone(),
                crate::app::StatusOverlay::NoImages | crate::app::StatusOverlay::FolderEmpty => {
                    "No images loaded.".to_string()
                }
                crate::app::StatusOverlay::DirectoryGone(name) => {
                    format!("Folder no longer available: {name}")
                }
            };
            std::thread::spawn(move || {
                let mut clipboard = match Clipboard::new() {
                    Ok(c) => c,
                    Err(e) => {
                        log::error!("Clipboard error: {}", e);
                        return;
                    }
                };
                if let Err(e) = clipboard.set_text(message) {
                    log::error!("Failed to set clipboard text: {}", e);
                }
            });
            return;
        }

        let (rgba, width, height) = match current_rgba(self) {
            Some(v) => v,
            None => return,
        };
        let (img_width, img_height) = (width as usize, height as usize);

        let (final_rgba, final_width, final_height) = if let Some(sel) = &self.selection_image_rect
        {
            crop_rgba(&rgba, img_width, img_height, *sel)
        } else {
            (rgba, img_width, img_height)
        };

        std::thread::spawn(move || {
            let mut clipboard = match Clipboard::new() {
                Ok(c) => c,
                Err(e) => {
                    log::error!("Clipboard error: {}", e);
                    return;
                }
            };

            let img_data = arboard::ImageData {
                width: final_width,
                height: final_height,
                bytes: final_rgba.into(),
            };

            if let Err(e) = clipboard.set_image(img_data) {
                log::error!("Failed to set clipboard: {}", e);
            }
        });
    }

    /// Send decoded pixel bytes to the loader worker as a paste; shared by the
    /// clipboard read and the `Event::PasteImage` path.
    fn begin_paste(&mut self, rgba: Vec<u8>, width: u32, height: u32, ctx: &egui::Context) {
        // External clipboard data is the one decoded source that trusts dims
        // it did not compute; refuse a mismatched buffer instead of letting it
        // panic in crop/copy or slice short in the render pass.
        if rgba.len() != width as usize * height as usize * 4 {
            log::warn!(
                "Paste rejected: buffer/size mismatch ({} bytes for {}x{}x4)",
                rgba.len(),
                width,
                height
            );
            return;
        }
        if self.request_sender.is_some() {
            // A paste replaces the displayed target; stop any stream running
            // for the image it displaces.
            self.cancel_streams();
            self.reset_texture_sidebar();
            self.is_pasted = true;
            self.is_loading = true;
            self.target_path = None; // Important so check_load_complete knows it's the paste
            self.error_overlay = None;
            self.clear_edit_history();
            if let Some(sender) = &self.request_sender {
                let _ = sender.send(WorkerMessage::Paste {
                    rgba,
                    width,
                    height,
                });
            }
            ctx.request_repaint();
        }
    }

    pub(crate) fn paste_from_clipboard(&mut self, ctx: &eframe::egui::Context) {
        let mut clipboard = match Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                log::error!("Clipboard error: {}", e);
                return;
            }
        };

        match clipboard.get_image() {
            Ok(img) => {
                let width = img.width as u32;
                let height = img.height as u32;
                self.begin_paste(img.bytes.to_vec(), width, height, ctx);
            }
            Err(e) => {
                log::info!("No image in clipboard or failed to get image: {}", e);
            }
        }
    }

    /// Paste an image egui-winit read from the clipboard (`Event::PasteImage`).
    pub(crate) fn paste_color_image(
        &mut self,
        image: &egui::ColorImage,
        ctx: &eframe::egui::Context,
    ) {
        let (rgba, width, height) = color_image_to_rgba(image);
        self.begin_paste(rgba, width, height, ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn current_rgba_uses_displayed_layer() {
        let mut app = PhotonApp::new();
        app.images = vec![PathBuf::from("/cube.dds")];
        app.target_path = Some(PathBuf::from("/cube.dds"));
        app.active_rgba = Some(vec![vec![
            vec![1, 1, 1, 1],
            vec![2, 2, 2, 2],
            vec![3, 3, 3, 3],
        ]]);
        app.image_dimensions = Some((1, 1));

        app.current_layer = 1;
        assert_eq!(current_rgba(&app).unwrap().0, vec![2, 2, 2, 2]);

        app.current_layer = 2;
        assert_eq!(current_rgba(&app).unwrap().0, vec![3, 3, 3, 3]);
    }

    #[test]
    fn current_rgba_follows_the_displayed_frame() {
        let mut app = PhotonApp::new();
        app.images = vec![PathBuf::from("/anim.gif")];
        app.target_path = Some(PathBuf::from("/anim.gif"));
        app.active_rgba = Some(vec![
            vec![vec![10, 10, 10, 255]],
            vec![vec![20, 20, 20, 255]],
        ]);
        app.image_dimensions = Some((1, 1));

        app.current_frame = 1;
        assert_eq!(current_rgba(&app).unwrap().0, vec![20, 20, 20, 255]);
    }

    #[test]
    fn color_image_converts_to_straight_rgba() {
        // Opaque red and a half-alpha green; Color32 is premultiplied, the
        // worker and savers take straight RGBA.
        let image =
            egui::ColorImage::from_rgba_unmultiplied([2, 1], &[255, 0, 0, 255, 0, 255, 0, 128]);
        let (rgba, width, height) = color_image_to_rgba(&image);
        assert_eq!((width, height), (2, 1));
        assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);
        let green = &rgba[4..8];
        assert_eq!(green[3], 128);
        for (got, want) in green.iter().zip([0u8, 255, 0]) {
            assert!(
                (*got as i32 - want as i32).abs() <= 1,
                "un-premultiplied green {green:?} should recover {want}"
            );
        }
    }

    #[test]
    fn test_crop_rgb_f32_crops_and_clamps() {
        // 2x2 linear RGB: (0,0) red, (1,0) green, (0,1) blue, (1,1) white.
        let rgb: Vec<f32> = vec![
            1.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, //
            0.0, 0.0, 1.0, //
            1.0, 1.0, 1.0,
        ];
        let rect = egui::Rect::from_min_size(egui::pos2(1.0, 0.0), egui::vec2(1.0, 1.0));
        let (out, w, h) = crop_rgb_f32(&rgb, 2, 2, rect);
        assert_eq!((w, h), (1, 1));
        assert_eq!(out, vec![0.0, 1.0, 0.0]);

        let (out, w, h) = crop_rgb_f32(
            &rgb,
            2,
            2,
            egui::Rect::from_min_size(egui::pos2(5.0, 5.0), egui::vec2(1.0, 1.0)),
        );
        assert_eq!((w, h), (2, 2), "an empty crop returns the input");
        assert_eq!(out, rgb);
    }

    #[test]
    fn test_crop_rgba_full_when_rect_empty() {
        // 2x2 image, all red
        let rgba: Vec<u8> = vec![
            255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
        ];
        let (out, w, h) = crop_rgba(&rgba, 2, 2, egui::Rect::NOTHING);
        assert_eq!(w, 2);
        assert_eq!(h, 2);
        assert_eq!(out, rgba);
    }

    #[test]
    fn test_crop_rgba_single_pixel() {
        // 2x2: top-left red, top-right green, bottom-left blue, bottom-right white
        let rgba: Vec<u8> = vec![
            255, 0, 0, 255, // (0,0) red
            0, 255, 0, 255, // (1,0) green
            0, 0, 255, 255, // (0,1) blue
            255, 255, 255, 255, // (1,1) white
        ];
        let rect = egui::Rect::from_min_size(egui::pos2(1.0, 0.0), egui::vec2(1.0, 1.0));
        let (out, w, h) = crop_rgba(&rgba, 2, 2, rect);
        assert_eq!(w, 1);
        assert_eq!(h, 1);
        assert_eq!(out, vec![0, 255, 0, 255]);
    }

    #[test]
    fn test_crop_rgba_clamps_to_bounds() {
        let rgba: Vec<u8> = vec![255, 0, 0, 255, 0, 255, 0, 255];
        // rect extends past the image; should clamp to width 1, height 1
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(10.0, 10.0));
        let (out, w, h) = crop_rgba(&rgba, 2, 1, rect);
        assert_eq!(w, 2);
        assert_eq!(h, 1);
        assert_eq!(out, rgba);
    }

    #[test]
    fn crop_rgba_ignores_a_buffer_whose_length_disagrees_with_the_dimensions() {
        // Cropping is undefined against bytes the dims don't describe (short
        // buffer used to index-panic); the input is returned unchanged.
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(2.0, 2.0));
        let (out, w, h) = crop_rgba(&[1, 2, 3], 3, 2, rect.clone());
        assert_eq!((out, w, h), (vec![1, 2, 3], 3, 2));
        // Same for a buffer longer than the dimensions describe.
        let (out, w, h) = crop_rgba(&vec![0u8; 25], 2, 2, rect);
        assert_eq!((out, w, h), (vec![0u8; 25], 2, 2));
    }

    /// Build an RGBA8 DDS with a 3-level mip chain whose mip `level` is
    /// filled with `fills[level]`.
    fn write_mip_chain_dds(path: &std::path::Path, fills: [u8; 3]) {
        let data: Vec<u8> = [0u32, 1, 2]
            .iter()
            .flat_map(|&level| {
                let dim = crate::image_loader::mip_dimension(8, level as usize) as usize;
                vec![fills[level as usize]; dim * dim * 4]
            })
            .collect();
        let mut dds = image_dds::ddsfile::Dds::new_dxgi(image_dds::ddsfile::NewDxgiParams {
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
        dds.data = data;
        let mut f = std::fs::File::create(path).expect("create file");
        dds.write(&mut f).expect("write dds");
    }

    #[test]
    fn current_rgba_falls_back_to_the_displayed_mip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("mips.dds");
        write_mip_chain_dds(&path, [10, 20, 30]);

        let mut app = PhotonApp::new();
        app.images = vec![path.clone()];
        app.target_path = Some(path);
        app.current_mip = 1;
        // active_rgba must be ignored: it holds no sub-image bytes.
        app.active_rgba = Some(vec![vec![vec![9, 9, 9, 9]]]);

        let (rgba, w, h) = current_rgba(&app).expect("mip pixels");
        assert_eq!((w, h), (4, 4));
        assert_eq!(rgba, vec![20; 4 * 4 * 4]);
    }

    /// A two-page ICO whose pages are real PNG payloads.
    fn write_two_page_ico(path: &std::path::Path) {
        let pages: Vec<Vec<u8>> = [[255u8, 0, 0, 255], [0, 255, 0, 255]]
            .iter()
            .map(|color| {
                use image::ImageEncoder as _;
                let pixels: Vec<u8> = std::iter::repeat(*color).take(4).flatten().collect();
                let mut png = Vec::new();
                image::codecs::png::PngEncoder::new(&mut png)
                    .write_image(&pixels, 2, 2, image::ExtendedColorType::Rgba8)
                    .expect("encode page");
                png
            })
            .collect();
        let mut out = Vec::new();
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&(pages.len() as u16).to_le_bytes());
        let mut offset = 6 + pages.len() * 16;
        for (page, dim) in pages.iter().zip([2u8, 2]) {
            out.push(dim);
            out.push(dim);
            out.push(0);
            out.push(0);
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&32u16.to_le_bytes());
            out.extend_from_slice(&(page.len() as u32).to_le_bytes());
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += page.len();
        }
        for page in &pages {
            out.extend_from_slice(page);
        }
        std::fs::write(path, out).expect("write ico");
    }

    #[test]
    fn current_rgba_falls_back_to_the_displayed_ico_page() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("icon.ico");
        write_two_page_ico(&path);

        let mut app = PhotonApp::new();
        app.images = vec![path.clone()];
        app.target_path = Some(path);

        // Equal scores: the decoder's best entry is the last one (green).
        let (rgba, w, h) = current_rgba(&app).expect("default page");
        assert_eq!((w, h), (2, 2));
        assert_eq!(&rgba[..4], &[0, 255, 0, 255], "the decoder's best entry");

        app.current_page = Some(0);
        let (rgba, w, h) = current_rgba(&app).expect("page 0");
        assert_eq!((w, h), (2, 2));
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn begin_paste_rejects_a_buffer_that_disagrees_with_its_dimensions() {
        use crate::app::{PhotonApp, WorkerMessage};

        let mut app = PhotonApp::new();
        let (tx, rx) = std::sync::mpsc::channel();
        app.request_sender = Some(tx);
        let ctx = egui::Context::default();

        // 12 bytes for 2x2x4: rejected before any worker message flies.
        app.begin_paste(vec![0; 12], 2, 2, &ctx);
        assert!(!app.is_pasted);
        assert!(rx.try_recv().is_err());

        // An exact buffer goes through as a normal paste.
        app.begin_paste(vec![0; 16], 2, 2, &ctx);
        assert!(app.is_pasted);
        match rx.try_recv() {
            Ok(WorkerMessage::Paste {
                rgba,
                width,
                height,
            }) => {
                assert_eq!((rgba.len(), width, height), (16, 2, 2));
            }
            Ok(_) => panic!("the worker received something other than a paste"),
            Err(e) => panic!("the paste never reached the worker: {e}"),
        }
    }
}
