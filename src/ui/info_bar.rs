use crate::app;
use eframe::egui;
use egui_phosphor::regular as icons;

impl app::PhotonApp {
    pub(crate) fn ui_info_bar(&mut self, ui: &mut egui::Ui) {
        // The mouse readout is laid out first (right-to-left) so it always
        // gets its space; the readouts fill what remains (the toolbar's
        // pattern) and clip at its edge instead of overlapping it.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Far right: the live mouse mode, plain like the other readouts
            // (UI-DESIGN §6). The toolbar keeps the cycle control.
            ui.label(format!("Mouse: {}", self.mode.name()));

            // Animation transport: frame counter plus play/pause and step,
            // pinned beside the mouse readout so a long total is never
            // clipped by the flexible readouts. Hidden for stills; disabled
            // until a preloaded first frame has been upgraded. The
            // right-to-left layout adds rightmost-first, so the controls are
            // declared counter-last to read prev / play / next / counter.
            if let Some(image) = self.displayed_image.clone() {
                if image.is_animation() {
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
                    if ui
                        .add_enabled(playable, egui::Button::new(icons::CARET_RIGHT).small())
                        .on_hover_text("Next frame")
                        .clicked()
                    {
                        self.step_frame(1);
                    }
                    let (icon, tooltip) = if self.animation_playing {
                        (icons::PAUSE, "Pause animation")
                    } else {
                        (icons::PLAY, "Play animation")
                    };
                    if ui
                        .add_enabled(playable, egui::Button::new(icon).small())
                        .on_hover_text(tooltip)
                        .clicked()
                    {
                        self.toggle_animation();
                    }
                    if ui
                        .add_enabled(playable, egui::Button::new(icons::CARET_LEFT).small())
                        .on_hover_text("Previous frame")
                        .clicked()
                    {
                        self.step_frame(-1);
                    }
                }
            }

            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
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
                    };
                    crate::ui::widgets::chip(ui, label).on_hover_text(
                        "Image colour space; linear sources are encoded for display",
                    );
                    ui.separator();
                }
                if self.current_hdr {
                    crate::ui::widgets::chip(ui, "HDR")
                        .on_hover_text("Float source, tonemapped to display range");
                    ui.separator();
                }
                if self.image_dimensions.is_some() {
                    ui.label(format!(
                        "Zoom: {}",
                        app::view::zoom_percent_label(self.zoom)
                    ));
                }

                if let Some(status) = &self.save_status {
                    if std::time::Instant::now() < status.expires {
                        ui.separator();
                        ui.label(&status.message);
                    }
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

                if self.mode == app::MouseMode::Select {
                    if let Some(sel) = &self.selection_image_rect {
                        ui.separator();
                        ui.label(format!("Selection: {:.0}x{:.0}", sel.width(), sel.height()));
                    }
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
}
