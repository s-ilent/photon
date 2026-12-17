use crate::app::{
    DirWatchMessage, LoadRequest, LoadResult, PhotonApp, Priority, SortMode, StatusOverlay,
    WorkerMessage, ZoomReset,
};
use crate::dir_walker;
use eframe::egui;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::time::Instant;

impl PhotonApp {
    /// Insert into the texture cache. A playing animation's frames live only
    /// in the display state; the one exception is a preloaded first frame
    /// (`incomplete`), which makes the next/previous animation open instantly
    /// without decoding anything else in the folder.
    fn insert_cached_image(&mut self, path: PathBuf, image: Arc<crate::render::RenderImage>) {
        if !image.is_animation() || image.animation_incomplete() {
            self.texture_cache.put(path, image);
        }
    }

    /// Cancel any in-flight animation stream by invalidating its request id.
    pub(crate) fn cancel_streams(&mut self) {
        self.latest_req_id
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.animation_in_flight.clear();
        self.animation_requested_through = 0;
        self.animation_frame_frontier = 0;
        self.animation_ready.clear();
        self.animation_generation = self.animation_generation.wrapping_add(1);
        self.animation_pending_seek = None;
        self.animation_pending_wrap = false;
    }

    /// Ask the animation worker for one frame. `wrap` marks a loop restart
    /// (the loop count advances on arrival); `seek` makes the playhead jump
    /// to `target`. A seek starts a new generation, so frames still queued
    /// for the old position are skipped by the worker instead of decoded.
    pub(crate) fn request_animation_frame(&mut self, target: usize, wrap: bool, seek: bool) {
        let Some(path) = self.target_path.clone() else {
            return;
        };
        if seek {
            self.animation_generation = self.animation_generation.wrapping_add(1);
            self.animation_in_flight.clear();
            self.animation_ready.clear();
            self.animation_requested_through = target.saturating_sub(1);
            self.animation_pending_seek = Some(target);
            self.animation_pending_wrap = wrap;
        }
        let Some(sender) = &self.animation_sender else {
            return;
        };
        let _ = sender.send(WorkerMessage::AnimationFetch {
            path,
            request_id: self.latest_req_id.load(Ordering::SeqCst),
            target,
            generation: self.animation_generation,
        });
        self.animation_in_flight.push_back((target, Instant::now()));
        self.animation_requested_through = self.animation_requested_through.max(target);
        // Monotonic per target (reset in cancel_streams, not on a seek or
        // loop restart): the sidebar's card list grows with it and never
        // shrinks when a seek drops cached frames.
        self.animation_frame_frontier = self.animation_frame_frontier.max(target);
    }

    /// Keep up to `lookahead` frames requested ahead of the playhead, so the
    /// worker decodes continuously instead of idling between frames.
    pub(crate) fn top_up_animation_requests(&mut self, lookahead: usize) {
        let Some(path) = self.target_path.clone() else {
            return;
        };
        let total = self.animation_total;
        while self.animation_in_flight.len() < lookahead {
            let next = self.animation_requested_through + 1;
            if total.is_some_and(|total| next >= total) {
                break;
            }
            let Some(sender) = &self.animation_sender else {
                return;
            };
            let _ = sender.send(WorkerMessage::AnimationFetch {
                path: path.clone(),
                request_id: self.latest_req_id.load(Ordering::SeqCst),
                target: next,
                generation: self.animation_generation,
            });
            self.animation_in_flight.push_back((next, Instant::now()));
            self.animation_requested_through = next;
        }
    }

    /// Buffer one decoded animation frame. A sequential successor queues
    /// until its deadline; a seek target displays at once; anything else is
    /// stale and dropped.
    pub(crate) fn apply_animation_frame(
        &mut self,
        path: &Path,
        request_id: u64,
        index: usize,
        image: Arc<crate::render::RenderImage>,
        rgba: Option<Vec<Vec<Vec<u8>>>>,
        total: Option<usize>,
    ) -> bool {
        if request_id != self.latest_req_id.load(Ordering::SeqCst) {
            return false;
        }
        if self.target_path.as_deref() != Some(path) {
            return false;
        }

        // Latency sample feeding the animation lookahead's EWMA.
        if let Some(position) = self
            .animation_in_flight
            .iter()
            .position(|(sent_index, _)| *sent_index == index)
        {
            let (_, sent) = self
                .animation_in_flight
                .remove(position)
                .expect("just found");
            let sample = sent.elapsed();
            self.animation_decode_ewma = Some(match self.animation_decode_ewma {
                Some(previous) => previous.mul_f64(0.75) + sample.mul_f64(0.25),
                None => sample,
            });
        }
        if let Some(total) = total {
            self.animation_total = Some(total);
        }

        let seek = self.animation_pending_seek;
        let want_wrap = self.animation_pending_wrap;
        let was_playing = self.animation_playing;

        if seek == Some(index) {
            self.animation_pending_seek = None;
            self.animation_pending_wrap = false;
            self.animation_ready.clear();
            self.displayed_image = Some(image);
            self.active_rgba = rgba;
            self.current_frame = index;
            if want_wrap && index == 0 {
                self.animation_loops_done += 1;
            }
            if was_playing {
                self.animation_frame_started = Some(Instant::now());
            }
            return true;
        }

        let expected = self
            .animation_ready
            .back()
            .map_or(self.current_frame + 1, |frame| frame.index + 1);
        if was_playing && index == expected {
            self.animation_ready
                .push_back(crate::app::AnimationReadyFrame { index, image, rgba });
        }
        true
    }

    pub(crate) fn init_worker(&mut self) {
        if self.request_sender.is_some() {
            return;
        }
        let device = self.device.clone().expect("wgpu device not initialized");
        let queue = self.queue.clone().expect("wgpu queue not initialized");
        let renderer = self
            .image_renderer
            .clone()
            .expect("image renderer not initialized");
        let tile_layout = renderer.tile_layout.clone();

        let (req_tx, req_rx) = mpsc::channel::<WorkerMessage>();
        let (anim_tx, anim_rx) = mpsc::channel::<WorkerMessage>();
        let (res_tx, res_rx) = mpsc::sync_channel(5);

        self.request_sender = Some(req_tx.clone());
        self.animation_sender = Some(anim_tx);
        self.load_receiver = Some(res_rx);
        let latest_req_id = self.latest_req_id.clone();
        let max_dim_limit = device.limits().max_texture_dimension_2d;

        // Animation decode worker: owns the one decoder session. Separate
        // from the image loader so playback decodes never queue behind (or
        // evict) directory loads, and vice versa.
        {
            let device = device.clone();
            let queue = queue.clone();
            let tile_layout = tile_layout.clone();
            let res_tx = res_tx.clone();
            let loader_tx = req_tx.clone();
            let latest_req_id = latest_req_id.clone();
            std::thread::spawn(move || {
                let mut icc_cache = crate::app::icc::IccCache::default();
                let mut session: Option<AnimationSession> = None;
                while let Ok(msg) = anim_rx.recv() {
                    let WorkerMessage::AnimationFetch {
                        path,
                        request_id,
                        target,
                        generation,
                    } = msg
                    else {
                        continue;
                    };
                    let alive = session
                        .as_ref()
                        .is_some_and(|s| s.path == path && s.request_id == request_id);
                    if let Some(session) = session.as_mut()
                        && alive
                    {
                        // A seek made an older request pointless: skip it
                        // instead of decoding to a position nobody wants.
                        if generation < session.generation {
                            continue;
                        }
                        session.generation = generation;
                    }
                    if !alive {
                        session = None;
                        let opened = open_animation_session(
                            &mut session,
                            &path,
                            request_id,
                            generation,
                            &device,
                            &queue,
                            &tile_layout,
                            max_dim_limit,
                            &mut icc_cache,
                            &res_tx,
                            &loader_tx,
                            latest_req_id.clone(),
                        );
                        if !opened {
                            continue;
                        }
                    }
                    if let Some(session) = session.as_mut() {
                        session.fetch_frame(target, &res_tx);
                    }
                }
            });
        }

        std::thread::spawn(move || {
            let mut pending_requests: VecDeque<WorkerMessage> = VecDeque::new();
            // Profile LUTs repeat across a folder's preloads; keyed by the raw
            // ICC block so a re-encoded file with the same profile hits.
            let mut icc_cache = crate::app::icc::IccCache::default();

            loop {
                if pending_requests.is_empty() {
                    match req_rx.recv() {
                        Ok(msg) => pending_requests.push_back(msg),
                        Err(_) => break,
                    }
                }

                while let Ok(msg) = req_rx.try_recv() {
                    pending_requests.push_back(msg);
                }

                let current_target_id = latest_req_id.load(Ordering::SeqCst);
                pending_requests.retain(|msg| {
                    match msg {
                        WorkerMessage::Load(r) => {
                            // Drop any Active request that isn't the current target
                            if r.priority == Priority::Active {
                                r.request_id == current_target_id
                            } else {
                                true
                            }
                        }
                        WorkerMessage::Paste { .. } => true, // Paste is always active
                        WorkerMessage::AnimationFetch { .. } => true, // never routed here, kept for exhaustiveness
                    }
                });

                let msg_to_process = pick_message(&mut pending_requests);

                let start_total = Instant::now();

                let (mut decoded, path_for_tx, rgba_for_res, is_active_load) = match msg_to_process
                {
                    Some(WorkerMessage::Load(ref req)) => {
                        let opts = crate::image_loader::DecodeOptions {
                            // Compressed DDS uploads straight to VRAM when the
                            // device supports BC textures; otherwise (and for
                            // every other format) it CPU-decodes to RGBA8.
                            allow_bc: device
                                .features()
                                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
                            max_dim: max_dim_limit,
                            // The loader never decodes a frame list: an
                            // animation is a first frame here (preload) or
                            // the animation worker's job (active).
                            animation: crate::image_loader::AnimationMode::FirstFrameOnly,
                        };
                        match crate::image_loader::load_image_for_viewer(&req.path, opts) {
                            Ok(mut decoded) => {
                                let active = req.priority == Priority::Active;
                                decoded.icc_lut = icc_cache.lut_for_file(
                                    &req.path,
                                    decoded.format,
                                    decoded.color_space,
                                );
                                log::debug!(
                                    "decoded {:?}: format {:?}, colour space {:?}, ICC: {}",
                                    req.path.file_name(),
                                    decoded.format,
                                    decoded.color_space,
                                    decoded.icc_lut.is_some()
                                );
                                (decoded, Some(req.path.clone()), None, active)
                            }
                            Err(e) => {
                                // Surface the error to the main thread instead of swallowing it.
                                // The typed `DecodeError` classifies itself: decode-time
                                // failures (bad/malformed pixel data) select the
                                // UnsupportedFormat overlay; open and format-guess
                                // failures fall back to the general Error overlay.
                                let is_format_error = e.is_unsupported_format();
                                log::warn!("Failed to load image {:?}: {}", req.path, e);
                                let _ = res_tx.send(LoadResult::Failed {
                                    path: Some(req.path.clone()),
                                    is_format_error,
                                    message: e.to_string(),
                                });
                                continue;
                            }
                        }
                    }
                    Some(WorkerMessage::AnimationFetch { .. }) => {
                        // Fetches are the animation worker's queue.
                        continue;
                    }
                    Some(WorkerMessage::Paste {
                        rgba,
                        width,
                        height,
                    }) => (
                        crate::image_loader::DecodedImage {
                            frames: vec![crate::image_loader::Frame {
                                layers: vec![rgba.clone()],
                                delay: None,
                            }],
                            width,
                            height,
                            is_cubemap: false,
                            // Clipboard images arrive as 8-bit sRGB bytes.
                            format: crate::image_loader::DecodedFormat::Rgba8,
                            color_space: crate::image_loader::ColorSpace::Srgb,
                            icc_lut: None,
                            animation: None,
                        },
                        None,
                        Some(vec![vec![rgba]]),
                        true,
                    ),
                    None => continue,
                };

                let (width, height) = (decoded.width, decoded.height);
                let is_cubemap = decoded.is_cubemap;

                // Images larger than the GPU's per-texture limit are chunked
                // into tiles here and reassembled by the render pass, so the
                // old oversized rejection only needs to cover zero extents.
                let max_dim = max_dim_limit;
                if width == 0 || height == 0 {
                    let reason = format!("Image has zero extent ({}x{})", width, height);
                    log::warn!("Failed to load image {:?}: {}", path_for_tx, reason);
                    let _ = res_tx.send(LoadResult::Failed {
                        path: path_for_tx,
                        is_format_error: false,
                        message: reason,
                    });
                    continue;
                }

                // Build the GPU-resident image: every layer, chunked, with
                // bind groups and vertex quads. Active/Paste results hand the
                // decoded bytes back too so copy/save can reuse them — but only
                // for RGBA8 layers: a compressed layer has no decoded pixels, so
                // copy/save/edit re-decode from disk via the `current_rgba` fallback.
                let upload_start = Instant::now();
                let render_ctx = crate::render::RenderContext {
                    device: &device,
                    queue: &queue,
                    tile_layout: &tile_layout,
                    max_dim,
                };
                let image = Arc::new(crate::render::build_render_image(
                    &render_ctx,
                    &decoded.frames,
                    crate::render::RenderImageSpec {
                        width,
                        height,
                        is_cubemap,
                        format: decoded.format,
                        color_space: decoded.color_space,
                        icc_lut: decoded.icc_lut.take(),
                        animation: decoded.animation,
                    },
                ));
                let _upload_time = upload_start.elapsed();

                let is_rgba8 = decoded.format == crate::image_loader::DecodedFormat::Rgba8;
                // Move the decoded bytes into the result (no copy): the render
                // image was built from a borrow above.
                let rgba_for_res = rgba_for_res.or_else(|| {
                    (is_active_load && is_rgba8).then(|| {
                        decoded
                            .frames
                            .into_iter()
                            .map(|frame| frame.layers)
                            .collect()
                    })
                });

                if let Some(ref path) = path_for_tx {
                    log::info!(
                        "Worker loaded: {:?} | {} frame(s), {} layer(s), {} tile(s) | ICC LUT: {} B | Total: {:?}",
                        path.file_name(),
                        image.frame_count(),
                        image.frames.iter().map(|f| f.layers.len()).sum::<usize>(),
                        image
                            .frames
                            .iter()
                            .flat_map(|f| &f.layers)
                            .map(|l| l.tiles.len())
                            .sum::<usize>(),
                        image.icc_lut.as_ref().map_or(0, Vec::len),
                        start_total.elapsed()
                    );
                } else {
                    log::info!(
                        "Worker created pasted texture | Total: {:?}",
                        start_total.elapsed()
                    );
                }

                // This will block if res_rx is full (sync_channel(5))
                let _ = res_tx.send(LoadResult::Loaded {
                    path: path_for_tx,
                    image,
                    rgba: rgba_for_res,
                });
            }
        });
    }

    pub(crate) fn load_image(&mut self, path: PathBuf, priority: Priority) {
        let req_id = if priority == Priority::Active {
            self.target_path = Some(path.clone());
            let id = self.latest_req_id.fetch_add(1, Ordering::SeqCst) + 1;
            self.latest_req_id.store(id, Ordering::SeqCst);
            id
        } else {
            0
        };

        // Active animation loads belong to the animation worker: it decodes
        // frame 0 and then only what playback asks for. Everything else
        // (stills, pastes, and animation preloads — first frame only) goes
        // to the image loader.
        if priority == Priority::Active && animation_path(&path) {
            self.animation_generation = self.animation_generation.wrapping_add(1);
            self.animation_in_flight.clear();
            self.animation_ready.clear();
            self.animation_requested_through = 0;
            if let Some(sender) = &self.animation_sender {
                let _ = sender.send(WorkerMessage::AnimationFetch {
                    path: path.clone(),
                    request_id: req_id,
                    target: 0,
                    generation: self.animation_generation,
                });
                self.animation_in_flight.push_back((0, Instant::now()));
            }
            return;
        }

        if let Some(sender) = &self.request_sender {
            let _ = sender.send(WorkerMessage::Load(LoadRequest {
                path,
                priority,
                request_id: req_id,
            }));
        }
    }

    pub(crate) fn request_current(&mut self) {
        if self.images.is_empty() {
            return;
        }

        self.error_overlay = None;

        let path = self.images[self.current_index].clone();

        // Drop the previous image's decoded bytes when the target changes;
        // refreshed when the new target's Active load completes. Its edit
        // history goes with it. The sidebar recentres on a target change too —
        // a same-target reload (directory refresh) must not yank the list.
        let target_changed = self.target_path.as_ref() != Some(&path);
        if target_changed {
            // Stop any in-flight animation stream for the previous image.
            self.cancel_streams();
            self.active_rgba = None;
            self.clear_edit_history();
            self.reset_animation();
            self.reset_texture_sidebar();
        }

        if let Some(cached) = self.texture_cache.get(&path).cloned() {
            // Compare against the *previous* image's dimensions before they
            // are replaced below: zoom resets only when the new image is a
            // different size (per the configured ZoomReset behavior).
            let (w, h) = cached.dims();
            let dimensions_changed = self.image_dimensions != Some((w, h));
            let color_space = cached.color_space;
            let hdr = cached.hdr;
            self.displayed_image = Some(cached.clone());
            self.current_color_space = Some(color_space);
            self.current_hdr = hdr;
            self.pending_window_fit = true;
            // A partial window can start away from frame 0; show its first
            // resident frame until the fresh active load replaces it.
            self.current_frame = cached.window_start;
            self.current_layer = 0;
            self.layers_are_cubemap = self
                .displayed_image
                .as_ref()
                .is_some_and(|image| image.is_cubemap);
            self.image_dimensions = Some((w, h));
            self.target_path = Some(path.clone());
            self.is_loading = false;
            self.is_pasted = false;

            // A cached animation is only ever its first frame (a preload):
            // show it instantly and start the active animation load, which
            // runs on the animation worker. A JPEG XL preload is cached as a
            // still because the still decoder only reads frame 0, so it needs
            // the same upgrade even though its cached info says otherwise.
            let animated_jxl =
                crate::image_loader::is_jxl(&path) && crate::image_loader::jxl_has_animation(&path);
            if cached.animation_incomplete() || animated_jxl {
                self.animation_upgrade = true;
                self.animation_playing = false;
                self.animation_frame_started = None;
                self.load_image(path.clone(), Priority::Active);
            } else {
                self.start_animation_if_enabled();
            }

            let reset = match self.settings.zoom_reset {
                ZoomReset::Always => true,
                ZoomReset::DimensionChange => dimensions_changed,
                ZoomReset::Never => false,
            };
            if reset {
                // Locked magnification overrides the reset (Roadmap §3).
                self.zoom = self.zoom_lock.apply(1.0);
                self.pan = egui::Vec2::ZERO;
                self.selection_image_rect = None;
                self.selection_start = None;

                if self.settings.scale_to_fit {
                    self.needs_fit = true;
                }
            }
        } else {
            self.target_path = Some(path.clone());
            self.is_loading = true;
            self.load_image(path, Priority::Active);
        }

        // Stamp the displayed file's mtime for the directory watcher's
        // changed-on-disk check.
        self.current_mtime = self
            .target_path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());

        if target_changed {
            self.scroll_to_target = true;
        }

        if self.images.len() > 1 {
            let next_idx = (self.current_index + 1) % self.images.len();
            let prev_idx = if self.current_index == 0 {
                self.images.len() - 1
            } else {
                self.current_index - 1
            };

            let next_path = self.images[next_idx].clone();
            if !self.texture_cache.contains(&next_path) {
                self.load_image(next_path, Priority::Preload);
            }

            let prev_path = self.images[prev_idx].clone();
            if !self.texture_cache.contains(&prev_path) {
                self.load_image(prev_path, Priority::Preload);
            }
        }
    }

    pub(crate) fn check_load_complete(&mut self, ctx: &egui::Context) {
        // Take the receiver so the loop can call `&mut self` methods (cache
        // insert, animation start) without a field-borrow conflict.
        let Some(receiver) = self.load_receiver.take() else {
            return;
        };
        while let Ok(result) = receiver.try_recv() {
            match result {
                LoadResult::Loaded { path, image, rgba } => {
                    let is_active = if let Some(ref p) = path {
                        self.target_path.as_ref() == Some(p)
                    } else {
                        self.is_pasted
                    };
                    // Animation frames are decoded on demand and never
                    // cached; a stale one is dropped outright.
                    if !is_active && image.is_animation() {
                        log::debug!("Dropping stale animation frame for {:?}", path);
                        continue;
                    }

                    // No manual GPU frees: cached and displayed images are
                    // Arcs; wgpu frees the resources when the last
                    // reference (including in-flight frames) drops.
                    let effective_path =
                        path.clone().unwrap_or_else(|| PathBuf::from("__pasted__"));
                    self.insert_cached_image(effective_path, image.clone());

                    if is_active {
                        let (width, height) = image.dims();
                        let dimensions_changed = self.image_dimensions != Some((width, height));
                        let is_cubemap = image.is_cubemap;
                        let color_space = image.color_space;
                        let hdr = image.hdr;
                        let animation_total = image.animation.and_then(|a| a.total_frames);
                        self.displayed_image = Some(image);
                        self.current_color_space = Some(color_space);
                        self.current_hdr = hdr;
                        self.pending_window_fit = true;
                        self.current_frame = 0;
                        self.current_layer = 0;
                        self.current_mip = 0;
                        self.current_page = None;
                        self.layers_are_cubemap = is_cubemap;
                        self.image_dimensions = Some((width, height));
                        self.is_loading = false;
                        self.error_overlay = None;
                        // Fresh pipeline for this animation. The frame-0
                        // response is also the first decode-latency sample.
                        if let Some(position) = self
                            .animation_in_flight
                            .iter()
                            .position(|(index, _)| *index == 0)
                        {
                            let (_, sent) =
                                self.animation_in_flight.remove(position).expect("found");
                            let sample = sent.elapsed();
                            self.animation_decode_ewma = Some(match self.animation_decode_ewma {
                                Some(previous) => previous.mul_f64(0.75) + sample.mul_f64(0.25),
                                None => sample,
                            });
                        }
                        self.animation_loops_done = 0;
                        self.animation_in_flight.clear();
                        self.animation_ready.clear();
                        self.animation_requested_through = 0;
                        self.animation_pending_seek = None;
                        self.animation_pending_wrap = false;
                        self.animation_upgrade = false;
                        self.animation_total = animation_total;

                        let reset = match self.settings.zoom_reset {
                            ZoomReset::Always => true,
                            ZoomReset::DimensionChange => dimensions_changed,
                            ZoomReset::Never => false,
                        };
                        if reset {
                            self.zoom = 1.0;
                            self.pan = egui::Vec2::ZERO;
                            self.selection_image_rect = None;
                            self.selection_start = None;

                            if self.settings.scale_to_fit {
                                self.needs_fit = true;
                            }
                        }

                        if path.is_none() {
                            self.pasted_rgba = rgba
                                .and_then(|mut frames| frames.pop())
                                .and_then(|mut layers| layers.pop());
                        } else {
                            self.pasted_rgba = None;
                            self.active_rgba = rgba;
                        }

                        if self.settings.scale_to_fit {
                            self.needs_fit = true;
                        }
                        self.start_animation_if_enabled();
                    }
                    // Non-target results (neighbor preloads, stale
                    // actives) are cached above but never displayed.
                    // While loading, the previous image stays visible
                    // under the spinner until the target arrives.

                    ctx.request_repaint();
                }
                LoadResult::AnimationFrame {
                    path,
                    request_id,
                    index,
                    image,
                    rgba,
                    total,
                } => {
                    if self.apply_animation_frame(&path, request_id, index, image, rgba, total) {
                        ctx.request_repaint();
                    } else {
                        log::debug!("Dropped stale animation frame for {:?}", path);
                    }
                }
                LoadResult::AnimationEnd {
                    path,
                    request_id,
                    total,
                } => {
                    if request_id == self.latest_req_id.load(Ordering::SeqCst)
                        && self.target_path.as_deref() == Some(path.as_path())
                    {
                        self.animation_total = Some(total);
                        self.animation_in_flight.clear();
                        ctx.request_repaint();
                    }
                }
                LoadResult::Failed {
                    path,
                    is_format_error,
                    message,
                } => {
                    // Only react if the failure is for the currently displayed target,
                    // not a stale preload for a previously-current image.
                    let is_active = if let Some(p) = &path {
                        self.target_path.as_ref() == Some(p)
                    } else {
                        self.is_pasted
                    };

                    if is_active {
                        self.is_loading = false;
                        let filename = path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        self.error_overlay = Some(if is_format_error {
                            StatusOverlay::UnsupportedFormat(filename)
                        } else {
                            StatusOverlay::Error(message)
                        });
                        ctx.request_repaint();
                    } else {
                        log::debug!("Stale preload failed for {:?}: {}", path, message);
                    }
                }
            }
        }
        self.load_receiver = Some(receiver);
    }

    pub(crate) fn load_directory(&mut self, path: &Path) {
        // Clear any stale error from the previous folder before starting anew.
        self.error_overlay = None;
        self.folder_emptied = false;

        // Drop all cached and displayed images; wgpu frees the GPU resources
        // when the last reference (including in-flight frames) is gone.
        self.cancel_streams();
        self.texture_cache.clear();
        self.displayed_image = None;
        self.reset_animation();

        let (tx, rx) = mpsc::channel();
        self.dir_load_receiver = Some(rx);
        self.is_loading_dir = true;
        self.images.clear();
        self.current_index = 0;
        self.is_pasted = false;

        let path_buf = path.to_path_buf();
        std::thread::spawn(move || {
            let walker = dir_walker::DirWalker::new(&path_buf);
            let mut files = walker.map(|w| w.files).unwrap_or_default();
            files.sort();
            let _ = tx.send(files);
        });

        // Remember the open folder for the opt-in watcher. `load_directory`
        // also accepts a file (the CLI single-path launch), where the folder
        // is its parent. `watched_dir` is kept while watching is off so
        // enabling it in Preferences starts watching the folder already open.
        self.stop_dir_watch();
        let watch_dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
        };
        if self.settings.watch_folder {
            self.start_dir_watch(&watch_dir);
        }
        self.watched_dir = Some(watch_dir);
    }

    /// Start the filesystem watcher for `path`: re-walk on debounced changes
    /// and send fresh listings. Dropping `dir_watch_stop` stops the thread; the
    /// Debouncer lives in the thread, so its drop unregisters the watch.
    fn start_dir_watch(&mut self, path: &Path) {
        let (watch_tx, watch_rx) = mpsc::channel::<DirWatchMessage>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        self.dir_watch_stop = Some(stop_tx);
        self.dir_watch_receiver = Some(watch_rx);

        let watch_dir = path.to_path_buf();
        std::thread::spawn(move || {
            let (event_tx, event_rx) = mpsc::channel();
            let mut debouncer = match notify_debouncer_full::new_debouncer(
                std::time::Duration::from_millis(500),
                None,
                move |result| {
                    let _ = event_tx.send(result);
                },
            ) {
                Ok(d) => d,
                Err(e) => {
                    log::warn!("Failed to create watcher for {:?}: {}", watch_dir, e);
                    return;
                }
            };
            if let Err(e) = debouncer.watch(
                &watch_dir,
                notify_debouncer_full::notify::RecursiveMode::NonRecursive,
            ) {
                log::warn!("Failed to watch {:?}: {}", watch_dir, e);
                return;
            }

            loop {
                match stop_rx.try_recv() {
                    Ok(()) | Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
                // A deleted or renamed watched directory yields no walkable
                // listing, and the debounced re-walk cannot tell that from an
                // empty folder — stat the path every pass (≤ 250 ms). Once
                // gone, report and stop: the watch is dead, so a folder
                // recreated at the same path stays unseen until the user
                // opens a folder again.
                if !watch_dir.is_dir() {
                    let _ = watch_tx.send(DirWatchMessage::Gone(watch_dir));
                    break;
                }
                match event_rx.recv_timeout(std::time::Duration::from_millis(250)) {
                    Ok(Ok(_events)) => {
                        let files = dir_walker::DirWalker::new(&watch_dir)
                            .map(|w| w.files)
                            .unwrap_or_default();
                        if watch_tx
                            .send(DirWatchMessage::Listing(files))
                            .is_err()
                        {
                            break;
                        }
                    }
                    Ok(Err(errors)) => {
                        log::warn!("Watch errors on {:?}: {:?}", watch_dir, errors)
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
    }

    /// Drop the watcher channels; the thread exits at its next 250 ms pass.
    fn stop_dir_watch(&mut self) {
        self.dir_watch_receiver = None;
        self.dir_watch_stop = None;
    }

    /// Follow `settings.watch_folder` live: enabling it starts watching the
    /// open folder, disabling it stops the watcher thread. `watched_dir` is
    /// kept across the off state so the same folder resumes on opt-in.
    pub(crate) fn sync_dir_watch(&mut self) {
        let Some(dir) = self.watched_dir.clone() else {
            return;
        };
        let watching = self.dir_watch_receiver.is_some() || self.dir_watch_stop.is_some();
        if self.settings.watch_folder && !watching {
            self.start_dir_watch(&dir);
        } else if !self.settings.watch_folder && watching {
            self.stop_dir_watch();
        }
    }

    /// Open an explicit list of files as a temporary playlist, in argument
    /// order — no walker, no sort (Roadmap §10). A playlist is an explicit
    /// list, so directory watching does not apply.
    pub(crate) fn load_playlist(&mut self, files: Vec<PathBuf>) {
        self.error_overlay = None;

        // Drop all cached and displayed images; wgpu frees the GPU resources
        // when the last reference (including in-flight frames) is gone. Any
        // in-flight walk/watch of a previous directory goes with them.
        self.texture_cache.clear();
        self.displayed_image = None;
        self.reset_animation();
        self.dir_load_receiver = None;
        self.stop_dir_watch();
        self.watched_dir = None;

        if files.is_empty() {
            return;
        }
        self.images = files;
        self.current_index = 0;
        self.target_path = Some(self.images[0].clone());
        self.is_loading_dir = false;
        self.is_pasted = false;
        self.request_current();
    }

    pub(crate) fn check_dir_load_complete(&mut self) {
        if let Some(ref receiver) = self.dir_load_receiver
            && let Ok(files) = receiver.try_recv()
        {
            self.images = files;
            self.dir_load_receiver = None;
            self.is_loading_dir = false;

            if !self.images.is_empty() {
                self.error_overlay = None;
                self.sort_images(self.settings.sort_mode);

                let mut found = false;
                if let Some(target) = &self.target_path
                    && let Some(idx) = self.images.iter().position(|p| p == target)
                {
                    self.current_index = idx;
                    found = true;
                }
                if !found {
                    self.current_index = 0;
                }
                self.request_current();
            }
        }
    }

    /// Poll the directory watcher for a refreshed listing and apply it.
    /// Skipped while the initial directory walk is still in flight so its
    /// result can't be processed against a stale image list.
    pub(crate) fn check_dir_watch(&mut self) {
        if self.is_loading_dir {
            return;
        }
        let message = match self
            .dir_watch_receiver
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            Some(message) => message,
            None => return,
        };
        match message {
            DirWatchMessage::Listing(files) => self.apply_dir_refresh(files),
            DirWatchMessage::Gone(dir) => self.apply_watch_dir_gone(dir),
        }
    }

    /// The watched directory vanished (deleted or renamed): the watcher
    /// thread has already stopped, so drop its channels (the stop sender
    /// going with them) and surface the state. The overlay follows the
    /// `error_overlay` semantics — navigation, paste and a folder load clear
    /// it — and a folder recreated at the same path stays gone-state until
    /// the user opens a folder again.
    fn apply_watch_dir_gone(&mut self, dir: PathBuf) {
        self.stop_dir_watch();
        self.watched_dir = None;
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| dir.to_string_lossy().to_string());
        log::warn!("Watched directory {:?} is gone; watching stopped", dir);
        self.error_overlay = Some(StatusOverlay::DirectoryGone(name));
    }

    /// Apply a watcher-produced directory listing while preserving the user's
    /// place: the displayed image stays selected (tracked by path through the
    /// re-sort) and is NOT reloaded unless its file actually changed on disk
    /// (mtime moved since it was displayed). If the displayed file vanished,
    /// land on the nearest remaining entry and load that.
    pub(crate) fn apply_dir_refresh(&mut self, new_files: Vec<PathBuf>) {
        // The debouncer can emit several batches for one user action; skip
        // no-op refreshes (the re-sort stats every file on date/size modes).
        if new_files == self.images {
            return;
        }
        log::debug!(
            "Directory refresh: {} images (was {})",
            new_files.len(),
            self.images.len()
        );
        if new_files.is_empty() {
            // The open folder emptied: nothing is left to display. Drop the
            // displayed state (and the now-stale cache) so the empty-state
            // overlay — with its Open Folder affordance — replaces the ghost
            // of the deleted image. The watcher stays live: re-added files
            // arrive as a normal refresh.
            self.images = Vec::new();
            self.cancel_streams();
            self.reset_animation();
            self.texture_cache.clear();
            self.displayed_image = None;
            self.image_dimensions = None;
            self.active_rgba = None;
            self.target_path = None;
            self.current_mtime = None;
            self.is_pasted = false;
            self.is_loading = false;
            self.current_index = 0;
            // The next empty-state overlay is the emptied-folder one: it
            // carries the Open folder… affordance.
            self.folder_emptied = true;
            return;
        }
        let current = self.images.get(self.current_index).cloned();
        self.images = new_files;
        // Park current_index on the displayed path so the sort below
        // preserves exactly that image's position.
        if let Some(cur) = &current
            && let Some(idx) = self.images.iter().position(|p| p == cur)
        {
            self.current_index = idx;
        }
        self.sort_images(self.settings.sort_mode);

        match current {
            Some(cur) if self.images.iter().any(|p| p == &cur) => {
                let mtime = std::fs::metadata(&cur).and_then(|m| m.modified()).ok();
                if mtime != self.current_mtime {
                    // The file changed on disk: drop its stale cache entry
                    // (freeing textures) and load it again. request_current
                    // re-issues the Active load and refreshes active_rgba.
                    self.texture_cache.pop(&cur);
                    self.request_current();
                }
                self.current_mtime = mtime;
            }
            _ => {
                if self.images.is_empty() {
                    self.current_index = 0;
                } else {
                    self.current_index = self.current_index.min(self.images.len() - 1);
                }
                self.request_current();
            }
        }
    }

    pub(crate) fn sort_images(&mut self, mode: SortMode) {
        if self.images.is_empty() {
            return;
        }

        let current_path = self.images.get(self.current_index).cloned();

        match mode {
            SortMode::Alphabetical => {
                self.images.sort_by(|a, b| {
                    let a_name = a
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    let b_name = b
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    a_name.cmp(&b_name)
                });
            }
            SortMode::AlphabeticalDesc => {
                self.images.sort_by(|a, b| {
                    let a_name = a
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    let b_name = b
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    b_name.cmp(&a_name)
                });
            }
            SortMode::DateModified => {
                self.images.sort_by(|a, b| {
                    let a_meta = std::fs::metadata(a).and_then(|m| m.modified()).ok();
                    let b_meta = std::fs::metadata(b).and_then(|m| m.modified()).ok();
                    b_meta.cmp(&a_meta)
                });
            }
            SortMode::DateModifiedOldest => {
                self.images.sort_by(|a, b| {
                    let a_meta = std::fs::metadata(a).and_then(|m| m.modified()).ok();
                    let b_meta = std::fs::metadata(b).and_then(|m| m.modified()).ok();
                    a_meta.cmp(&b_meta)
                });
            }
            SortMode::FileSize => {
                self.images.sort_by(|a, b| {
                    let a_size = std::fs::metadata(a).map(|m| m.len()).unwrap_or(0);
                    let b_size = std::fs::metadata(b).map(|m| m.len()).unwrap_or(0);
                    b_size.cmp(&a_size)
                });
            }
            SortMode::FileSizeSmallest => {
                self.images.sort_by(|a, b| {
                    let a_size = std::fs::metadata(a).map(|m| m.len()).unwrap_or(0);
                    let b_size = std::fs::metadata(b).map(|m| m.len()).unwrap_or(0);
                    a_size.cmp(&b_size)
                });
            }
        }

        if let Some(path) = current_path
            && let Some(idx) = self.images.iter().position(|p| p == &path)
        {
            self.current_index = idx;
        }
    }
}

/// Pick the next message to process. Active loads and pastes preempt
/// preloads and drop pending preloads (stale folder state). With only
/// preloads queued, take the front one: the worker loop must make progress or
/// the queue never empties and `recv` is never reached again.
fn pick_message(pending: &mut VecDeque<WorkerMessage>) -> Option<WorkerMessage> {
    let urgent = pending.iter().position(|msg| match msg {
        WorkerMessage::Load(request) => request.priority == Priority::Active,
        WorkerMessage::Paste { .. } => true,
        WorkerMessage::AnimationFetch { .. } => false,
    });
    if let Some(index) = urgent {
        let picked = pending.remove(index)?;
        pending.retain(
            |msg| !matches!(msg, WorkerMessage::Load(request) if request.priority == Priority::Preload),
        );
        return Some(picked);
    }
    // No urgent work: drain the front (a preload, or an unrouted message the
    // loop skips) so the pending queue empties and the loop blocks again.
    pending.pop_front()
}

/// One active animation decoder. It lives on the dedicated animation worker
/// and decodes strictly on demand: every request produces exactly one frame,
/// and nothing decoded is retained. A request behind the decode frontier
/// restarts the sequential decoder at frame 0.
struct AnimationSession {
    path: PathBuf,
    request_id: u64,
    /// Seek generation; requests from an older one are skipped.
    generation: u64,
    stream: crate::image_loader::AnimationStream,
    uploader: crate::render::FrameUploader,
    loop_count: crate::image_loader::LoopCount,
    icc_lut: Option<Vec<u8>>,
    format: crate::image_loader::DecodedFormat,
    color_space: crate::image_loader::ColorSpace,
    width: u32,
    height: u32,
    /// Absolute index of the next frame the stream will yield.
    next_index: usize,
    /// Known total once the decoder reached the end.
    total: Option<usize>,
    truncated: bool,
}

/// Record a stream end without clobbering a total measured by an earlier
/// pass: a re-opened decoder re-reads the same file and must end at the same
/// frame. `failed` marks a decode error (an unconditional truncation).
fn note_end(session: &mut AnimationSession, failed: bool) {
    if failed {
        session.truncated = true;
    } else {
        session.truncated |= session.stream.truncated;
    }
    if session.total.is_none() {
        session.total = Some(session.next_index);
    }
}

impl AnimationSession {
    /// Decode, upload and send exactly frame `target`. Frames before it are
    /// decoded and dropped (the codecs are sequential); a target behind the
    /// frontier restarts the decoder at frame 0.
    fn fetch_frame(&mut self, target: usize, res_tx: &mpsc::SyncSender<LoadResult>) {
        if target < self.next_index {
            let known_total = self.total;
            let known_truncated = self.truncated;
            self.stream = match crate::image_loader::open_animation(&self.path) {
                Some(stream) => stream,
                None => return,
            };
            self.stream.set_limited(false);
            self.next_index = 0;
            self.total = known_total;
            self.truncated = known_truncated;
        }

        // Decode-drop everything before the target.
        while self.next_index < target {
            match self.stream.next_frame() {
                Some(Ok(_)) => self.next_index += 1,
                Some(Err(e)) => {
                    log::warn!(
                        "Animation frame decode failed after {} frame(s): {}",
                        self.next_index,
                        e
                    );
                    note_end(self, true);
                    break;
                }
                None => {
                    note_end(self, false);
                    break;
                }
            }
        }

        if self.next_index > target {
            // The stream ended before the target: report the real total so
            // the playhead can clamp.
            let _ = res_tx.send(LoadResult::AnimationEnd {
                path: self.path.clone(),
                request_id: self.request_id,
                total: self.total.unwrap_or(self.next_index),
            });
            return;
        }

        match self.stream.next_frame() {
            Some(Ok(frame)) => {
                self.next_index += 1;
                let image_frame = crate::image_loader::Frame {
                    layers: vec![frame.rgba],
                    delay: Some(frame.delay),
                };
                let render = self.uploader.build_frame(&image_frame);
                let raw = image_frame
                    .layers
                    .into_iter()
                    .next()
                    .expect("animation frame has one layer");
                let image = Arc::new(crate::render::RenderImage {
                    width: self.width,
                    height: self.height,
                    is_cubemap: false,
                    color_space: self.color_space,
                    hdr: self.format == crate::image_loader::DecodedFormat::Float16,
                    has_profile: self.icc_lut.is_some(),
                    icc_lut: self.icc_lut.clone(),
                    frames: vec![render],
                    animation: Some(crate::image_loader::AnimationInfo {
                        loop_count: self.loop_count,
                        truncated: self.truncated,
                        incomplete: false,
                        streaming: self.total.is_none(),
                        total_frames: self.total,
                    }),
                    window_start: target,
                });
                let _ = res_tx.send(LoadResult::AnimationFrame {
                    path: self.path.clone(),
                    request_id: self.request_id,
                    index: target,
                    image,
                    rgba: (self.format == crate::image_loader::DecodedFormat::Rgba8)
                        .then(|| vec![vec![raw]]),
                    total: self.total,
                });
            }
            Some(Err(e)) => {
                log::warn!(
                    "Animation frame decode failed after {} frame(s): {}",
                    self.next_index,
                    e
                );
                note_end(self, true);
                let _ = res_tx.send(LoadResult::AnimationEnd {
                    path: self.path.clone(),
                    request_id: self.request_id,
                    total: self.total.unwrap_or(self.next_index),
                });
            }
            None => {
                note_end(self, false);
                let _ = res_tx.send(LoadResult::AnimationEnd {
                    path: self.path.clone(),
                    request_id: self.request_id,
                    total: self.total.unwrap_or(self.next_index),
                });
            }
        }
    }
}

/// Open the decoder session for an active animation and send frame 0.
/// Returns false when the file is not an animation this worker handles; the
/// caller then forwards the load to the image loader queue.
#[allow(clippy::too_many_arguments)]
fn open_animation_session(
    session: &mut Option<AnimationSession>,
    path: &Path,
    request_id: u64,
    generation: u64,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tile_layout: &wgpu::BindGroupLayout,
    max_dim: u32,
    icc_cache: &mut crate::app::icc::IccCache,
    res_tx: &mpsc::SyncSender<LoadResult>,
    loader_tx: &mpsc::Sender<WorkerMessage>,
    latest_req_id: Arc<std::sync::atomic::AtomicU64>,
) -> bool {
    if !animation_path(path) {
        return false;
    }

    let Some(mut stream) = crate::image_loader::open_animation(path) else {
        // A same-extension file without animation (plain PNG, still WebP):
        // decode it as an ordinary image on the loader queue.
        let _ = loader_tx.send(WorkerMessage::Load(LoadRequest {
            path: path.to_path_buf(),
            priority: Priority::Active,
            request_id: latest_req_id.load(std::sync::atomic::Ordering::SeqCst),
        }));
        return false;
    };
    // The session decodes on demand and retains nothing; the one-shot caps
    // would hard-stop long files mid-playback.
    stream.set_limited(false);
    let Some(first) = stream.next_frame() else {
        return false;
    };
    let first = match first {
        Ok(frame) => frame,
        Err(e) => {
            log::debug!("Animation decode failed for {:?}: {}", path, e);
            return false;
        }
    };
    let animated = stream.peek_more();
    let loop_count = stream.loop_count();
    let total_frames = stream.total_frames();
    let format = stream.format;
    let color_space = stream.color_space;
    let (width, height) = (first.width, first.height);
    if width == 0 || height == 0 {
        return false;
    }

    let icc_lut = if !crate::image_loader::is_jxl(path)
        && format == crate::image_loader::DecodedFormat::Rgba8
        && color_space == crate::image_loader::ColorSpace::Srgb
    {
        icc_cache.lut_for_file(path, format, color_space)
    } else {
        None
    };
    let render_ctx = crate::render::RenderContext {
        device,
        queue,
        tile_layout,
        max_dim,
    };
    let uploader =
        crate::render::FrameUploader::new(&render_ctx, width, height, format, icc_lut.as_deref());

    let image_frame = crate::image_loader::Frame {
        layers: vec![first.rgba],
        delay: animated.then_some(first.delay),
    };
    let render = uploader.build_frame(&image_frame);
    let first_raw = image_frame
        .layers
        .into_iter()
        .next()
        .expect("animation frame has one layer");

    if !animated {
        // A single-frame GIF is a still; send it directly.
        let image = Arc::new(crate::render::RenderImage {
            width,
            height,
            is_cubemap: false,
            color_space,
            hdr: format == crate::image_loader::DecodedFormat::Float16,
            has_profile: icc_lut.is_some(),
            icc_lut,
            frames: vec![render],
            animation: None,
            window_start: 0,
        });
        let _ = res_tx.send(LoadResult::Loaded {
            path: Some(path.to_path_buf()),
            image,
            rgba: (format == crate::image_loader::DecodedFormat::Rgba8)
                .then(|| vec![vec![first_raw]]),
        });
        return true;
    }

    let image = Arc::new(crate::render::RenderImage {
        width,
        height,
        is_cubemap: false,
        color_space,
        hdr: format == crate::image_loader::DecodedFormat::Float16,
        has_profile: icc_lut.is_some(),
        icc_lut: icc_lut.clone(),
        frames: vec![render],
        animation: Some(crate::image_loader::AnimationInfo {
            loop_count,
            truncated: false,
            incomplete: false,
            streaming: true,
            total_frames,
        }),
        window_start: 0,
    });
    log::debug!(
        "Worker opened animation {:?}: frame 0 ready",
        path.file_name()
    );
    let _ = res_tx.send(LoadResult::Loaded {
        path: Some(path.to_path_buf()),
        image,
        rgba: (format == crate::image_loader::DecodedFormat::Rgba8).then(|| vec![vec![first_raw]]),
    });
    *session = Some(AnimationSession {
        path: path.to_path_buf(),
        request_id,
        generation,
        stream,
        uploader,
        loop_count,
        icc_lut,
        format,
        color_space,
        width,
        height,
        next_index: 1,
        total: total_frames,
        truncated: false,
    });
    true
}

/// Whether this file routes to the animation worker: an animated JXL by its
/// header, or content that can carry animation (GIF, APNG/PNG, animated WebP),
/// whatever the extension says. A still's real format never gets here, and a
/// renamed GIF does.
fn animation_path(path: &Path) -> bool {
    (crate::image_loader::is_jxl(path)
        && crate::image_loader::jxl_has_animation_header(path))
        || matches!(
            crate::image_loader::sniff_format(path),
            Some(
                ::image::ImageFormat::Gif | ::image::ImageFormat::Png | ::image::ImageFormat::WebP
            )
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{PhotonApp, ZoomReset};

    /// A GPU-less stand-in for a cached still image.
    fn still_image(w: u32, h: u32) -> Arc<crate::render::RenderImage> {
        Arc::new(crate::render::RenderImage {
            width: w,
            height: h,
            is_cubemap: false,
            color_space: crate::image_loader::ColorSpace::Srgb,
            hdr: false,
            has_profile: false,
            icc_lut: None,
            frames: vec![std::sync::Arc::new(crate::render::RenderFrame {
                layers: vec![crate::render::Layer { tiles: Vec::new() }],
                delay: None,
            })],
            animation: None,
            window_start: 0,
        })
    }

    /// App with every image already in the texture cache, so `request_current`
    /// exercises the cached-load path without a worker or GPU device.
    fn cached_app(dims: &[(&str, u32, u32)]) -> PhotonApp {
        let mut app = PhotonApp::new();
        app.settings.zoom_reset = ZoomReset::DimensionChange;
        app.settings.scale_to_fit = false;
        for (name, w, h) in dims {
            app.texture_cache
                .put(PathBuf::from(name), still_image(*w, *h));
        }
        app.images = dims.iter().map(|(n, _, _)| PathBuf::from(*n)).collect();
        app
    }

    #[test]
    fn zoom_resets_only_when_dimensions_change() {
        let mut app = cached_app(&[
            ("a.png", 100, 100),
            ("b.png", 100, 100),
            ("c.png", 200, 200),
        ]);
        app.current_index = 0;
        app.request_current();
        app.zoom = 5.0;
        app.pan = egui::vec2(10.0, 10.0);

        // Same dimensions → zoom and pan survive the switch.
        app.current_index = 1;
        app.request_current();
        assert_eq!(app.zoom, 5.0);
        assert_eq!(app.pan, egui::vec2(10.0, 10.0));

        // Different dimensions → back to defaults.
        app.current_index = 2;
        app.request_current();
        assert_eq!(app.zoom, 1.0);
        assert_eq!(app.pan, egui::Vec2::ZERO);
    }

    #[test]
    fn zoom_reset_never_preserves_zoom() {
        let mut app = cached_app(&[("a.png", 100, 100), ("b.png", 200, 200)]);
        app.settings.zoom_reset = ZoomReset::Never;
        app.current_index = 0;
        app.request_current();
        app.zoom = 5.0;

        app.current_index = 1;
        app.request_current();
        assert_eq!(app.zoom, 5.0);
    }

    #[test]
    fn zoom_reset_always_resets_even_for_same_dimensions() {
        let mut app = cached_app(&[("a.png", 100, 100), ("b.png", 100, 100)]);
        app.settings.zoom_reset = ZoomReset::Always;
        app.current_index = 0;
        app.request_current();
        app.zoom = 5.0;

        app.current_index = 1;
        app.request_current();
        assert_eq!(app.zoom, 1.0);
    }

    #[test]
    fn dir_refresh_preserves_place_without_reload() {
        let mut app = cached_app(&[("a.png", 10, 10), ("b.png", 10, 10)]);
        app.current_index = 1; // b.png
        app.request_current();
        let target_before = app.target_path.clone();
        assert_eq!(target_before, Some(PathBuf::from("b.png")));

        // New file appears; listing arrives sorted differently.
        app.apply_dir_refresh(vec![
            PathBuf::from("b.png"),
            PathBuf::from("a.png"),
            PathBuf::from("c.png"),
        ]);

        assert_eq!(app.images.len(), 3);
        // The displayed image is still the target and still selected.
        assert_eq!(app.target_path, target_before);
        assert_eq!(app.images[app.current_index], PathBuf::from("b.png"));
        // No reload was issued for the unchanged image.
        assert!(!app.is_loading);
    }

    #[test]
    fn dir_refresh_does_not_recentre_the_sidebar() {
        let mut app = cached_app(&[("a.png", 10, 10), ("b.png", 10, 10)]);
        app.current_index = 1;
        app.request_current();
        app.scroll_to_target = false;

        // New file appears: the place is preserved and the scroll position is
        // not yanked back to the open image.
        app.apply_dir_refresh(vec![
            PathBuf::from("a.png"),
            PathBuf::from("b.png"),
            PathBuf::from("c.png"),
        ]);
        assert!(!app.scroll_to_target);

        // The same holds when the displayed file changed on disk (same target,
        // so the reload must not rescroll either).
        app.current_mtime = Some(std::time::SystemTime::UNIX_EPOCH);
        app.apply_dir_refresh(vec![
            PathBuf::from("a.png"),
            PathBuf::from("b.png"),
            PathBuf::from("c.png"),
        ]);
        assert!(!app.scroll_to_target);

        // Navigating to a different image still recentres.
        app.current_index = 0;
        app.request_current();
        assert!(app.scroll_to_target);
    }

    #[test]
    fn dir_refresh_reloads_when_file_changed_on_disk() {
        let mut app = cached_app(&[("a.png", 10, 10), ("b.png", 10, 10)]);
        app.current_index = 1;
        app.request_current();
        // Pretend the displayed file's mtime moved since it was loaded.
        app.current_mtime = Some(std::time::SystemTime::UNIX_EPOCH);

        // A new file appears alongside the changed one.
        app.apply_dir_refresh(vec![
            PathBuf::from("a.png"),
            PathBuf::from("b.png"),
            PathBuf::from("c.png"),
        ]);

        // request_current re-issued the Active load for the same path.
        assert!(app.is_loading);
        assert_eq!(app.target_path, Some(PathBuf::from("b.png")));
        assert_eq!(app.images[app.current_index], PathBuf::from("b.png"));
    }

    #[test]
    fn dir_refresh_lands_on_nearest_image_when_current_vanishes() {
        let mut app = cached_app(&[("a.png", 10, 10), ("b.png", 10, 10)]);
        // An uncached third image so the landing actually issues a load.
        app.images.push(PathBuf::from("c.png"));
        app.current_index = 1; // b.png
        app.request_current();

        // b.png is deleted externally.
        app.apply_dir_refresh(vec![PathBuf::from("a.png"), PathBuf::from("c.png")]);

        // Index clamps onto the nearest surviving entry and it loads.
        assert_eq!(app.images[app.current_index], PathBuf::from("c.png"));
        assert_eq!(app.target_path, Some(PathBuf::from("c.png")));
        assert!(app.is_loading);
    }

    #[test]
    fn dir_refresh_to_empty_clears_the_display_for_the_empty_state() {
        let mut app = cached_app(&[("a.png", 10, 10), ("b.png", 10, 10)]);
        app.current_index = 1;
        app.request_current();
        assert!(app.displayed_image.is_some());

        // Every supported file is deleted externally.
        app.apply_dir_refresh(Vec::new());

        assert!(app.images.is_empty());
        assert!(app.displayed_image.is_none());
        assert!(app.target_path.is_none());
        assert!(app.active_rgba.is_none());
        assert!(app.texture_cache.is_empty());
        assert!(!app.is_loading);
        assert!(!app.is_pasted);
        // The empty state, not an error.
        assert!(app.error_overlay.is_none());
    }

    #[test]
    fn watch_gone_sets_overlay_and_stops_the_watcher() {
        let mut app = PhotonApp::new();
        let (tx, rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        app.dir_watch_receiver = Some(rx);
        app.dir_watch_stop = Some(stop_tx);

        tx.send(DirWatchMessage::Gone(PathBuf::from("pictures/vanished")))
            .expect("send");
        app.check_dir_watch();

        assert_eq!(
            app.error_overlay,
            Some(StatusOverlay::DirectoryGone("vanished".to_string()))
        );
        // The watcher channels are dropped: the thread sees a disconnected
        // stop sender and the receiver can no longer produce refreshes.
        assert!(app.dir_watch_receiver.is_none());
        assert!(app.dir_watch_stop.is_none());
        assert!(matches!(
            stop_rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn watch_listing_still_applies_refreshes() {
        let mut app = cached_app(&[("a.png", 10, 10)]);
        let (tx, rx) = mpsc::channel();
        app.dir_watch_receiver = Some(rx);

        tx.send(DirWatchMessage::Listing(vec![
            PathBuf::from("a.png"),
            PathBuf::from("b.png"),
        ]))
        .expect("send");
        app.check_dir_watch();

        assert_eq!(app.images.len(), 2);
        assert!(app.dir_watch_receiver.is_some());
    }

    fn load_request(path: &str, priority: Priority) -> WorkerMessage {
        WorkerMessage::Load(LoadRequest {
            path: PathBuf::from(path),
            priority,
            request_id: 1,
        })
    }

    #[test]
    fn pick_message_drains_preloads_without_spinning() {
        let mut pending = VecDeque::from([
            load_request("next.png", Priority::Preload),
            load_request("prev.png", Priority::Preload),
        ]);

        match pick_message(&mut pending) {
            Some(WorkerMessage::Load(request)) => {
                assert_eq!(request.path, PathBuf::from("next.png"));
                assert!(matches!(request.priority, Priority::Preload));
            }
            _ => panic!("expected the first preload"),
        }
        assert_eq!(pending.len(), 1, "the second preload stays queued");
        assert!(matches!(pick_message(&mut pending), Some(WorkerMessage::Load(_))));
        assert!(pending.is_empty(), "the worker loop can block in recv again");
        assert!(pick_message(&mut pending).is_none());
    }

    #[test]
    fn pick_message_prefers_active_and_drops_pending_preloads() {
        let mut pending = VecDeque::from([
            load_request("next.png", Priority::Preload),
            load_request("active.png", Priority::Active),
            load_request("prev.png", Priority::Preload),
        ]);

        match pick_message(&mut pending) {
            Some(WorkerMessage::Load(request)) => {
                assert_eq!(request.path, PathBuf::from("active.png"));
            }
            _ => panic!("expected the active load"),
        }
        assert!(pending.is_empty(), "preloads are stale once a target is active");
    }

    #[test]
    fn disabling_folder_watching_stops_the_watcher() {
        let mut app = PhotonApp::new();
        app.watched_dir = Some(PathBuf::from("pictures"));
        let (_tx, rx) = mpsc::channel::<DirWatchMessage>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        app.dir_watch_receiver = Some(rx);
        app.dir_watch_stop = Some(stop_tx);

        app.sync_dir_watch();

        assert!(app.dir_watch_receiver.is_none());
        assert!(app.dir_watch_stop.is_none());
        assert_eq!(app.watched_dir, Some(PathBuf::from("pictures")));
        assert!(matches!(
            stop_rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn enabling_folder_watching_starts_watching_the_open_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut app = PhotonApp::new();
        app.watched_dir = Some(dir.path().to_path_buf());
        app.settings.watch_folder = true;

        app.sync_dir_watch();
        assert!(app.dir_watch_receiver.is_some());
        assert!(app.dir_watch_stop.is_some());

        app.settings.watch_folder = false;
        app.sync_dir_watch();
        assert!(app.dir_watch_receiver.is_none());
        assert!(app.dir_watch_stop.is_none());
        assert_eq!(app.watched_dir.as_deref(), Some(dir.path()));
    }

    #[test]
    fn single_file_launch_watches_its_parent_and_not_by_default() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("a.png");
        std::fs::write(&file, b"x").expect("write");
        let mut app = PhotonApp::new();
        app.target_path = Some(file.clone());

        app.load_directory(&file);

        assert_eq!(app.watched_dir.as_deref(), Some(dir.path()));
        assert!(app.dir_watch_receiver.is_none());
        assert!(app.dir_watch_stop.is_none());
    }

    #[test]
    fn opening_a_folder_clears_the_gone_overlay() {
        let mut app = PhotonApp::new();
        app.error_overlay = Some(StatusOverlay::DirectoryGone("old".to_string()));
        app.is_loading_dir = true;
        let (tx, rx) = mpsc::channel();
        tx.send(vec![PathBuf::from("new.png")]).expect("send");
        app.dir_load_receiver = Some(rx);

        app.check_dir_load_complete();

        assert!(app.error_overlay.is_none());
        assert_eq!(app.images, vec![PathBuf::from("new.png")]);
    }

    #[test]
    fn playlist_keeps_argument_order_without_sorting() {
        let mut app = PhotonApp::new();
        // A previous directory's state must not leak into the playlist.
        app.error_overlay = Some(StatusOverlay::Error("stale".to_string()));
        app.current_index = 2;

        app.load_playlist(vec![
            PathBuf::from("z.png"),
            PathBuf::from("m.png"),
            PathBuf::from("a.png"),
        ]);

        // Argument order is kept as-is; the first file is the target.
        assert_eq!(
            app.images,
            vec![
                PathBuf::from("z.png"),
                PathBuf::from("m.png"),
                PathBuf::from("a.png")
            ]
        );
        assert_eq!(app.current_index, 0);
        assert_eq!(app.target_path, Some(PathBuf::from("z.png")));
        assert!(!app.is_loading_dir);
        assert!(app.error_overlay.is_none());
        assert!(app.is_loading, "the first image is being fetched");

        // Once the first image sits in the cache, the cached-load path shows it.
        app.texture_cache
            .put(PathBuf::from("z.png"), still_image(10, 10));
        app.request_current();
        assert!(app.displayed_image.is_some());
        assert!(!app.is_loading);
    }

    /// A GPU-less stand-in for one decoded animation frame.
    fn frame_image(index: usize) -> Arc<crate::render::RenderImage> {
        Arc::new(crate::render::RenderImage {
            width: 10,
            height: 10,
            is_cubemap: false,
            color_space: crate::image_loader::ColorSpace::Srgb,
            hdr: false,
            has_profile: false,
            icc_lut: None,
            frames: vec![std::sync::Arc::new(crate::render::RenderFrame {
                layers: vec![crate::render::Layer { tiles: Vec::new() }],
                delay: Some(std::time::Duration::from_millis(100)),
            })],
            animation: Some(crate::image_loader::AnimationInfo {
                loop_count: crate::image_loader::LoopCount::Infinite,
                truncated: false,
                incomplete: false,
                streaming: true,
                total_frames: None,
            }),
            window_start: index,
        })
    }

    fn animation_app() -> PhotonApp {
        let mut app = PhotonApp::new();
        app.images = vec![PathBuf::from("a.gif")];
        app.target_path = Some(PathBuf::from("a.gif"));
        app.latest_req_id.store(7, Ordering::SeqCst);
        app.displayed_image = Some(frame_image(0));
        app.current_frame = 0;
        app.animation_playing = true;
        app.animation_frame_started = Some(std::time::Instant::now());
        app
    }

    #[test]
    fn animation_frame_stashes_the_next_frame() {
        let mut app = animation_app();
        app.animation_in_flight
            .push_back((1, std::time::Instant::now()));

        assert!(app.apply_animation_frame(
            Path::new("a.gif"),
            7,
            1,
            frame_image(1),
            Some(vec![vec![vec![9, 9, 9, 9]]]),
            None,
        ));

        let ready = app
            .animation_ready
            .front()
            .expect("the successor is buffered");
        assert_eq!(ready.index, 1);
        assert_eq!(app.current_frame, 0, "the swap waits for the deadline");
        assert_eq!(
            app.displayed_image.as_ref().unwrap().window_start,
            0,
            "the current frame keeps displaying"
        );
        assert!(app.animation_in_flight.is_empty());
    }

    #[test]
    fn stale_animation_frame_is_dropped() {
        let mut app = animation_app();
        assert!(!app.apply_animation_frame(
            Path::new("other.gif"),
            7,
            1,
            frame_image(1),
            None,
            None,
        ));
        assert!(app.animation_ready.is_empty());
        assert_eq!(app.displayed_image.as_ref().unwrap().window_start, 0);
    }

    #[test]
    fn seeked_animation_frame_jumps_on_arrival() {
        let mut app = animation_app();
        app.animation_playing = false;
        app.animation_pending_seek = Some(7);

        assert!(app.apply_animation_frame(
            Path::new("a.gif"),
            7,
            7,
            frame_image(7),
            Some(vec![vec![vec![1, 2, 3, 4]]]),
            None,
        ));

        assert_eq!(app.current_frame, 7);
        assert_eq!(app.active_rgba.as_ref().unwrap().len(), 1);
        assert!(app.animation_pending_seek.is_none());
    }

    #[test]
    fn animation_frames_are_never_cached() {
        let mut app = animation_app();
        let (tx, rx) = mpsc::sync_channel(5);
        app.load_receiver = Some(rx);
        tx.send(crate::app::LoadResult::AnimationFrame {
            path: PathBuf::from("a.gif"),
            request_id: 7,
            index: 1,
            image: frame_image(1),
            rgba: None,
            total: None,
        })
        .expect("send");

        app.check_load_complete(&egui::Context::default());

        assert!(
            app.texture_cache.is_empty(),
            "animation frames live only in the display state"
        );
        assert_eq!(app.animation_ready.front().map(|f| f.index), Some(1));
    }

    /// A preloaded animation first frame: the same image with the animation
    /// marked incomplete (the cache keeps exactly this, nothing more).
    fn incomplete_frame_image(index: usize) -> Arc<crate::render::RenderImage> {
        Arc::new(crate::render::RenderImage {
            width: 10,
            height: 10,
            is_cubemap: false,
            color_space: crate::image_loader::ColorSpace::Srgb,
            hdr: false,
            has_profile: false,
            icc_lut: None,
            frames: vec![std::sync::Arc::new(crate::render::RenderFrame {
                layers: vec![crate::render::Layer { tiles: Vec::new() }],
                delay: Some(std::time::Duration::from_millis(100)),
            })],
            animation: Some(crate::image_loader::AnimationInfo {
                loop_count: crate::image_loader::LoopCount::Infinite,
                truncated: false,
                incomplete: true,
                streaming: false,
                total_frames: None,
            }),
            window_start: index,
        })
    }

    #[test]
    fn cached_first_frames_start_the_animation_on_the_animation_queue() {
        // The routing gate sniffs the file, so a real animation must exist.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a.gif");
        {
            use ::image::codecs::gif::GifEncoder;
            use ::image::{Delay, Frame as ImageFrame, RgbaImage};
            let mut gif = Vec::new();
            let frames = [[255u8, 0, 0, 255], [0, 255, 0, 255]].map(|color| {
                ImageFrame::from_parts(
                    RgbaImage::from_pixel(2, 2, ::image::Rgba(color)),
                    0,
                    0,
                    Delay::from_numer_denom_ms(40, 1),
                )
            });
            GifEncoder::new(&mut gif)
                .encode_frames(frames)
                .expect("encode gif");
            std::fs::write(&path, gif).expect("write");
        }

        let mut app = PhotonApp::new();
        app.settings.scale_to_fit = false;
        app.texture_cache
            .put(path.clone(), incomplete_frame_image(0));
        app.images = vec![path];
        let (tx, rx) = std::sync::mpsc::channel();
        app.animation_sender = Some(tx);

        app.request_current();

        assert!(
            app.displayed_image.is_some(),
            "the cached frame shows first"
        );
        assert!(app.animation_upgrade, "the animation itself still loads");
        match rx.try_recv() {
            Ok(WorkerMessage::AnimationFetch { target, .. }) => {
                assert_eq!(target, 0, "the animation worker decodes from frame 0")
            }
            _ => panic!("expected the animation queue to be asked for frame 0"),
        }
    }

    #[test]
    fn animation_end_sets_the_total() {
        let mut app = animation_app();
        let (tx, rx) = mpsc::sync_channel(5);
        app.load_receiver = Some(rx);
        tx.send(crate::app::LoadResult::AnimationEnd {
            path: PathBuf::from("a.gif"),
            request_id: 7,
            total: 480,
        })
        .expect("send");

        app.check_load_complete(&egui::Context::default());

        assert_eq!(app.animation_total, Some(480));
        assert!(app.animation_in_flight.is_empty());
    }

    /// A cached animated JXL is the still frame 0, so the cache-hit path must
    /// start the animation worker even though the cached info has no animation.
    #[test]
    fn cached_animated_jxl_starts_animation_upgrade() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_anim.jxl");
        let mut app = PhotonApp::new();
        app.images = vec![path.clone()];
        app.texture_cache.put(path, still_image(4, 4));
        app.current_index = 0;
        app.request_current();
        assert!(
            app.animation_upgrade,
            "the cached still should be upgraded by the animation worker"
        );
    }

    /// The animation-worker gate follows the sniffed content, not the
    /// extension: a renamed GIF routes there, JPEG content does not.
    #[test]
    fn animation_path_follows_sniffed_content() {
        use ::image::codecs::gif::GifEncoder;
        use ::image::codecs::jpeg::JpegEncoder;
        use ::image::{Delay, ExtendedColorType, Frame as ImageFrame, ImageEncoder, RgbaImage};

        let jxl =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_anim.jxl");
        assert!(
            animation_path(&jxl),
            "JPEG XL routes to the animation worker"
        );
        let still_jxl =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata/tiny_sdr.jxl");
        assert!(
            !animation_path(&still_jxl),
            "a still JXL stays on the loader queue"
        );

        let dir = tempfile::tempdir().expect("tempdir");

        let path = dir.path().join("anim.jpg");
        let mut gif = Vec::new();
        let frames = [[255, 0, 0, 255], [0, 255, 0, 255]].map(|color| {
            ImageFrame::from_parts(
                RgbaImage::from_pixel(2, 2, ::image::Rgba(color)),
                0,
                0,
                Delay::from_numer_denom_ms(40, 1),
            )
        });
        GifEncoder::new(&mut gif)
            .encode_frames(frames)
            .expect("encode gif");
        std::fs::write(&path, gif).expect("write");
        assert!(
            animation_path(&path),
            "renamed GIF routes to the animation worker"
        );

        let path = dir.path().join("photo.png");
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .write_image(&[9, 8, 7], 1, 1, ExtendedColorType::Rgb8)
            .expect("encode jpeg");
        std::fs::write(&path, jpeg).expect("write");
        assert!(
            !animation_path(&path),
            "JPEG content routes to the loader queue"
        );
    }
}
