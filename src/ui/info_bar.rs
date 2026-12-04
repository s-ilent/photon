use crate::app;
use crate::commands::Command;
use crate::ui::metrics;
use eframe::egui;

impl app::PhotonApp {
    pub(crate) fn ui_info_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let show_zoom_slider = ui.available_width() >= metrics::ZOOM_SLIDER_BREAKPOINT;
        // Fixed controls are allocated first from the right; the status readouts
        // then clip within whatever width remains.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(metrics::WINDOW_RESIZE_EDGE);
            let mode_tooltip = format!(
                "Cycle mouse mode{}",
                Command::CycleMouseMode.shortcut_hint(&ctx, &self.bindings)
            );
            if ui
                .button(format!("Mouse: {}", self.mode.name()))
                .on_hover_text(mode_tooltip)
                .clicked()
            {
                self.run_command(Command::CycleMouseMode, &ctx);
            }

            // Animation transport: frame counter plus play/pause and step,
            // pinned beside the mouse readout so a long total is never
            // clipped by the flexible readouts. Hidden for stills; disabled
            // until a preloaded first frame has been upgraded. The
            // right-to-left layout adds rightmost-first, so the controls are
            // declared counter-last to read prev / play / next / counter.
            if let Some(image) = self.displayed_image.clone()
                && image.is_animation()
            {
                let total = self.animation_total;
                let incomplete = image.animation_incomplete();
                let truncated = image
                    .animation
                    .as_ref()
                    .is_some_and(|animation| animation.truncated);
                let playable = !incomplete && total.is_none_or(|total| total > 1);
                ui.separator();
                let mut counter = match total {
                    Some(total) => format!("{}/{}", self.current_frame + 1, total),
                    None => format!("{}/\u{2026}", self.current_frame + 1),
                };
                if truncated {
                    counter.push('+');
                }
                // Reserve the width of the widest counter the total can
                // produce, right-aligned inside it: the box stays fixed
                // while the current frame ticks (and digits never wrap or
                // shift the neighbouring buttons).
                let total_text = match total {
                    Some(total) => total.to_string(),
                    None => "\u{2026}".to_string(),
                };
                let max_text = format!("888/{}", total_text);
                let font_id = egui::TextStyle::Body.resolve(ui.style());
                let color = ui.visuals().text_color();
                let reserved = ui
                    .painter()
                    .layout_no_wrap(max_text, font_id.clone(), color);
                let (rect, response) =
                    ui.allocate_exact_size(reserved.size(), egui::Sense::hover());
                let galley = ui.painter().layout_no_wrap(counter, font_id, color);
                let pos = egui::pos2(
                    rect.right() - galley.size().x,
                    rect.center().y - galley.size().y / 2.0,
                );
                ui.painter().galley(pos, galley, color);
                let mut tooltip = String::new();
                if truncated {
                    tooltip.push_str("Animation truncated to fit the memory budget");
                }
                if let Some(decode) = self.animation_decode_ewma {
                    if !tooltip.is_empty() {
                        tooltip.push('\n');
                    }
                    tooltip.push_str(&format!(
                        "decode ~{:.1} ms/frame, lookahead {}",
                        decode.as_secs_f64() * 1000.0,
                        self.animation_lookahead
                    ));
                }
                if !tooltip.is_empty() {
                    response.on_hover_text(tooltip);
                }
                if incomplete {
                    ui.label("loading…");
                }
                if crate::ui::widgets::icon_button(ui, "ChevronLeft", playable)
                    .on_hover_text("Next frame")
                    .clicked()
                {
                    self.step_frame(1);
                }
                let (icon, tooltip) = if self.animation_playing {
                    ("Pause", "Pause animation")
                } else {
                    ("Play", "Play animation")
                };
                if crate::ui::widgets::icon_button(ui, icon, playable)
                    .on_hover_text(tooltip)
                    .clicked()
                {
                    self.toggle_animation();
                }
                if crate::ui::widgets::icon_button(ui, "ChevronLeft", playable)
                    .on_hover_text("Previous frame")
                    .clicked()
                {
                    self.step_frame(-1);
                }
            }

            ui.separator();
            let fullscreen_tooltip = format!(
                "Toggle Fullscreen{}",
                Command::ToggleFullscreen.shortcut_hint(&ctx, &self.bindings)
            );
            if crate::ui::widgets::icon_button(ui, "FullScreen", true)
                .on_hover_text(fullscreen_tooltip)
                .clicked()
            {
                self.run_command(Command::ToggleFullscreen, &ctx);
            }
            ui.separator();
            self.ui_zoom_control(ui, &ctx, show_zoom_slider);

            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(metrics::WINDOW_RESIZE_EDGE);
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));

                if self.is_pasted {
                    ui.label("Pasted Image");
                } else if !self.images.is_empty() {
                    ui.label(format!("{}/{}", self.current_index + 1, self.images.len()));
                    ui.separator();
                    if let Some(path) = self.images.get(self.current_index) {
                        ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                    }
                }

                // The separator and the zoom readout belong to an image: no
                // "Zoom: 100%" while nothing is loaded.
                if self.image_dimensions.is_some() {
                    ui.separator();
                }
                if let Some((w, h)) = self.image_dimensions {
                    ui.label(format!("{}x{}", w, h));
                    ui.separator();
                }
                if let Some(color_space) = self.current_color_space {
                    let label = match color_space {
                        crate::image_loader::ColorSpace::Srgb => "sRGB",
                        crate::image_loader::ColorSpace::Linear => "Linear",
                        crate::image_loader::ColorSpace::Scrgb => "scRGB",
                        crate::image_loader::ColorSpace::Pq => "PQ",
                    };
                    crate::ui::widgets::chip(ui, label).on_hover_text(
                        "Image colour space; linear sources are encoded for display",
                    );
                    ui.separator();
                }
                if self.current_hdr {
                    let hdr_note = if self
                        .render_state
                        .as_ref()
                        .is_some_and(|state| state.linear_framebuffer)
                    {
                        "Float source, presented in HDR"
                    } else {
                        "Float source, tonemapped to SDR"
                    };
                    crate::ui::widgets::chip(ui, "HDR").on_hover_text(hdr_note);
                    ui.separator();
                }
                if self
                    .render_state
                    .as_ref()
                    .is_some_and(|state| state.hdr_restart_needed())
                {
                    crate::ui::widgets::chip(ui, "Restart for HDR").on_hover_text(
                        "The display switched to HDR after startup. Restart Photon to use the HDR surface.",
                    );
                    ui.separator();
                }
                if let Some(status) = &self.save_status
                    && std::time::Instant::now() < status.expires
                {
                    ui.separator();
                    ui.label(&status.message);
                }

                if let Some(px) = self.hovered_pixel {
                    ui.separator();
                    let hex = app::view::html_hex(px.rgba);
                    let text = format!(
                        "{},{},{}  {}  {}",
                        px.rgba[0], px.rgba[1], px.rgba[2], px.rgba[3], hex
                    );
                    let response = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                    if response.clicked() {
                        ui.ctx().copy_text(hex.clone());
                    }
                    response.on_hover_text(format!("({}, {})  click to copy {hex}", px.x, px.y));
                }

                if self.mode == app::MouseMode::Select
                    && let Some(sel) = &self.selection_image_rect
                {
                    ui.separator();
                    ui.label(format!("Selection: {:.0}x{:.0}", sel.width(), sel.height()));
                }

                let layer_count = self
                    .displayed_image
                    .as_ref()
                    .map_or(0, |image| image.layer_count(self.current_frame));
                if layer_count > 1 {
                    ui.separator();
                    ui.label(if self.layers_are_cubemap {
                        "Face:"
                    } else {
                        "Layer:"
                    });
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for i in 0..layer_count {
                                let label = self.layer_label(i);
                                if ui
                                    .add(egui::Button::new(label).selected(i == self.current_layer))
                                    .clicked()
                                {
                                    self.select_layer(i);
                                }
                            }
                        });
                    });
                }
            });
        });
    }

    fn ui_zoom_control(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, show_slider: bool) {
        egui::ComboBox::from_id_salt("info_bar_zoom_preset")
            .width(metrics::ZOOM_MENU_WIDTH)
            .selected_text(format!(
                "Zoom: {}",
                app::view::zoom_percent_label(self.zoom)
            ))
            .show_ui(ui, |ui| {
                let fit = Command::FitImage;
                if ui
                    .add_enabled(self.command_enabled(fit), egui::Button::new("Fit Image"))
                    .clicked()
                {
                    ui.close();
                    self.run_command(fit, ctx);
                }
                let actual = Command::ZoomActualSize;
                if ui
                    .add_enabled(
                        self.command_enabled(actual),
                        egui::Button::new("Actual Size"),
                    )
                    .clicked()
                {
                    ui.close();
                    self.run_command(actual, ctx);
                }
            });

        if show_slider && let Some((width, height)) = self.image_dimensions {
            let canvas = (ctx.content_rect().size() - self.chrome).max(egui::Vec2::splat(1.0));
            let limits = app::view::zoom_limits(canvas, egui::vec2(width as f32, height as f32));
            let mut zoom = app::view::clamp_to_limits(self.zoom, limits);
            let response = ui
                .scope(|ui| {
                    ui.spacing_mut().slider_width = metrics::ZOOM_SLIDER_WIDTH;
                    ui.add_enabled(
                        !self.zoom_lock.is_locked(),
                        egui::Slider::new(&mut zoom, limits.0..=limits.1)
                            .logarithmic(true)
                            .show_value(false),
                    )
                })
                .inner
                .on_hover_text("Drag to adjust zoom");
            if response.changed() {
                // Preserve the pan offset while scaling around the image centre.
                self.zoom = zoom;
            }
        }
    }
}
