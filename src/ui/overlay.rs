use crate::app::{PhotonApp, StatusOverlay, theme};
use eframe::egui;

impl PhotonApp {
    pub(crate) fn ui_status_overlay(&mut self, ctx: &egui::Context, state: StatusOverlay) {
        let palette = theme::palette(ctx);
        egui::Area::new(egui::Id::unique("status_overlay"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            // Background order: above the canvas, below tool windows — the
            // overlay must never sit on top of an open window.
            .order(egui::Order::Background)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| match state {
                    StatusOverlay::NoImages => {
                        // Startup: no folder yet. The canvas is the product —
                        // the menu and toolbar Open… lead in; no button here.
                        ui.add(overlay_label("No images loaded.", palette.subdued));
                    }
                    StatusOverlay::FolderEmpty => {
                        // The opened folder emptied under the user.
                        ui.add(overlay_label("No images loaded.", palette.subdued));
                        ui.add_space(12.0);
                        if ui.button("Open folder…").clicked() {
                            self.open_folder();
                        }
                    }
                    StatusOverlay::Loading(msg) => {
                        ui.add(
                            fluent_egui::winui::ProgressRing::new(None)
                                .size(crate::ui::metrics::OVERLAY_ICON),
                        );
                        ui.add_space(8.0);
                        ui.add(overlay_label(&msg, palette.fg));
                    }
                    StatusOverlay::Error(err) => {
                        crate::ui::widgets::mark_error(ui, palette.error, 32.0);
                        ui.add_space(8.0);
                        ui.add(overlay_label(&format!("Error: {}", err), palette.error));
                    }
                    StatusOverlay::UnsupportedFormat(filename) => {
                        crate::ui::widgets::mark_question(ui, palette.warning);
                        ui.add_space(8.0);
                        ui.add(overlay_label(
                            &format!("Unsupported format: {}", filename),
                            palette.warning,
                        ));
                    }
                    StatusOverlay::DirectoryGone(name) => {
                        ui.label(egui::RichText::new(icons::FOLDER_MINUS).size(32.0));
                        ui.add_space(8.0);
                        ui.add(overlay_label(
                            &format!("Folder no longer available: {}", name),
                            palette.warning,
                        ));
                    }
                });
            });
    }

    pub(crate) fn loading_text(&self) -> String {
        if let Some(p) = &self.target_path {
            format!(
                "Loading {}…",
                p.file_name().unwrap_or_default().to_string_lossy()
            )
        } else {
            "Loading…".to_string()
        }
    }
}

/// The large centred line under an overlay icon (or spinner).
fn overlay_label(text: &str, color: egui::Color32) -> egui::Label {
    egui::Label::new(
        egui::RichText::new(text)
            .strong()
            .size(crate::ui::metrics::OVERLAY_LABEL)
            .color(color),
    )
    .wrap_mode(egui::TextWrapMode::Extend)
}
