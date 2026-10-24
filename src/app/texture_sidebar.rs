//! Texture inspection sidebar (Texture-sidebar-design.md): one card per
//! sub-image — animation frames, cubemap faces / array layers, DDS mip
//! levels and ICO/cursor pages.
//!
//! Cards load lazily: scrolling one into view requests a thumbnail on the
//! dedicated sidebar worker (full decode, then downscale). Thumbnails live in
//! their own bounded LRU — they never enter the canvas texture cache.
//! Clicking a card displays that sub-image in the canvas: frames seek the
//! animation, layers switch the face, mips and pages decode and upload on
//! demand through the same tile pipeline.

use crate::app::PhotonApp;
use crate::ico;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

/// Thumbnails kept decoded at once. Scrolled-out cards age out and re-request
/// when scrolled back.
pub(crate) const THUMB_CACHE_CAP: usize = 128;
/// Decodes allowed in flight; the single worker stays responsive to
/// navigation because the queue never grows past this.
const MAX_IN_FLIGHT: usize = 8;

/// One card's sub-image family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SubImageKind {
    Frame,
    Layer,
    Mip,
    Page,
}

/// LRU key for the thumbnail buffer. `layer` only matters for mip cards
/// (the thumbnails follow the selected cubemap face / array entry).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ThumbKey {
    pub path: PathBuf,
    pub kind: SubImageKind,
    pub index: usize,
    pub layer: usize,
}

/// Thumbnail slot state: requested, decodable, or failed (failure is cached
/// so a broken sub-image does not loop the worker).
pub(crate) enum ThumbState {
    Pending,
    Ready(egui::TextureHandle),
    Failed,
}

/// Sub-image structure of the current target, from header reads only.
#[derive(Debug, Clone, Default)]
pub(crate) struct SubimageInfo {
    /// DDS mipmap levels (always ≥ 1); `None` for non-DDS targets.
    pub mips: Option<usize>,
    /// ICO/cursor pages, in directory order.
    pub pages: Vec<ico::IcoEntry>,
}

/// One card in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SubImageCard {
    pub kind: SubImageKind,
    pub index: usize,
    pub caption: String,
    /// The sub-image's pixel dimensions, drawn in the card's bottom-left
    /// corner: mip levels and ICO pages shrink per entry, frames and layers
    /// carry the image's own size.
    pub size: (u32, u32),
}

/// The caption in a card's top-right corner; wording per the design brief.
pub(crate) fn caption(kind: SubImageKind, index: usize, is_cubemap: bool) -> String {
    match kind {
        SubImageKind::Frame => format!("[frame] {:04}", index + 1),
        SubImageKind::Layer if is_cubemap => format!(
            "[cubemap orientation] {}",
            crate::app::CUBEMAP_FACE_LABELS
                .get(index)
                .unwrap_or(&"?")
        ),
        SubImageKind::Layer => format!("[array layer] {:02}", index + 1),
        SubImageKind::Mip => format!("[mipmap level] {}", index),
        SubImageKind::Page => format!("[page] {:02}", index + 1),
    }
}

/// The card list for the displayed image. Families appear only when they hold
/// more than one sub-image, so a still shows no cards at all. `dims` is the
/// mip-0 / frame size the mip and frame/layer cards derive theirs from. Pure;
/// tested.
pub(crate) fn build_cards(
    is_animation: bool,
    frames: usize,
    layers: usize,
    is_cubemap: bool,
    mips: Option<usize>,
    pages: &[ico::IcoEntry],
    dims: (u32, u32),
) -> Vec<SubImageCard> {
    let mut cards = Vec::new();
    if is_animation && frames > 1 {
        for index in 0..frames {
            cards.push(SubImageCard {
                kind: SubImageKind::Frame,
                index,
                caption: caption(SubImageKind::Frame, index, false),
                size: dims,
            });
        }
    }
    if layers > 1 {
        for index in 0..layers {
            cards.push(SubImageCard {
                kind: SubImageKind::Layer,
                index,
                caption: caption(SubImageKind::Layer, index, is_cubemap),
                size: dims,
            });
        }
    }
    if mips.is_some_and(|mips| mips > 1) {
        for index in 0..mips.unwrap() {
            cards.push(SubImageCard {
                kind: SubImageKind::Mip,
                index,
                caption: caption(SubImageKind::Mip, index, false),
                size: ((dims.0 >> index).max(1), (dims.1 >> index).max(1)),
            });
        }
    }
    if pages.len() > 1 {
        for (index, entry) in pages.iter().enumerate() {
            cards.push(SubImageCard {
                kind: SubImageKind::Page,
                index,
                caption: caption(SubImageKind::Page, index, false),
                size: (entry.width, entry.height),
            });
        }
    }
    cards
}

/// Read the sub-image structure of `path` from its headers. Runs on a throwaway
/// probe thread; pure with respect to app state.
pub(crate) fn probe_subimages(path: &Path) -> SubimageInfo {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match extension.as_deref() {
        Some("dds") => SubimageInfo {
            mips: crate::image_loader::dds_mip_count(path),
            pages: Vec::new(),
        },
        Some("ico") | Some("cur") => SubimageInfo {
            mips: None,
            pages: std::fs::read(path)
                .ok()
                .and_then(|bytes| ico::parse_directory(&bytes))
                .unwrap_or_default(),
        },
        _ => SubimageInfo::default(),
    }
}

/// Requests to the sidebar worker.
pub(crate) enum SidebarRequest {
    /// Decode the keyed sub-image and downscale it into the card box.
    Thumbnail {
        key: ThumbKey,
        max_w: u32,
        max_h: u32,
    },
    /// Decode mip `mip` (every array layer) at full size for the canvas.
    DisplayMip { path: PathBuf, mip: usize },
    /// Decode ICO page `page` at full size for the canvas.
    DisplayPage { path: PathBuf, page: usize },
}

/// Results from the sidebar worker.
pub(crate) enum SidebarResult {
    /// `None` marks a decode failure (cached, so it is not retried in a loop).
    Thumbnail {
        key: ThumbKey,
        image: Option<(Vec<u8>, u32, u32)>,
    },
    /// A full-size sub-image, GPU-resident; `None` marks a decode failure.
    Display {
        path: PathBuf,
        kind: SubImageKind,
        index: usize,
        image: Option<Arc<crate::render::RenderImage>>,
    },
}

impl PhotonApp {
    /// Spawn the dedicated sidebar worker. Called once at startup, after the
    /// wgpu device exists (it uploads display sub-images directly).
    pub(crate) fn init_texture_sidebar_worker(&mut self) {
        if self.thumb_sender.is_some() {
            return;
        }
        let device = self.device.clone().expect("wgpu device not initialized");
        let queue = self.queue.clone().expect("wgpu queue not initialized");
        let renderer = self
            .image_renderer
            .clone()
            .expect("image renderer not initialized");
        let max_dim = device.limits().max_texture_dimension_2d;
        let (req_tx, req_rx) = std::sync::mpsc::channel::<SidebarRequest>();
        let (res_tx, res_rx) = std::sync::mpsc::channel::<SidebarResult>();
        self.thumb_sender = Some(req_tx);
        self.thumb_receiver = Some(res_rx);
        std::thread::spawn(move || {
            sidebar_worker(
                req_rx,
                res_tx,
                device,
                queue,
                renderer.tile_layout.clone(),
                max_dim,
            );
        });
    }

    /// The card list for the currently displayed image.
    pub(crate) fn subimage_cards(&self) -> Vec<SubImageCard> {
        let Some(image) = self.displayed_image.as_ref() else {
            return Vec::new();
        };
        let frames = self.subimage_frame_count(image);
        let layers = image.layer_count(
            self.current_frame
                .min(image.frame_count().saturating_sub(1)),
        );
        let info = self.current_subimage_info();
        build_cards(
            image.is_animation(),
            frames,
            layers,
            image.is_cubemap,
            info.and_then(|info| info.mips),
            info.map(|info| info.pages.as_slice()).unwrap_or(&[]),
            image.dims(),
        )
    }

    /// How many frame cards the animation shows: the known total once a
    /// decode reached the stream's end, otherwise the request frontier. The
    /// frontier is monotonic per target (see `cancel_streams`), so a seek
    /// that rewinds the lookahead and drops cached frames never shrinks the
    /// list.
    pub(crate) fn subimage_frame_count(&self, image: &crate::render::RenderImage) -> usize {
        self.animation_total
            .or_else(|| image.animation.and_then(|a| a.total_frames))
            // Still streaming: cards exist for every frame the decode
            // frontier has reached, and the list grows with playback.
            .unwrap_or_else(|| {
                (self.animation_frame_frontier + 1).max(image.frame_count())
            })
    }

    /// The sub-image probe for the current target, `None` while the probe has
    /// not reported (or reports for another path).
    fn current_subimage_info(&self) -> Option<&SubimageInfo> {
        let (path, info) = self.subimage_info.as_ref()?;
        if self.target_path.as_ref() != Some(path) {
            return None;
        }
        Some(info)
    }

    /// Whether the sidebar has anything to show: at least one family holding
    /// more than one sub-image (an animation, a multi-layer/mip DDS, a
    /// multi-page ICO). The panel collapses — and its toolbar button sits
    /// disabled — otherwise; the open flag alone decides nothing, so a
    /// sub-imaged image loading while the flag is set brings the panel back.
    pub(crate) fn texture_sidebar_has_data(&self) -> bool {
        let Some(image) = self.displayed_image.as_ref() else {
            return false;
        };
        if image.is_animation() && self.subimage_frame_count(image) > 1 {
            return true;
        }
        if image.layer_count(
            self.current_frame
                .min(image.frame_count().saturating_sub(1)),
        ) > 1
        {
            return true;
        }
        let Some(info) = self.current_subimage_info() else {
            return false;
        };
        info.mips.is_some_and(|mips| mips > 1) || info.pages.len() > 1
    }

    /// Whether the panel is shown this frame: the user's open flag AND data
    /// to show (UI-DESIGN: the panel reserves no space without content).
    pub(crate) fn texture_sidebar_visible(&self) -> bool {
        self.texture_sidebar_open && self.texture_sidebar_has_data()
    }

    /// Drop every sidebar card/thumb state; called when the target changes
    /// (the mip/page selection belongs to the previous file too).
    pub(crate) fn reset_texture_sidebar(&mut self) {
        self.current_mip = 0;
        self.current_page = None;
        self.thumb_cache.clear();
        self.thumb_in_flight.clear();
        self.display_request = None;
        self.subimage_info = None;
        self.subimage_probe = None;
    }

    /// Queue a thumbnail for `key` unless it is already loaded or in flight.
    pub(crate) fn request_thumbnail(&mut self, key: ThumbKey, max_w: u32, max_h: u32) {
        if self.thumb_in_flight.contains(&key) || self.thumb_cache.contains(&key) {
            return;
        }
        let Some(sender) = &self.thumb_sender else {
            return;
        };
        let _ = sender.send(SidebarRequest::Thumbnail { key: key.clone(), max_w, max_h });
        self.thumb_cache.put(key.clone(), ThumbState::Pending);
        self.thumb_in_flight.insert(key);
    }

    /// Queue a full-size decode of a mip level or ICO page for the canvas.
    pub(crate) fn request_display(&mut self, kind: SubImageKind, index: usize) {
        if self.display_request == Some((kind, index)) {
            return;
        }
        let Some(path) = self.target_path.clone() else {
            return;
        };
        let Some(sender) = &self.thumb_sender else {
            return;
        };
        let request = match kind {
            SubImageKind::Mip => SidebarRequest::DisplayMip { path, mip: index },
            SubImageKind::Page => SidebarRequest::DisplayPage { path, page: index },
            _ => return,
        };
        let _ = sender.send(request);
        self.display_request = Some((kind, index));
    }

    /// The thumbnail slot for a card, if one is resident.
    pub(crate) fn thumb_state(&self, key: &ThumbKey) -> Option<&ThumbState> {
        self.thumb_cache.peek(key)
    }

    /// Apply a card click: seek the frame, switch the layer, or decode the
    /// mip/page onto the canvas.
    pub(crate) fn card_clicked(&mut self, card: &SubImageCard) {
        match card.kind {
            SubImageKind::Frame => {
                if self
                    .displayed_image
                    .as_ref()
                    .is_some_and(|image| image.animation_incomplete())
                {
                    return;
                }
                if card.index == self.current_frame {
                    return;
                }
                self.animation_playing = false;
                self.animation_frame_started = None;
                self.request_animation_frame(card.index, false, true);
            }
            SubImageKind::Layer => self.select_layer(card.index),
            SubImageKind::Mip => {
                if card.index == self.current_mip {
                    return;
                }
                self.current_mip = card.index;
                if card.index == 0 {
                    // Mip 0 is the native display (possibly BC-compressed);
                    // restore it through the normal load path. A pending mip
                    // decode is dropped: its result must not install itself
                    // over the restored display.
                    self.display_request = None;
                    self.request_current();
                } else {
                    self.request_display(SubImageKind::Mip, card.index);
                }
            }
            SubImageKind::Page => {
                if self.current_page == Some(card.index) {
                    return;
                }
                self.current_page = Some(card.index);
                self.request_display(SubImageKind::Page, card.index);
            }
        }
    }

    /// Whether `card` is the one the canvas currently displays.
    pub(crate) fn card_selected(&self, card: &SubImageCard) -> bool {
        match card.kind {
            SubImageKind::Frame => card.index == self.current_frame,
            SubImageKind::Layer => card.index == self.current_layer,
            SubImageKind::Mip => card.index == self.current_mip,
            SubImageKind::Page => {
                // Before any click the canvas shows the decoder's "best"
                // entry; highlight it so the panel tells the truth.
                let shown = self.current_page.unwrap_or_else(|| {
                    self.subimage_info
                        .as_ref()
                        .filter(|(path, _)| self.target_path.as_ref() == Some(path))
                        .and_then(|(_, info)| ico::best_entry_index(&info.pages))
                        .unwrap_or(0)
                });
                card.index == shown
            }
        }
    }

    /// Poll the probe thread and the sidebar worker. Called once per frame.
    pub(crate) fn check_texture_sidebar(&mut self, ctx: &egui::Context) {
        // One header probe per target, spawned on demand.
        if let Some(target) = self.target_path.clone() {
            let have = self
                .subimage_info
                .as_ref()
                .is_some_and(|(path, _)| path == &target);
            let probing = self
                .subimage_probe
                .as_ref()
                .is_some_and(|(path, _)| path == &target);
            if !have && !probing {
                let (tx, rx) = std::sync::mpsc::channel();
                let probe_target = target.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(probe_subimages(&probe_target));
                });
                self.subimage_probe = Some((target, rx));
            }
        }
        if let Some((path, rx)) = self.subimage_probe.take() {
            match rx.try_recv() {
                Ok(info) => {
                    if self.target_path.as_deref() == Some(path.as_path()) {
                        self.subimage_info = Some((path, info));
                        ctx.request_repaint();
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.subimage_probe = Some((path, rx));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }

        let Some(receiver) = self.thumb_receiver.take() else {
            return;
        };
        while let Ok(result) = receiver.try_recv() {
            match result {
                SidebarResult::Thumbnail { key, image } => {
                    self.thumb_in_flight.remove(&key);
                    match image {
                        Some((rgba, w, h)) => {
                            let color = egui::ColorImage::from_rgba_unmultiplied(
                                [w as usize, h as usize],
                                &rgba,
                            );
                            let handle = ctx.load_texture(
                                "subimage_thumbnail",
                                color,
                                egui::TextureOptions::LINEAR,
                            );
                            self.thumb_cache.put(key, ThumbState::Ready(handle));
                        }
                        None => {
                            self.thumb_cache.put(key, ThumbState::Failed);
                        }
                    }
                    ctx.request_repaint();
                }
                SidebarResult::Display {
                    path,
                    kind,
                    index,
                    image,
                } => {
                    // Only the newest request installs itself; a result for a
                    // superseded click (another mip chosen, mip 0 restored) is
                    // dropped with its request.
                    let latest = self.display_request == Some((kind, index));
                    if latest {
                        self.display_request = None;
                    }
                    if let Some(image) = image {
                        if latest && self.target_path.as_deref() == Some(path.as_path()) {
                            self.apply_subimage_display(kind, index, image);
                        }
                    }
                    ctx.request_repaint();
                }
            }
        }
        self.thumb_receiver = Some(receiver);
    }

    /// Install a decoded mip level / ICO page as the displayed image. The
    /// canvas keeps its zoom; copy/save fall back to a matching re-decode.
    fn apply_subimage_display(
        &mut self,
        kind: SubImageKind,
        index: usize,
        image: Arc<crate::render::RenderImage>,
    ) {
        let (width, height) = image.dims();
        if width == 0 || height == 0 {
            return;
        }
        self.displayed_image = Some(image);
        self.image_dimensions = Some((width, height));
        self.current_color_space = Some(self.displayed_image.as_ref().unwrap().color_space);
        self.current_hdr = self.displayed_image.as_ref().unwrap().hdr;
        self.current_frame = 0;
        let layers = self.displayed_image.as_ref().unwrap().layer_count(0);
        self.current_layer = self.current_layer.min(layers.saturating_sub(1));
        self.active_rgba = None;
        self.is_loading = false;
        match kind {
            SubImageKind::Mip => self.current_mip = index,
            SubImageKind::Page => self.current_page = Some(index),
            _ => {}
        }
    }

    /// Room left for another thumbnail decode.
    pub(crate) fn thumbnail_slots_free(&self) -> bool {
        self.thumb_in_flight.len() < MAX_IN_FLIGHT
    }
}

/// The sidebar worker: full decodes, downscaled thumbnails, and GPU-resident
/// display uploads. One thread, queue bounded by the caller.
fn sidebar_worker(
    requests: Receiver<SidebarRequest>,
    results: Sender<SidebarResult>,
    device: wgpu::Device,
    queue: Arc<wgpu::Queue>,
    tile_layout: wgpu::BindGroupLayout,
    max_dim: u32,
) {
    while let Ok(request) = requests.recv() {
        match request {
            SidebarRequest::Thumbnail { key, max_w, max_h } => {
                let image = decode_thumbnail(&key).and_then(|(rgba, w, h)| {
                    downscale(rgba, w, h, max_w, max_h)
                });
                let _ = results.send(SidebarResult::Thumbnail {
                    key,
                    image: image.map(|(rgba, w, h)| (rgba, w as u32, h as u32)),
                });
            }
            SidebarRequest::DisplayMip { path, mip } => {
                let image = crate::image_loader::load_dds_mip(&path, mip)
                    .ok()
                    .map(|decoded| build_display_image(&decoded, &device, &queue, &tile_layout, max_dim));
                let _ = results.send(SidebarResult::Display {
                    path,
                    kind: SubImageKind::Mip,
                    index: mip,
                    image,
                });
            }
            SidebarRequest::DisplayPage { path, page } => {
                let image = std::fs::read(&path)
                    .ok()
                    .and_then(|bytes| ico::decode_page(&bytes, page).ok())
                    .map(|(rgba, w, h)| {
                        let decoded = crate::image_loader::DecodedImage {
                            frames: vec![crate::image_loader::Frame {
                                layers: vec![rgba],
                                delay: None,
                            }],
                            width: w,
                            height: h,
                            is_cubemap: false,
                            format: crate::image_loader::DecodedFormat::Rgba8,
                            color_space: crate::image_loader::ColorSpace::Srgb,
                            icc_lut: None,
                            animation: None,
                        };
                        build_display_image(&decoded, &device, &queue, &tile_layout, max_dim)
                    });
                let _ = results.send(SidebarResult::Display {
                    path,
                    kind: SubImageKind::Page,
                    index: page,
                    image,
                });
            }
        }
    }
}

fn build_display_image(
    decoded: &crate::image_loader::DecodedImage,
    device: &wgpu::Device,
    queue: &Arc<wgpu::Queue>,
    tile_layout: &wgpu::BindGroupLayout,
    max_dim: u32,
) -> Arc<crate::render::RenderImage> {
    let ctx = crate::render::RenderContext {
        device,
        queue,
        tile_layout,
        max_dim,
    };
    Arc::new(crate::render::build_render_image(
        &ctx,
        &decoded.frames,
        crate::render::RenderImageSpec {
            width: decoded.width,
            height: decoded.height,
            is_cubemap: decoded.is_cubemap,
            format: decoded.format,
            color_space: decoded.color_space,
            icc_lut: None,
            animation: None,
        },
    ))
}

/// Decode one sub-image to full-size RGBA8 for a thumbnail.
fn decode_thumbnail(key: &ThumbKey) -> Option<(Vec<u8>, u32, u32)> {
    match key.kind {
        SubImageKind::Frame => crate::image_loader::load_frame(&key.path, key.index).ok(),
        SubImageKind::Layer => {
            let decoded =
                crate::image_loader::load_image_opts(&key.path, crate::image_loader::DecodeOptions::cpu())
                    .ok()?;
            let frame = decoded.frames.first()?;
            let layer = frame.layers.get(key.layer).or_else(|| frame.layers.last())?;
            Some((
                layer_to_rgba8(layer.clone(), decoded.format),
                decoded.width,
                decoded.height,
            ))
        }
        SubImageKind::Mip => {
            let decoded = crate::image_loader::load_dds_mip(&key.path, key.index).ok()?;
            let frame = decoded.frames.first()?;
            let layer = frame.layers.get(key.layer).or_else(|| frame.layers.last())?;
            Some((
                layer_to_rgba8(layer.clone(), decoded.format),
                decoded.width,
                decoded.height,
            ))
        }
        SubImageKind::Page => {
            let bytes = std::fs::read(&key.path).ok()?;
            ico::decode_page(&bytes, key.index).ok()
        }
    }
}

/// Half-float layers (float/BC6H DDS) clamp into 8-bit for thumbnails.
fn layer_to_rgba8(bytes: Vec<u8>, format: crate::image_loader::DecodedFormat) -> Vec<u8> {
    match format {
        crate::image_loader::DecodedFormat::Float16 => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|component| {
                let value = half::f16::from_le_bytes(*component).to_f32().clamp(0.0, 1.0);
                (value * 255.0).round() as u8
            })
            .collect(),
        _ => bytes,
    }
}

/// Downscale to fit the card box, preserving aspect. A sub-image already
/// smaller than the box passes through; a buffer that disagrees with its
/// dimensions fails instead of panicking in the resampler.
fn downscale(rgba: Vec<u8>, w: u32, h: u32, max_w: u32, max_h: u32) -> Option<(Vec<u8>, usize, usize)> {
    if rgba.len() != (w as usize) * (h as usize) * 4 {
        return None;
    }
    if w <= max_w && h <= max_h {
        return Some((rgba, w as usize, h as usize));
    }
    let image = ::image::RgbaImage::from_raw(w, h, rgba)?;
    let thumb = ::image::DynamicImage::ImageRgba8(image).thumbnail(max_w, max_h);
    let (tw, th) = (thumb.width(), thumb.height());
    Some((thumb.into_rgba8().into_raw(), tw as usize, th as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_follow_the_brief_wording() {
        assert_eq!(caption(SubImageKind::Frame, 0, false), "[frame] 0001");
        assert_eq!(caption(SubImageKind::Frame, 11, false), "[frame] 0012");
        assert_eq!(caption(SubImageKind::Layer, 1, true), "[cubemap orientation] -X");
        assert_eq!(caption(SubImageKind::Layer, 5, true), "[cubemap orientation] -Z");
        assert_eq!(caption(SubImageKind::Layer, 6, true), "[cubemap orientation] ?");
        assert_eq!(caption(SubImageKind::Layer, 1, false), "[array layer] 02");
        assert_eq!(caption(SubImageKind::Mip, 0, false), "[mipmap level] 0");
        assert_eq!(caption(SubImageKind::Mip, 3, false), "[mipmap level] 3");
        assert_eq!(caption(SubImageKind::Page, 0, false), "[page] 01");
        assert_eq!(caption(SubImageKind::Page, 9, false), "[page] 10");
    }

    /// A three-entry page directory, as the ICO probe reports it.
    fn sample_pages() -> Vec<ico::IcoEntry> {
        vec![
            ico::IcoEntry { width: 16, height: 16, bpp: 32, length: 1, offset: 1 },
            ico::IcoEntry { width: 32, height: 32, bpp: 32, length: 1, offset: 1 },
            ico::IcoEntry { width: 256, height: 256, bpp: 32, length: 1, offset: 1 },
        ]
    }

    #[test]
    fn a_still_single_image_has_no_cards() {
        assert!(build_cards(false, 1, 1, false, None, &[], (64, 64)).is_empty());
        assert!(build_cards(false, 1, 1, false, Some(1), &[], (64, 64)).is_empty());
    }

    #[test]
    fn animation_frames_make_frame_cards() {
        let cards = build_cards(true, 4, 1, false, None, &[], (128, 64));
        assert_eq!(
            cards,
            (0..4)
                .map(|index| SubImageCard {
                    kind: SubImageKind::Frame,
                    index,
                    caption: caption(SubImageKind::Frame, index, false),
                    size: (128, 64),
                })
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn cubemap_faces_and_array_layers_make_layer_cards() {
        let cards = build_cards(false, 1, 6, true, None, &[], (512, 512));
        assert_eq!(cards.len(), 6);
        assert_eq!(cards[1].caption, "[cubemap orientation] -X");
        let cards = build_cards(false, 1, 3, false, None, &[], (512, 512));
        assert_eq!(cards.len(), 3);
        assert_eq!(cards[2].caption, "[array layer] 03");
    }

    #[test]
    fn dds_layers_and_mips_both_become_cards() {
        let cards = build_cards(false, 1, 2, true, Some(4), &[], (512, 256));
        assert_eq!(cards.len(), 6);
        assert_eq!(cards[0].kind, SubImageKind::Layer);
        assert_eq!(cards[2].kind, SubImageKind::Mip);
        assert_eq!(cards[3].caption, "[mipmap level] 1");
    }

    #[test]
    fn card_sizes_follow_their_family() {
        // Frames and layers carry the image's own size.
        let cards = build_cards(true, 2, 2, false, None, &[], (128, 64));
        assert_eq!(cards[0].size, (128, 64));
        assert_eq!(cards[2].size, (128, 64));
        // Mip levels halve, never below 1x1.
        let cards = build_cards(false, 1, 1, false, Some(4), &[], (512, 256));
        assert_eq!(cards[0].size, (512, 256));
        assert_eq!(cards[1].size, (256, 128));
        assert_eq!(cards[2].size, (128, 64));
        assert_eq!(cards[3].size, (64, 32));
        // A 1x1 base image keeps every mip at 1x1.
        let cards = build_cards(false, 1, 1, false, Some(3), &[], (1, 1));
        assert!(cards.iter().all(|card| card.size == (1, 1)));
        // ICO pages carry their entry's directory size.
        let pages = sample_pages();
        let cards = build_cards(false, 1, 1, false, None, &pages, (256, 256));
        assert_eq!(cards[0].size, (16, 16));
        assert_eq!(cards[1].size, (32, 32));
        assert_eq!(cards[2].size, (256, 256));
    }

    #[test]
    fn ico_pages_make_page_cards() {
        let pages = sample_pages();
        let cards = build_cards(false, 1, 1, false, None, &pages, (256, 256));
        assert_eq!(cards.len(), 3);
        assert_eq!(cards[0].caption, "[page] 01");
    }

    #[test]
    fn a_single_sub_image_family_stays_cardless() {
        // A still animation-less image with one layer, mip and page.
        assert!(build_cards(true, 1, 1, false, None, &[], (64, 64)).is_empty());
        assert!(build_cards(false, 1, 1, false, Some(1), &[], (64, 64)).is_empty());
        let one = [ico::IcoEntry { width: 32, height: 32, bpp: 32, length: 1, offset: 1 }];
        assert!(build_cards(false, 1, 1, false, None, &one, (64, 64)).is_empty());
    }

    #[test]
    fn sidebar_data_needs_a_multi_subimage_family() {
        // No image at all.
        assert!(!PhotonApp::new().texture_sidebar_has_data());
        // A still single image: nothing to show.
        let mut app = PhotonApp::new();
        app.displayed_image = Some(fake_image(1, 1, false));
        assert!(!app.texture_sidebar_has_data());
        // An animation with a known total above one frame.
        let mut app = animation_app();
        app.animation_total = Some(4);
        assert!(app.texture_sidebar_has_data());
        // A streaming animation still at frame 0 of unknown total: no cards
        // yet.
        assert!(!animation_app().texture_sidebar_has_data());
        // A multi-layer still (cubemap faces or array entries).
        let mut app = PhotonApp::new();
        app.displayed_image = Some(fake_image(1, 6, false));
        assert!(app.texture_sidebar_has_data());
        // Mip and page families come from the header probe.
        let mut app = PhotonApp::new();
        let path = PathBuf::from("tex.dds");
        app.target_path = Some(path.clone());
        app.displayed_image = Some(fake_image(1, 1, false));
        app.subimage_info = Some((path, SubimageInfo { mips: Some(4), pages: Vec::new() }));
        assert!(app.texture_sidebar_has_data());
        let mut app = PhotonApp::new();
        let path = PathBuf::from("icon.ico");
        app.target_path = Some(path.clone());
        app.displayed_image = Some(fake_image(1, 1, false));
        app.subimage_info = Some((path, SubimageInfo { mips: None, pages: sample_pages() }));
        assert!(app.texture_sidebar_has_data());
        // A single-page ICO stays cardless, and a probe for another path
        // does not count.
        let one = [ico::IcoEntry { width: 32, height: 32, bpp: 32, length: 1, offset: 1 }];
        let mut app = PhotonApp::new();
        let path = PathBuf::from("icon.ico");
        app.target_path = Some(path.clone());
        app.displayed_image = Some(fake_image(1, 1, false));
        app.subimage_info = Some((path, SubimageInfo { mips: None, pages: one.to_vec() }));
        assert!(!app.texture_sidebar_has_data());
        app.target_path = Some(PathBuf::from("other.ico"));
        assert!(!app.texture_sidebar_has_data());
        // Visibility is the open flag AND the data.
        app.displayed_image = Some(fake_image(1, 6, false));
        assert!(!app.texture_sidebar_visible());
        app.texture_sidebar_open = true;
        assert!(app.texture_sidebar_visible());
    }

    #[test]
    fn downscale_preserves_aspect_and_skips_small_images() {
        let rgba = vec![128u8; 8 * 4 * 4];
        // Smaller than the box: unchanged.
        assert_eq!(
            downscale(rgba.clone(), 8, 4, 100, 100).unwrap(),
            (rgba, 8, 4)
        );
        // Larger: fits the box, keeps aspect (8:4 -> 50:25).
        let big = vec![7u8; 800 * 400 * 4];
        let (out, w, h) = downscale(big, 800, 400, 100, 100).unwrap();
        assert_eq!((w, h), (100, 50));
        assert_eq!(out.len(), 100 * 50 * 4);
        // A buffer that disagrees with its dimensions fails.
        assert!(downscale(vec![0; 3], 8, 4, 100, 100).is_none());
    }

    #[test]
    fn probe_reports_nothing_for_plain_images() {
        let info = probe_subimages(Path::new("/nowhere/photo.png"));
        assert_eq!(info.mips, None);
        assert!(info.pages.is_empty());
    }

    #[test]
    fn probe_fails_softly_on_missing_files() {
        let info = probe_subimages(Path::new("/nowhere/texture.dds"));
        assert_eq!(info.mips, None);
        let info = probe_subimages(Path::new("/nowhere/icon.ico"));
        assert!(info.pages.is_empty());
    }

    // --- Interaction wiring (GPU-less stand-ins, like the loader tests) ---

    fn fake_image(frames: usize, layers: usize, animated: bool) -> Arc<crate::render::RenderImage> {
        Arc::new(crate::render::RenderImage {
            width: 16,
            height: 16,
            is_cubemap: layers == 6,
            color_space: crate::image_loader::ColorSpace::Srgb,
            hdr: false,
            has_profile: false,
            icc_lut: None,
            frames: (0..frames)
                .map(|_| {
                    Arc::new(crate::render::RenderFrame {
                        layers: (0..layers)
                            .map(|_| crate::render::Layer { tiles: Vec::new() })
                            .collect(),
                        delay: animated.then_some(std::time::Duration::from_millis(50)),
                    })
                })
                .collect(),
            animation: animated.then_some(crate::image_loader::AnimationInfo {
                loop_count: crate::image_loader::LoopCount::Infinite,
                truncated: false,
                incomplete: false,
                streaming: true,
                total_frames: None,
            }),
            window_start: 0,
        })
    }

    fn animation_app() -> PhotonApp {
        let mut app = PhotonApp::new();
        let path = PathBuf::from("a.gif");
        app.images = vec![path.clone()];
        app.target_path = Some(path);
        app.displayed_image = Some(fake_image(1, 1, true));
        app
    }

    #[test]
    fn frame_card_click_seeks_pauses_and_fetches() {
        let mut app = animation_app();
        let (tx, rx) = std::sync::mpsc::channel::<crate::app::WorkerMessage>();
        app.animation_sender = Some(tx);
        app.card_clicked(&SubImageCard {
            kind: SubImageKind::Frame,
            index: 1,
            caption: String::new(),
            size: (0, 0),
        });
        match rx.try_recv() {
            Ok(crate::app::WorkerMessage::AnimationFetch { target, .. }) => assert_eq!(target, 1),
            _ => panic!("expected an AnimationFetch"),
        }
    }

    #[test]
    fn mip_card_click_decodes_and_mip0_restores_the_native_display() {
        let mut app = PhotonApp::new();
        let path = PathBuf::from("tex.dds");
        app.images = vec![path.clone()];
        app.target_path = Some(path.clone());
        app.displayed_image = Some(fake_image(1, 1, false));
        let (tx, rx) = std::sync::mpsc::channel::<SidebarRequest>();
        app.thumb_sender = Some(tx);

        app.card_clicked(&SubImageCard {
            kind: SubImageKind::Mip,
            index: 3,
            caption: String::new(),
            size: (0, 0),
        });
        assert_eq!(app.current_mip, 3);
        assert_eq!(app.display_request, Some((SubImageKind::Mip, 3)));
        match rx.try_recv() {
            Ok(SidebarRequest::DisplayMip { mip, .. }) => assert_eq!(mip, 3),
            _ => panic!("expected a DisplayMip request"),
        }

        // A repeat click on the same mip does not re-request.
        app.card_clicked(&SubImageCard {
            kind: SubImageKind::Mip,
            index: 3,
            caption: String::new(),
            size: (0, 0),
        });
        assert!(rx.try_recv().is_err());

        // Mip 0 restores through the normal load path and clears the view.
        app.texture_cache
            .put(path.clone(), Arc::new(crate::render::RenderImage {
                width: 16,
                height: 16,
                is_cubemap: false,
                color_space: crate::image_loader::ColorSpace::Srgb,
                hdr: false,
                has_profile: false,
                icc_lut: None,
                frames: vec![Arc::new(crate::render::RenderFrame {
                    layers: vec![crate::render::Layer { tiles: Vec::new() }],
                    delay: None,
                })],
                animation: None,
                window_start: 0,
            }));
        app.card_clicked(&SubImageCard {
            kind: SubImageKind::Mip,
            index: 0,
            caption: String::new(),
            size: (0, 0),
        });
        assert_eq!(app.current_mip, 0);
        assert!(app.display_request.is_none());
        assert!(app.displayed_image.is_some(), "the cached mip-0 shows");
    }

    #[test]
    fn page_card_click_decodes_the_page() {
        let mut app = PhotonApp::new();
        app.target_path = Some(PathBuf::from("icon.ico"));
        let (tx, rx) = std::sync::mpsc::channel::<SidebarRequest>();
        app.thumb_sender = Some(tx);
        app.card_clicked(&SubImageCard {
            kind: SubImageKind::Page,
            index: 1,
            caption: String::new(),
            size: (0, 0),
        });
        assert_eq!(app.current_page, Some(1));
        match rx.try_recv() {
            Ok(SidebarRequest::DisplayPage { page, .. }) => assert_eq!(page, 1),
            _ => panic!("expected a DisplayPage request"),
        }
    }

    #[test]
    fn page_cards_highlight_the_best_entry_before_any_click() {
        let mut app = PhotonApp::new();
        let path = PathBuf::from("icon.ico");
        app.target_path = Some(path.clone());
        app.subimage_info = Some((
            path,
            SubimageInfo {
                mips: None,
                pages: vec![
                    ico::IcoEntry { width: 16, height: 16, bpp: 32, length: 1, offset: 1 },
                    ico::IcoEntry { width: 32, height: 32, bpp: 32, length: 1, offset: 1 },
                    ico::IcoEntry { width: 256, height: 256, bpp: 32, length: 1, offset: 1 },
                ],
            },
        ));
        let selected = |app: &PhotonApp, index: usize| {
            app.card_selected(&SubImageCard {
                kind: SubImageKind::Page,
                index,
                caption: String::new(),
            size: (0, 0),
            })
        };
        assert!(selected(&app, 2), "the decoder's best entry is highlighted");
        assert!(!selected(&app, 0));
        app.current_page = Some(1);
        assert!(selected(&app, 1), "a clicked page is highlighted");
        assert!(!selected(&app, 2));
    }

    #[test]
    fn streaming_animations_grow_their_frame_cards_with_the_frontier() {
        let mut app = animation_app();
        // animation_total unknown; the decode frontier has reached frame 3.
        app.animation_requested_through = 3;
        app.animation_frame_frontier = 3;
        let cards = app.subimage_cards();
        assert_eq!(cards.len(), 4, "frames 0..=3 have cards");
        assert_eq!(cards[3].kind, SubImageKind::Frame);

        // Once the end is known, the list is the true total.
        app.animation_total = Some(9);
        assert_eq!(app.subimage_cards().len(), 9);
    }

    /// A seek rewinds the lookahead (and drops cached frames behind it); the
    /// card list must follow the monotonic frontier, never the rewind.
    #[test]
    fn seeking_does_not_truncate_the_frame_card_list() {
        let mut app = animation_app();
        let (tx, _rx) = std::sync::mpsc::channel::<crate::app::WorkerMessage>();
        app.animation_sender = Some(tx);
        app.animation_frame_frontier = 5;
        app.animation_requested_through = 5;
        assert_eq!(app.subimage_cards().len(), 6);

        // Seek to frame 2: the sequential decoder restarts behind the old
        // frontier and `animation_requested_through` follows it.
        app.request_animation_frame(2, false, true);
        assert_eq!(app.animation_requested_through, 2);
        assert_eq!(
            app.subimage_cards().len(),
            6,
            "a seek must not shrink the card list"
        );

        // Later requests grow the frontier (and the list) again.
        app.request_animation_frame(9, false, false);
        assert_eq!(app.animation_frame_frontier, 9);
        assert_eq!(app.subimage_cards().len(), 10);
    }

    #[test]
    fn thumbnails_track_pending_state_without_duplicates() {
        let mut app = PhotonApp::new();
        let (tx, _rx) = std::sync::mpsc::channel::<SidebarRequest>();
        app.thumb_sender = Some(tx);
        let key = ThumbKey {
            path: PathBuf::from("a.gif"),
            kind: SubImageKind::Frame,
            index: 0,
            layer: 0,
        };
        app.request_thumbnail(key.clone(), 100, 100);
        assert!(matches!(app.thumb_state(&key), Some(ThumbState::Pending)));
        assert!(app.thumb_in_flight.contains(&key));

        // A second request for the same card is a no-op.
        app.request_thumbnail(key.clone(), 100, 100);
        assert_eq!(app.thumb_in_flight.len(), 1);
    }

    #[test]
    fn layer_cards_follow_the_displayed_layer() {
        let mut app = PhotonApp::new();
        app.displayed_image = Some(fake_image(1, 6, false));
        app.current_layer = 3;
        assert!(app.card_selected(&SubImageCard {
            kind: SubImageKind::Layer,
            index: 3,
            caption: String::new(),
            size: (0, 0),
        }));
        assert!(!app.card_selected(&SubImageCard {
            kind: SubImageKind::Layer,
            index: 0,
            caption: String::new(),
            size: (0, 0),
        }));
    }
}
