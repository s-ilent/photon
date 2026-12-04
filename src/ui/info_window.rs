//! Image Information window (Roadmap.md §9): file, image, and metadata rows
//! gathered by the headers-only probe in `app/image_info.rs`. Mirrors the
//! Settings window's drive pattern (`main` opens it each frame; a background
//! thread probes so the UI never blocks on disk).

use crate::app::PhotonApp;
use crate::app::image_info;
use eframe::egui;
use std::sync::mpsc::{TryRecvError, channel};

impl PhotonApp {
    /// Show the Image Information window while it is open: a native OS child
    /// window (viewport) like Preferences and Convert — the WM owns its title
    /// bar, resizing and close button (UI-DESIGN §4). Called from `main` each
    /// frame.
    pub(crate) fn show_info_viewport(&mut self, ctx: &egui::Context) {
        if !self.info_open {
            return;
        }
        let mut builder = egui::ViewportBuilder::default()
            .with_title("Image Information")
            .with_inner_size([440.0, 620.0])
            .with_min_inner_size([320.0, 240.0])
            .with_active(false);
        // Open beside the main window, on its monitor, rather than wherever
        // the OS would place an unpositioned child.
        if let Some(pos) = self.child_viewport_pos(ctx, egui::vec2(440.0, 620.0)) {
            builder = builder.with_position(pos);
        }
        if ctx.embed_viewports() {
            builder.min_inner_size = None;
        }
        let mut refresh = false;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("image_info"),
            builder,
            |ui, class| {
                if class == egui::ViewportClass::Immediate {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.info_open = false;
                        return;
                    }
                    egui::CentralPanel::default().show(ui, |ui| {
                        refresh = info_window_body(ui, self);
                    });
                } else {
                    // Embedded fallback: the surface is a child Ui of the host.
                    refresh = info_window_body(ui, self);
                }
            },
        );
        if refresh {
            self.request_image_info();
        }
    }

    /// Re-probe the displayed target on a background thread. The latest probe
    /// wins; safe to call repeatedly.
    pub(crate) fn request_image_info(&mut self) {
        let Some(path) = self.target_path.clone() else {
            return;
        };
        let probe_path = path.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(image_info::probe(&probe_path));
        });
        self.info_probe = Some((path, rx));
    }

    /// Poll the in-flight probe and re-probe automatically when the displayed
    /// target changes while the window is open. Called every frame (mirrors
    /// `check_save_status`).
    pub(crate) fn check_image_info(&mut self) {
        let stale = self.target_path.is_some()
            && self.info_probe.is_none()
            && self
                .image_info
                .as_ref()
                .is_none_or(|(path, _)| Some(path) != self.target_path.as_ref());
        if self.info_open && stale {
            self.request_image_info();
        }

        if let Some((path, receiver)) = self.info_probe.take() {
            match receiver.try_recv() {
                Ok(result) => self.image_info = Some((path, result)),
                Err(TryRecvError::Empty) => self.info_probe = Some((path, receiver)),
                Err(TryRecvError::Disconnected) => {}
            }
        }
    }
}

/// The window body. Read-only over `PhotonApp`; reports a Refresh click so the
/// caller can re-probe after the borrow ends.
fn info_window_body(ui: &mut egui::Ui, app: &PhotonApp) -> bool {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| info_window_contents(ui, app))
        .inner
}

fn info_window_contents(ui: &mut egui::Ui, app: &PhotonApp) -> bool {
    if app.target_path.is_none() {
        if app.is_pasted {
            pasted_section(ui, app);
            return false;
        }
        ui.label("No image open.");
        return false;
    }
    let Some(target) = app.target_path.clone() else {
        return false;
    };

    let Some((path, result)) = &app.image_info else {
        ui.label("Reading\u{2026}");
        return false;
    };
    if path != &target {
        // The target changed; the re-probe is in flight.
        ui.label("Reading\u{2026}");
        return false;
    }

    let info = match result {
        Ok(info) => info,
        Err(error) => {
            wrapping_value(ui, error.as_str());
            return refresh_button(ui);
        }
    };

    crate::ui::widgets::settings_card(ui, "File", |ui| {
        form_row(ui, "File:", |ui| {
            wrapping_value(
                ui,
                path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string()),
            );
        });
        form_row(ui, "Path:", |ui| {
            wrapping_value(ui, path.display().to_string());
        });
        form_row(ui, "Format:", |ui| ui.label(&info.format));
        form_row(ui, "Size:", |ui| {
            ui.label(image_info::format_size(info.file_size));
        });
        form_row(ui, "Modified:", |ui| {
            ui.label(
                info.modified
                    .map(image_info::format_modified)
                    .unwrap_or_else(|| "-".to_string()),
            );
        });
    });
    ui.add_space(crate::ui::metrics::SECTION_GAP);
    crate::ui::widgets::settings_card(ui, "Image", |ui| {
        form_row(ui, "Dimensions:", |ui| {
            ui.label(format!("{} × {} px", info.width, info.height));
        });
        form_row(ui, "Resolution:", |ui| {
            ui.label(image_info::resolution_label(info.resolution));
        });
        form_row(ui, "Colour depth:", |ui| ui.label(&info.colour_depth));
        form_row(ui, "Alpha:", |ui| {
            ui.label(if info.alpha { "yes" } else { "no" })
        });
        form_row(ui, "Colour space:", |ui| {
            let space = match app.current_color_space {
                Some(crate::image_loader::ColorSpace::Srgb) => "sRGB",
                Some(crate::image_loader::ColorSpace::Linear) => "Linear",
                Some(crate::image_loader::ColorSpace::Scrgb) => "scRGB (80-nit)",
                Some(crate::image_loader::ColorSpace::Pq) => "PQ (HDR10)",
                None => "-",
            };
            let hdr_presented = app
                .render_state
                .as_ref()
                .is_some_and(|state| state.linear_framebuffer);
            ui.label(if app.current_hdr && !hdr_presented {
                format!("{space} (HDR, tonemapped)")
            } else {
                space.to_string()
            });
        });
        if let Some(compression) = &info.dds_compression {
            form_row(ui, "Compression:", |ui| ui.label(compression));
        }
        if let Some(transfer) = &info.hdr_transfer {
            form_row(ui, "HDR transfer:", |ui| ui.label(transfer));
        }
        if let Some(peak) = info.hdr_peak_nits {
            form_row(ui, "HDR peak:", |ui| {
                ui.label(format!("{peak:.0} nits"))
            });
        }
        form_row(ui, "Frames:", |ui| ui.label(frames_label(app)));
    });
    ui.add_space(crate::ui::metrics::SECTION_GAP);
    crate::ui::widgets::settings_card(ui, "Metadata", |ui| {
        form_row(ui, "ICC profile:", |ui| {
            ui.label(present(info.metadata.icc.as_ref().map(Vec::len)))
        });
        form_row(ui, "XMP:", |ui| {
            ui.label(present(info.metadata.xmp.as_ref().map(Vec::len)))
        });
        form_row(ui, "IPTC:", |ui| {
            ui.label(present(info.metadata.iptc.as_ref().map(Vec::len)))
        });
        form_row(ui, "Exif:", |ui| {
            ui.label(present(info.metadata.exif.as_ref().map(Vec::len)));
        });
    });
    if let Some(block) = info.metadata.exif.as_ref() {
        let rows = crate::app::exif::parse(block);
        if rows.is_empty() {
            ui.label("Exif block unreadable.");
        } else {
            egui::CollapsingHeader::new(format!("Exif tags ({})", rows.len())).show(ui, |ui| {
                for (index, row) in rows.iter().enumerate() {
                    exif_row(ui, row, index % 2 == 1);
                }
            });
        }
    }

    refresh_button(ui)
}

fn pasted_section(ui: &mut egui::Ui, app: &PhotonApp) {
    form_row(ui, "Source:", |ui| {
        ui.label("Clipboard paste (not on disk)");
    });
    if let Some((w, h)) = app.image_dimensions {
        form_row(ui, "Dimensions:", |ui| {
            ui.label(format!("{w} × {h} px"));
        });
    }
    form_row(ui, "Colour space:", |ui| {
        ui.label(match app.current_color_space {
            Some(crate::image_loader::ColorSpace::Srgb) => "sRGB",
            Some(crate::image_loader::ColorSpace::Linear) => "Linear",
            Some(crate::image_loader::ColorSpace::Scrgb) => "scRGB (80-nit)",
            Some(crate::image_loader::ColorSpace::Pq) => "PQ (HDR10)",
            None => "-",
        });
    });
}

/// One label/value row. The value gets the remaining width, and a wrapped
/// value reports only its wrapped width back, so a long value cannot widen
/// the window beyond the width it already has.
fn form_row<R>(ui: &mut egui::Ui, label: &str, value: impl FnOnce(&mut egui::Ui) -> R) {
    ui.horizontal_top(|ui| {
        let label_width = crate::ui::metrics::INFO_LABEL_WIDTH
            .min((ui.available_width() - 3.0 * crate::ui::metrics::ITEM_GAP).max(24.0));
        cell(ui, label_width, |ui| {
            ui.label(label);
        });
        let value_width = ui.available_width().max(1.0);
        cell(ui, value_width, value);
    });
    ui.add_space(4.0);
}

/// Allocate a left-aligned cell of exactly `width`; content may overflow it.
fn cell<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::left_to_right(egui::Align::TOP),
        |ui| {
            ui.set_min_width(width);
            add(ui);
        },
    );
}

/// One Exif row. The IFD and tag columns are fixed width and the value wraps
/// in the rest; odd rows carry the same faint stripe as `Grid::striped`.
fn exif_row(ui: &mut egui::Ui, row: &crate::app::exif::ExifRow, striped: bool) {
    let mut frame = egui::Frame::new();
    if striped {
        frame = frame.fill(ui.visuals().faint_bg_color);
    }
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_top(|ui| {
            cell(ui, 44.0, |ui| ui.label(row.ifd));
            cell(ui, 132.0, |ui| wrapping_value(ui, row.tag.as_str()));
            let value_width = ui.available_width().max(1.0);
            cell(ui, value_width, |ui| {
                wrapping_value(ui, row.value.as_str());
            });
        });
    });
}

/// How many frames/layers the displayed image has: a flat image, a cubemap, a
/// texture array, or an animation.
fn frames_label(app: &PhotonApp) -> String {
    match app.displayed_image.as_ref() {
        None => "-".to_string(),
        Some(image) if image.is_animation() => {
            let state = match image.animation.as_ref() {
                Some(animation) if animation.incomplete => " (loading…)",
                Some(animation) if animation.truncated => " (truncated)",
                _ if app.animation_total.is_none() => " (decoding)",
                _ => "",
            };
            match app.animation_total {
                Some(total) => format!(
                    "{} frames (animated), {} shown{}",
                    total,
                    app.current_frame + 1,
                    state
                ),
                None => format!(
                    "frame {} (animated), total unknown{}",
                    app.current_frame + 1,
                    state
                ),
            }
        }
        Some(image) if image.is_cubemap => {
            format!("6 faces (cubemap), {} shown", app.current_layer + 1)
        }
        Some(image) if image.layer_count(app.current_frame) > 1 => format!(
            "{} layers, {} shown",
            image.layer_count(app.current_frame),
            app.current_layer + 1
        ),
        Some(_) => "1 (flat image)".to_string(),
    }
}

fn present(bytes: Option<usize>) -> String {
    match bytes {
        Some(n) => format!("present ({n} bytes)"),
        None => "none".to_string(),
    }
}

/// A value that wraps inside the available width. Label's plain wrap mode
/// breaks at word boundaries only, so an unbroken path or URL would still set
/// the window's minimum width; `break_anywhere` removes that floor.
fn wrapping_value(ui: &mut egui::Ui, text: impl Into<String>) {
    let mut job = egui::text::LayoutJob::single_section(
        text.into(),
        egui::TextFormat {
            font_id: egui::TextStyle::Body.resolve(ui.style()),
            color: ui.visuals().text_color(),
            ..Default::default()
        },
    );
    job.wrap.break_anywhere = true;
    ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Wrap));
}

fn refresh_button(ui: &mut egui::Ui) -> bool {
    ui.add_space(crate::ui::metrics::SECTION_GAP);
    ui.add(fluent_egui::winui::FluentButton::new("Refresh"))
        .clicked()
}

/// Render-check entry (see `ui::render_checks`), wrapped the same way the
/// native viewport wraps the body.
#[cfg(test)]
pub(crate) fn render_check_info_body(app: &mut PhotonApp, ui: &mut egui::Ui) {
    let _ = info_window_body(ui, app);
}
