use crate::app::edit;
use crate::app::image_op::{self, ImageOp};
use crate::app::view;
use crate::app::window_rules;
use crate::app::{HoveredPixel, MouseAction, MouseGesture, PhotonApp, StatusOverlay};
use eframe::egui;
use std::sync::Arc;

/// Upper bound on the number of copies tile-repeat will draw, so a tiny image
/// zoomed far out cannot spawn an unbounded grid of paint callbacks.
const MAX_TILE_COPIES: usize = 256;

impl PhotonApp {
    pub(crate) fn draw_image_workspace(&mut self, ui: &mut egui::Ui) {
        // A loader error for the active target takes precedence over the
        // loading/empty overlays: show it and stop (a failed load can't be
        // viewed). The overlay is cleared on navigation / paste / dir load.
        if let Some(overlay) = self.error_overlay.clone() {
            self.ui_status_overlay(ui.ctx(), overlay);
            return;
        }

        // No image to show: the plain startup empty state, or the
        // emptied-folder one (with the Open folder… affordance).
        let empty_overlay = || {
            if self.folder_emptied {
                StatusOverlay::FolderEmpty
            } else {
                StatusOverlay::NoImages
            }
        };

        let Some(image) = self.displayed_image.clone() else {
            if self.is_loading {
                self.ui_status_overlay(ui.ctx(), StatusOverlay::Loading(self.loading_text()));
            } else {
                self.ui_status_overlay(ui.ctx(), empty_overlay());
            }
            return;
        };

        let Some((img_w, img_h)) = self.image_dimensions else {
            if self.is_loading {
                self.ui_status_overlay(ui.ctx(), StatusOverlay::Loading(self.loading_text()));
            } else {
                self.ui_status_overlay(ui.ctx(), empty_overlay());
            }
            return;
        };

        let (response, painter) =
            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());

        let texture_size = egui::vec2(img_w as f32, img_h as f32);

        // A freshly displayed image resizes the OS window to it per the
        // configured fit-window mode (Roadmap §3); consumes the load trigger.
        if std::mem::take(&mut self.pending_window_fit) {
            self.apply_window_rules(ui.ctx());
        }

        if self.needs_fit {
            // Fit using the user-selected mode (default reduce-only: shrink a
            // too-large image to the window, never upscale past 100%). A locked
            // zoom overrides the computed fit (Roadmap §3).
            let fit = view::fit_zoom(response.rect.size(), texture_size, self.settings.fit_mode);
            self.zoom = self.zoom_lock.apply(fit);
            self.pan = egui::Vec2::ZERO;
            self.needs_fit = false;
        }

        let image_size = texture_size * self.zoom;
        let center_offset = (response.rect.size() - image_size) / 2.0;
        let image_screen_rect =
            egui::Rect::from_min_size(response.rect.min + center_offset + self.pan, image_size);

        if self.settings.checkerboard_bg {
            let clip_rect = ui.clip_rect().intersect(image_screen_rect);
            if clip_rect.is_positive() {
                let size = 20.0;
                let start_x = (clip_rect.min.x / size).floor() as isize;
                let end_x = (clip_rect.max.x / size).ceil() as isize;
                let start_y = (clip_rect.min.y / size).floor() as isize;
                let end_y = (clip_rect.max.y / size).ceil() as isize;

                let color1 = egui::Color32::from_rgb(180, 180, 180);
                let color2 = egui::Color32::from_rgb(130, 130, 130);

                let mut mesh = egui::Mesh::default();
                for y in start_y..end_y {
                    for x in start_x..end_x {
                        let is_dark = (x + y) % 2 == 0;
                        let color = if is_dark { color1 } else { color2 };
                        let rect = egui::Rect::from_min_max(
                            egui::pos2(x as f32 * size, y as f32 * size),
                            egui::pos2((x + 1) as f32 * size, (y + 1) as f32 * size),
                        );
                        let clipped = rect.intersect(image_screen_rect);
                        if clipped.is_positive() {
                            mesh.add_colored_rect(clipped, color);
                        }
                    }
                }
                painter.add(egui::Shape::mesh(mesh));
            }
        }

        // Draw the image through the custom render pass (shader-based sharp
        // scaling; oversized images arrive pre-chunked into tiles). Dimmed
        // while the active load is in flight; the spinner draws on top.
        let tint: [f32; 4] = if self.is_loading {
            [0.5, 0.5, 0.5, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        };
        // Sharp only when magnified: snapping while minifying aliases.
        let sharp = self.settings.use_sharp_scaling && self.zoom >= 1.0;
        // Tile-repeat ("seamless texture") view: draw the image once at the
        // centre rect plus any neighbouring copies needed to cover the canvas.
        // A canvas-drawing concern only — the shader pass is untouched.
        let tile_offsets = if self.settings.tile_repeat {
            view::tile_offsets(response.rect, image_screen_rect, MAX_TILE_COPIES)
        } else {
            vec![egui::Vec2::ZERO]
        };
        for offset in tile_offsets {
            let rect = image_screen_rect.translate(offset);
            let (linear_target, sdr_white_nits, hdr_headroom, linear_white_scale) =
                self.render_state.as_ref().map_or((false, 203.0, 1.0, 1.0), |state| {
                    let sdr_white = state
                        .display_hdr_info
                        .luminance
                        .and_then(|luminance| luminance.sdr_white_nits)
                        .filter(|nits| *nits >= 1.0)
                        .unwrap_or(203.0);
                    let headroom = state
                        .display_hdr_info
                        .tone_map_headroom()
                        .unwrap_or(1.0);
                    // Windows scRGB defines 1.0 as 80 nits; SDR white is the
                    // OS slider (often 200-400 nits). Metal EDR and the
                    // Wayland path already use SDR white as 1.0.
                    let white_scale = if state.linear_framebuffer && cfg!(windows) {
                        (sdr_white / 80.0).max(1.0)
                    } else {
                        1.0
                    };
                    (
                        state.linear_framebuffer,
                        sdr_white,
                        headroom,
                        white_scale,
                    )
                });
            let image_scrgb = matches!(
                image.color_space,
                crate::image_loader::ColorSpace::Scrgb
            );
            // scRGB sources are already in 80-nit units, so the display
            // headroom (SDR-white-relative) must be converted too.
            let image_white_scale = if image_scrgb {
                1.0
            } else {
                linear_white_scale
            };
            let image_headroom = if image_scrgb {
                hdr_headroom * linear_white_scale
            } else {
                hdr_headroom
            };
            let callback = crate::render::DrawImageCallback::new(
                image.clone(),
                self.current_frame,
                self.current_layer,
                sharp,
                tint,
                rect,
                self.settings.exposure,
                self.settings.apply_icc,
                self.settings.alpha_opaque,
                linear_target,
                sdr_white_nits,
                image_headroom,
                image_white_scale,
                image_scrgb,
            );
            painter.add(egui_wgpu::Callback::new_paint_callback(rect, callback));
        }

        // Status-bar pixel readout: sample the decoded bytes under the cursor.
        // `active_rgba` is only set by an `Active` worker load, so a cache-hit
        // load has no sample — the readout simply stays hidden.
        self.hovered_pixel = response.hover_pos().and_then(|pos| {
            let (px, py) = view::image_pixel_at(pos, image_screen_rect, self.zoom, img_w, img_h)?;
            let frames = self.active_rgba.as_ref()?;
            let window_start = self.displayed_image.as_ref()?.window_start;
            let local = self.current_frame.checked_sub(window_start)?;
            let frame = frames.get(local)?;
            let rgba = frame.get(self.current_layer).or_else(|| frame.last())?;
            let idx = (py as usize * img_w as usize + px as usize) * 4;
            let sample = rgba.get(idx..idx + 4)?;
            Some(HoveredPixel {
                x: px,
                y: py,
                rgba: [sample[0], sample[1], sample[2], sample[3]],
            })
        });

        if self.is_loading {
            self.ui_status_overlay(ui.ctx(), StatusOverlay::Loading(self.loading_text()));
        }

        let scale_x = image_size.x / texture_size.x;
        let scale_y = image_size.y / texture_size.y;

        let mouse_pos = response.interact_pointer_pos();

        // Every gesture resolves through the active preset (Roadmap §10).
        let preset = self.settings.mouse_presets.for_mode(self.mode);
        let scale = egui::vec2(scale_x, scale_y);

        // Scroll wheel: the delta's sign picks Wheel up / Wheel down; its
        // magnitude acts in the assigned action's direction.
        let scroll_delta = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_delta != 0.0 && response.hovered() {
            let magnitude = scroll_delta.abs();
            let action = if scroll_delta > 0.0 {
                preset.wheel_up
            } else {
                preset.wheel_down
            };
            match action {
                MouseAction::ZoomIn | MouseAction::ZoomOut => {
                    let sign = if action == MouseAction::ZoomIn {
                        1.0
                    } else {
                        -1.0
                    };
                    let hover_pos = ui.input(|i| i.pointer.hover_pos());
                    self.zoom_by(
                        sign * magnitude,
                        &response,
                        image_screen_rect,
                        texture_size,
                        hover_pos,
                    );
                }
                MouseAction::PreviousImage => self.wheel_navigate(magnitude, true),
                MouseAction::NextImage => self.wheel_navigate(magnitude, false),
                _ => {}
            }
        }

        if let Some(mouse_pos) = mouse_pos {
            self.last_mouse_pos = mouse_pos;

            // The held button picks the drag gesture. With no button down the
            // left-drag action still runs the selection bookkeeping (click
            // clears, release finalizes).
            let drag = if response.dragged_by(egui::PointerButton::Primary) {
                Some((MouseGesture::LeftDrag, egui::PointerButton::Primary))
            } else if response.dragged_by(egui::PointerButton::Middle) {
                Some((MouseGesture::MiddleDrag, egui::PointerButton::Middle))
            } else if response.dragged_by(egui::PointerButton::Secondary) {
                Some((MouseGesture::RightDrag, egui::PointerButton::Secondary))
            } else {
                None
            };
            let (gesture, button) =
                drag.unwrap_or((MouseGesture::LeftDrag, egui::PointerButton::Primary));
            self.apply_drag_action(
                preset.action(gesture),
                button,
                &response,
                mouse_pos,
                center_offset,
                scale,
            );

            if response.double_clicked() {
                self.apply_double_click(preset.double_click, ui.ctx());
            }
        }

        // Draw the selection box, mapped through the current transform so it
        // stays pinned to the image pixels across zoom and pan.
        if let Some(sel) = self.selection_image_rect {
            let to_screen = |p: egui::Pos2| {
                egui::pos2(
                    response.rect.min.x + p.x * scale_x + center_offset.x + self.pan.x,
                    response.rect.min.y + p.y * scale_y + center_offset.y + self.pan.y,
                )
            };
            let screen = egui::Rect::from_min_max(to_screen(sel.min), to_screen(sel.max));
            painter.rect_stroke(
                screen,
                0.0,
                egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(50, 150, 255)),
                egui::StrokeKind::Outside,
            );
            painter.rect_filled(
                screen,
                0.0,
                egui::Color32::from_rgba_unmultiplied(50, 150, 255, 50),
            );
        }
    }
}

/// Gesture action handlers (Roadmap §10). Each one is the behaviour the old
/// per-mode match arms ran; the preset only decides which one a gesture calls.
impl PhotonApp {
    fn apply_drag_action(
        &mut self,
        action: MouseAction,
        button: egui::PointerButton,
        response: &egui::Response,
        mouse_pos: egui::Pos2,
        center_offset: egui::Vec2,
        scale: egui::Vec2,
    ) {
        match action {
            MouseAction::Pan => {
                if response.dragged_by(button) {
                    self.pan += response.drag_delta();
                }
            }
            MouseAction::SelectRegion => {
                self.update_selection(response, button, mouse_pos, center_offset, scale)
            }
            _ => {}
        }
    }

    /// The selection state machine. The rect lives in image space, so it stays
    /// pinned to the pixels across zoom and pan.
    fn update_selection(
        &mut self,
        response: &egui::Response,
        button: egui::PointerButton,
        mouse_pos: egui::Pos2,
        center_offset: egui::Vec2,
        scale: egui::Vec2,
    ) {
        if response.dragged_by(button) {
            if response.drag_started_by(button) {
                self.selection_start = Some(mouse_pos);
            }

            if let Some(start) = self.selection_start {
                let min = egui::pos2(start.x.min(mouse_pos.x), start.y.min(mouse_pos.y));
                let max = egui::pos2(start.x.max(mouse_pos.x), start.y.max(mouse_pos.y));

                let image_min = egui::pos2(
                    (min.x - response.rect.min.x - center_offset.x - self.pan.x) / scale.x,
                    (min.y - response.rect.min.y - center_offset.y - self.pan.y) / scale.y,
                );
                let image_max = egui::pos2(
                    (max.x - response.rect.min.x - center_offset.x - self.pan.x) / scale.x,
                    (max.y - response.rect.min.y - center_offset.y - self.pan.y) / scale.y,
                );
                self.selection_image_rect = Some(egui::Rect::from_min_max(image_min, image_max));
            }
        } else if response.clicked_by(button) {
            self.selection_image_rect = None;
            self.selection_start = None;
        } else if !response.dragged() {
            self.selection_start = None;
        }
    }

    /// Wheel zoom in the action's direction: `delta` is the frame's scroll
    /// amount, signed by the action. Limits are derived from the image and
    /// viewport, not fixed: a giant image can zoom out to fit, a tiny one up
    /// to fill the screen (see `view`).
    fn zoom_by(
        &mut self,
        delta: f32,
        response: &egui::Response,
        image_screen_rect: egui::Rect,
        texture_size: egui::Vec2,
        hover_pos: Option<egui::Pos2>,
    ) {
        let old_zoom = self.zoom;
        let new_zoom = view::clamp_to_limits(
            self.zoom * (1.0 + delta * 0.005),
            view::zoom_limits(response.rect.size(), texture_size),
        );

        // Keep the cursor point fixed: shift the pan by the cursor's distance
        // from the image centre, scaled by the zoom change.
        let zoom_center = hover_pos
            .filter(|&pos| response.rect.contains(pos))
            .unwrap_or_else(|| image_screen_rect.center());
        let center_dist = zoom_center - image_screen_rect.center();
        self.pan -= center_dist * (new_zoom / old_zoom - 1.0);
        self.zoom = new_zoom;
    }

    /// Wheel image stepping: accumulate in the action's direction and step at
    /// the 30-point threshold, then reset.
    fn wheel_navigate(&mut self, magnitude: f32, previous: bool) {
        self.scroll_accumulator += if previous { magnitude } else { -magnitude };
        let threshold = 30.0;
        if self.scroll_accumulator >= threshold {
            self.prev_image();
            self.scroll_accumulator = 0.0;
        } else if self.scroll_accumulator <= -threshold {
            self.next_image();
            self.scroll_accumulator = 0.0;
        }
    }

    /// Double-click actions reuse the command spine, so they match the menu
    /// and keyboard behaviour exactly.
    fn apply_double_click(&mut self, action: MouseAction, ctx: &egui::Context) {
        use crate::commands::Command;
        let command = match action {
            MouseAction::FitImage => Some(Command::FitImage),
            MouseAction::ActualSize => Some(Command::ZoomActualSize),
            MouseAction::ToggleFullscreen => Some(Command::ToggleFullscreen),
            MouseAction::NextImage => Some(Command::NextImage),
            _ => None,
        };
        if let Some(command) = command {
            self.run_command(command, ctx);
        }
    }
}

/// Interactive editing (Roadmap.md §4): apply a whole-image op to the displayed
/// image, undo/redo, and re-upload. The ops themselves are pure (`edit`); this
/// is the canvas/state glue.
impl PhotonApp {
    /// Drop the whole-image undo history. Called when the displayed target
    /// changes, so an edit history never leaks onto a different file.
    pub(crate) fn clear_edit_history(&mut self) {
        self.edit_undo = edit::UndoStack::new();
    }

    /// Apply edits to the displayed image and re-upload the result. The ops
    /// are the shared [`ImageOp`] vocabulary, so the editor, the command line
    /// and the batch chain run the same implementation; a chain lands as one
    /// undo step back to the pre-edit image.
    pub(crate) fn apply_edit(&mut self, ops: &[ImageOp]) {
        if ops.is_empty() {
            return;
        }
        let Some((pixels, width, height)) = crate::app::clipboard::current_rgba(self) else {
            return;
        };
        // Seed the history with the pre-edit state so the first edit is
        // undoable, then record the result as the new current state.
        let seed = self
            .edit_undo
            .is_empty()
            .then(|| edit::Rgba::new(pixels.clone(), width, height));
        let (out, out_w, out_h) = image_op::apply(pixels, width, height, ops);
        let out = edit::Rgba::new(out, out_w, out_h);

        if let Some(seed) = seed {
            self.edit_undo.push(seed);
        }
        self.edit_undo.push(out.clone());
        self.show_edited(out);
    }

    pub(crate) fn undo_edit(&mut self) {
        if let Some(snapshot) = self.edit_undo.undo() {
            self.show_edited(snapshot);
        }
    }

    pub(crate) fn redo_edit(&mut self) {
        if let Some(snapshot) = self.edit_undo.redo() {
            self.show_edited(snapshot);
        }
    }

    /// The current selection as a crop op (margins, matching `/crop:(L,T,R,B)`),
    /// if any. Empty or degenerate selections are rejected (a crop needs a
    /// positive extent).
    pub(crate) fn crop_op_from_selection(&self) -> Option<ImageOp> {
        let sel = self.selection_image_rect?;
        let (img_w, img_h) = self.image_dimensions?;
        let x0 = (sel.min.x.max(0.0).round() as u32).min(img_w);
        let y0 = (sel.min.y.max(0.0).round() as u32).min(img_h);
        let x1 = (sel.max.x.max(0.0).round() as u32).min(img_w);
        let y1 = (sel.max.y.max(0.0).round() as u32).min(img_h);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(ImageOp::Crop {
            left: x0,
            top: y0,
            right: img_w - x1,
            bottom: img_h - y1,
        })
    }

    /// Upload an edited buffer as the displayed image.
    ///
    /// Built on the main thread, not the loader worker, and kept out of the LRU
    /// cache: the cache holds unmodified disk images, so a cache-hit copy/save
    /// always matches the pixels on screen and an edit stays transient to the
    /// current view (it is discarded when navigating away).
    fn show_edited(&mut self, image: edit::Rgba) {
        let (width, height) = (image.width, image.height);
        // Keep the source's colour space so a linear image stays linear through
        // an edit (the encoded/linear branch in the shader is unchanged).
        let color_space = self
            .current_color_space
            .unwrap_or(crate::image_loader::ColorSpace::Srgb);
        // An edit keeps the source profile's LUT, so the screen conversion
        // survives rotate/crop/filter operations.
        let icc_lut = self
            .displayed_image
            .as_ref()
            .and_then(|image| image.icc_lut.clone());
        let built = {
            let (Some(device), Some(queue), Some(renderer)) = (
                self.device.as_ref(),
                self.queue.as_deref(),
                self.image_renderer.as_ref(),
            ) else {
                return;
            };
            let ctx = crate::render::RenderContext {
                device,
                queue,
                tile_layout: &renderer.tile_layout,
                max_dim: device.limits().max_texture_dimension_2d,
            };
            Arc::new(crate::render::build_render_image(
                &ctx,
                &[crate::image_loader::Frame {
                    layers: vec![image.pixels.clone()],
                    delay: None,
                }],
                crate::render::RenderImageSpec {
                    width,
                    height,
                    is_cubemap: false,
                    format: crate::image_loader::DecodedFormat::Rgba8,
                    color_space,
                    icc_lut,
                    animation: None,
                },
            ))
        };

        let dimensions_changed = self.image_dimensions != Some((width, height));
        self.displayed_image = Some(built);
        self.current_frame = 0;
        self.current_layer = 0;
        self.animation_playing = false;
        self.animation_frame_started = None;
        self.layers_are_cubemap = false;
        self.image_dimensions = Some((width, height));
        self.is_loading = false;
        self.error_overlay = None;
        self.selection_image_rect = None;
        self.selection_start = None;

        // Editing a pasted image edits the paste buffer; editing a file image
        // replaces the active decoded bytes so copy/save see the result.
        if self.is_pasted {
            self.pasted_rgba = Some(image.pixels);
        } else {
            self.pasted_rgba = None;
            self.active_rgba = Some(vec![vec![image.pixels]]);
        }

        // Re-fit when the edit changed the dimensions (rotate/crop), following
        // the same policy as navigation; a locked zoom still wins.
        let reset = match self.settings.zoom_reset {
            crate::app::ZoomReset::Always => true,
            crate::app::ZoomReset::DimensionChange => dimensions_changed,
            crate::app::ZoomReset::Never => false,
        };
        if reset {
            self.zoom = self.zoom_lock.apply(1.0);
            self.pan = egui::Vec2::ZERO;
            if self.settings.scale_to_fit {
                self.needs_fit = true;
            }
        }
    }
}

/// Fit-window / zoom-to-desktop actions (Roadmap §3).
impl PhotonApp {
    /// Push the derived minimum window size to the OS when it changes: the
    /// collapsed toolbar's measured width horizontally, the measured chrome
    /// height vertically (the window may shrink until the canvas collapses to
    /// zero, but no further). Also the `AlwaysResize` fit floor. Called once
    /// per frame after the panels are measured; a 1 px threshold keeps the OS
    /// setter from being spammed by sub-pixel layout rounding.
    pub(crate) fn update_min_window(&mut self, ctx: &egui::Context) {
        // The derivation is a floor-raising exercise: the bars need their own
        // content (UI-DESIGN §1 — the zoom preset menu and fullscreen action
        // fit at 640×480), so the documented minimum is the lower bound.
        let floor = egui::vec2(view::MIN_WINDOW_SIZE[0], view::MIN_WINDOW_SIZE[1]);
        let min = egui::vec2(
            self.toolbar_min_width.max(floor.x),
            self.chrome.y.max(floor.y),
        );
        self.min_window = min;
        let changed = (min.x - self.pushed_min_window.x).abs() > 1.0
            || (min.y - self.pushed_min_window.y).abs() > 1.0;
        if changed {
            self.pushed_min_window = min;
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min));
        }
    }

    /// Apply the window rules (Preferences → View → Window) for a newly
    /// displayed image: size first, then position, as two independent steps so
    /// a size policy never moves the window and a position policy never
    /// resizes it.
    ///
    /// The zoom is computed for the TARGET canvas — the OS applies the resize a
    /// frame later, so `response.rect` still holds the old canvas. A locked
    /// zoom still wins, and `needs_fit` is consumed so the same-frame
    /// stale-rect fit cannot overwrite the zoom.
    pub(crate) fn apply_window_rules(&mut self, ctx: &egui::Context) {
        let Some((width, height)) = self.image_dimensions else {
            return;
        };
        let image = egui::vec2(width as f32, height as f32);
        let window = ctx.viewport_rect().size();
        let monitor = monitor_size(ctx, window);
        let ppp = ctx.pixels_per_point();
        let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);

        // The launch event is the first displayed image; later images follow
        // the configured cadence.
        let launch = !self.window_rules_applied;
        self.window_rules_applied = true;
        let apply = match self.settings.window_rules_apply {
            window_rules::WindowRulesApply::OnLaunch => launch,
            window_rules::WindowRulesApply::OnEveryImage => true,
            window_rules::WindowRulesApply::WhenImageDoesNotFit => {
                let canvas = view::canvas_for_window(window, self.chrome);
                launch || image.x > canvas.x || image.y > canvas.y
            }
        };
        if !apply {
            return;
        }

        // --- Size -----------------------------------------------------------
        // Maximized is exclusive: sending InnerSize while maximized can
        // un-maximize the window (winit documents both setters as doing so).
        let size = self.settings.window_size;
        let mut target = window;
        if size == window_rules::WindowSize::Maximized {
            if !maximized {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            self.window_was_maximized = true;
        } else {
            if maximized {
                // Leave maximize before sizing; the resize lands next frame.
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                self.window_was_maximized = false;
            }
            target = self.window_size_target(ctx, image, window, monitor, ppp);
            if (target.x - window.x).abs() >= 1.0 || (target.y - window.y).abs() >= 1.0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
            }
        }

        // Fit for the canvas the resize will produce. This also applies when
        // the window already matches, so a freshly loaded image shows at 100%.
        let target_canvas = view::canvas_for_window(target, self.chrome);
        let fit = view::fit_zoom(target_canvas, image, self.settings.fit_mode);
        self.zoom = self.zoom_lock.apply(fit);
        self.pan = egui::Vec2::ZERO;
        self.needs_fit = false;

        // --- Position -------------------------------------------------------
        // A deliberate move by the user outranks the rule until the next
        // launch; the flag is cleared here so one drag suppresses one apply.
        if std::mem::take(&mut self.window_moved_by_user) {
            return;
        }
        if size == window_rules::WindowSize::Maximized {
            return;
        }
        self.apply_window_position(ctx, target, ppp);
    }

    /// The window size the configured policy asks for, clamped to the monitor
    /// work area and floored at the derived minimum window.
    fn window_size_target(
        &self,
        ctx: &egui::Context,
        image: egui::Vec2,
        window: egui::Vec2,
        monitor: egui::Vec2,
        ppp: f32,
    ) -> egui::Vec2 {
        let area = self.work_area(ctx, ppp);
        let limit = area.map_or(monitor, |area| area.size());
        match self.settings.window_size {
            window_rules::WindowSize::FitToImage => view::fit_window_target(
                image,
                window,
                self.chrome,
                limit,
                self.min_window,
                view::FitWindow::AlwaysResize,
            )
            .unwrap_or(window),
            window_rules::WindowSize::FitToScreen => limit,
            window_rules::WindowSize::RememberLast => self
                .settings
                .window_restored_geometry
                .filter(|g| g.is_usable())
                .map(|g| g.size())
                .map_or(window, |size| {
                    egui::vec2(size.x.min(limit.x), size.y.min(limit.y))
                }),
            window_rules::WindowSize::Custom => egui::vec2(
                self.settings
                    .window_custom_width
                    .clamp(self.min_window.x, limit.x.max(self.min_window.x)),
                self.settings
                    .window_custom_height
                    .clamp(self.min_window.y, limit.y.max(self.min_window.y)),
            ),
            // Handled by the caller.
            window_rules::WindowSize::Maximized => window,
        }
    }

    /// Place the window per the configured position policy. `size` is the
    /// target inner size, because a resize sent this frame lands a frame later.
    fn apply_window_position(&self, ctx: &egui::Context, size: egui::Vec2, ppp: f32) {
        if !window_rules::positioning_supported() {
            return;
        }
        let position = self.settings.window_position;
        if position == window_rules::WindowPosition::OsDefault {
            return;
        }
        let area = self.work_area(ctx, ppp);
        let pos = match position {
            window_rules::WindowPosition::OsDefault => return,
            window_rules::WindowPosition::Centre => {
                area.map(|area| window_rules::centred_in(area, size))
            }
            window_rules::WindowPosition::FollowCursor => window_rules::work_area_at_cursor(ppp)
                .or(area)
                .map(|area| window_rules::centred_in(area, size)),
            window_rules::WindowPosition::RememberLast => {
                self.settings
                    .window_last_geometry
                    .filter(|g| g.is_usable())
                    // A remembered position can belong to a display that is no
                    // longer attached; fall back to centring rather than
                    // stranding the window off screen.
                    .filter(|g| {
                        window_rules::is_on_some_monitor(
                            egui::Rect::from_min_size(g.pos(), g.size()),
                            ppp,
                        )
                    })
                    .map(|g| g.pos())
            }
        };
        let Some(pos) = pos else {
            return;
        };
        // A remembered position can belong to a display that is gone; clamp it
        // into the current work area rather than stranding the window.
        let pos = match area {
            Some(area) => window_rules::clamp_into(area, size, pos),
            None => pos,
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
    }

    /// The work area of the monitor this window is on, in points.
    fn work_area(&self, ctx: &egui::Context, ppp: f32) -> Option<egui::Rect> {
        #[cfg(windows)]
        if let Some(hwnd) = self.window_hwnd {
            if let Some(area) = window_rules::work_area_for_window(hwnd, ppp) {
                return Some(area);
            }
        }
        // Fallback: the reported monitor size with the desktop origin at zero.
        ctx.input(|i| i.viewport().monitor_size)
            .map(|size| egui::Rect::from_min_size(egui::Pos2::ZERO, size))
    }

    /// Where a child viewport of `size` should open: centred on the main
    /// window and clamped into that window's monitor work area.
    ///
    /// A child viewport with no position is placed by the OS, which puts it on
    /// whichever display it likes — commonly the primary one, not the display
    /// Photon is on. Deriving the position from the main window's rectangle
    /// keeps Preferences, Image Information and Convert beside the app.
    pub(crate) fn child_viewport_pos(
        &self,
        ctx: &egui::Context,
        size: egui::Vec2,
    ) -> Option<egui::Pos2> {
        let ppp = ctx.pixels_per_point();
        let area = self.work_area(ctx, ppp)?;
        let outer = ctx.input(|i| i.viewport().outer_rect)?;
        Some(window_rules::clamp_into(
            area,
            size,
            window_rules::centred_in(outer, size),
        ))
    }

    /// Track the window rectangle for the Remember modes and detect a user
    /// drag. Called once per frame after the panels are laid out.
    ///
    /// Geometry is only committed when the window has settled (not being
    /// dragged, not maximized), so a drag does not rewrite config.ron per
    /// frame — the same discipline as the sidebar width.
    pub(crate) fn track_window_geometry(&mut self, ctx: &egui::Context) {
        let (outer, maximized, dragging) = ctx.input(|i| {
            let viewport = i.viewport();
            (
                viewport.outer_rect,
                viewport.maximized.unwrap_or(false),
                i.pointer.any_down(),
            )
        });
        let Some(outer) = outer else {
            return;
        };
        let geometry = window_rules::WindowGeometry {
            x: outer.min.x,
            y: outer.min.y,
            width: outer.width(),
            height: outer.height(),
        };
        if !geometry.is_usable() {
            return;
        }

        // A drag in progress is the user moving the window; remember that so
        // the next image does not snap it back.
        if dragging
            && self.window_geometry_seen.is_some_and(|seen| {
                (seen.x - geometry.x).abs() > 1.0 || (seen.y - geometry.y).abs() > 1.0
            })
        {
            self.window_moved_by_user = true;
        }

        if maximized {
            self.window_was_maximized = true;
            self.window_geometry_seen = Some(geometry);
            return;
        }
        // A restore from maximize: the first non-maximized rectangle is the
        // restored size, which is what the Remember modes should store.
        if self.window_was_maximized {
            self.window_was_maximized = false;
            self.settings.window_restored_geometry = Some(geometry);
        }
        if !dragging {
            self.settings.window_last_geometry = Some(geometry);
            if self.settings.window_restored_geometry.is_none() {
                self.settings.window_restored_geometry = Some(geometry);
            }
        }
        self.window_geometry_seen = Some(geometry);
    }

    /// Move the OS window to the centre of the monitor.
    ///
    /// Uses the monitor work area when the platform reports it, so a secondary
    /// monitor is centred on itself rather than on the primary. Wayland ignores
    /// client window positioning, so this is a no-op there.
    pub(crate) fn center_window(&self, ctx: &egui::Context) {
        let size = ctx.viewport_rect().size();
        let ppp = ctx.pixels_per_point();
        if let Some(area) = self.work_area(ctx, ppp) {
            let pos = window_rules::clamp_into(area, size, window_rules::centred_in(area, size));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            return;
        }
        let monitor = monitor_size(ctx, size);
        let pos = view::centered_window_pos(size, monitor);
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
            pos.x, pos.y,
        )));
    }

    /// Zoom so the image fits the monitor, never past 1:1 (Roadmap §3).
    pub(crate) fn zoom_to_desktop(&mut self, ctx: &egui::Context) {
        let Some((width, height)) = self.image_dimensions else {
            return;
        };
        let monitor = monitor_size(ctx, ctx.viewport_rect().size());
        self.zoom = view::zoom_to_desktop(egui::vec2(width as f32, height as f32), monitor);
        self.pan = egui::Vec2::ZERO;
    }
}

/// The current monitor's size in points, falling back to the window size on
/// backends that do not report it.
fn monitor_size(ctx: &egui::Context, fallback: egui::Vec2) -> egui::Vec2 {
    ctx.input(|i| i.viewport().monitor_size).unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with_image(w: u32, h: u32) -> PhotonApp {
        let mut app = PhotonApp::new();
        app.image_dimensions = Some((w, h));
        app
    }

    fn rect(min: (f32, f32), max: (f32, f32)) -> egui::Rect {
        egui::Rect::from_min_max(min.into(), max.into())
    }

    #[test]
    fn crop_op_from_selection_converts_the_rect_to_margins() {
        let mut app = app_with_image(100, 80);
        app.selection_image_rect = Some(rect((10.4, 5.6), (30.6, 25.2)));
        assert_eq!(
            app.crop_op_from_selection(),
            Some(ImageOp::Crop {
                left: 10,
                top: 6,
                right: 69,
                bottom: 55,
            })
        );
    }

    #[test]
    fn crop_op_from_selection_requires_selection_and_dimensions() {
        let mut app = app_with_image(100, 80);
        assert_eq!(app.crop_op_from_selection(), None);
        app.selection_image_rect = Some(rect((5.0, 5.0), (20.0, 20.0)));
        app.image_dimensions = None;
        assert_eq!(app.crop_op_from_selection(), None);
    }

    #[test]
    fn crop_op_from_selection_clamps_to_the_image() {
        let mut app = app_with_image(10, 10);
        // A selection hanging off the top-left corner clamps to (0, 0).
        app.selection_image_rect = Some(rect((-5.0, -5.0), (4.0, 4.0)));
        assert_eq!(
            app.crop_op_from_selection(),
            Some(ImageOp::Crop {
                left: 0,
                top: 0,
                right: 6,
                bottom: 6,
            })
        );
        // A selection running past the bottom-right clamps to the image size.
        app.selection_image_rect = Some(rect((8.0, 8.0), (50.0, 50.0)));
        assert_eq!(
            app.crop_op_from_selection(),
            Some(ImageOp::Crop {
                left: 8,
                top: 8,
                right: 0,
                bottom: 0,
            })
        );
    }

    #[test]
    fn crop_op_from_selection_rejects_a_zero_extent_rect() {
        let mut app = app_with_image(10, 10);
        // Entirely outside the image: both edges clamp to 0.
        app.selection_image_rect = Some(rect((-4.0, -4.0), (-1.0, -1.0)));
        assert_eq!(app.crop_op_from_selection(), None);
        // A one-pixel-wide line is not a crop.
        app.selection_image_rect = Some(rect((3.0, 3.0), (3.4, 8.0)));
        assert_eq!(app.crop_op_from_selection(), None);
    }
}
