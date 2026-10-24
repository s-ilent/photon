use crate::app;
use crate::app::texture_sidebar::{SubImageKind, ThumbKey, ThumbState};
use eframe::egui;

/// Panel id shared by the panel and its resize interaction (an egui
/// convention, not a public API: re-check it on an egui upgrade).
pub(crate) const PANEL_ID: &str = "texture-sidebar";

/// Inner padding around the thumbnail inside its card.
const CARD_PADDING: f32 = 8.0;

impl app::PhotonApp {
    /// The texture inspection sidebar body: one card per sub-image, stacked
    /// and scrollable. Visible cards request their thumbnail lazily.
    pub(crate) fn ui_texture_sidebar(&mut self, ui: &mut egui::Ui) {
        let cards = self.subimage_cards();
        if cards.is_empty() {
            let palette = app::theme::palette(ui.ctx());
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                ui.add_space(24.0);
                ui.label(
                    egui::RichText::new(if self.target_path.is_some() {
                        "No sub-images"
                    } else {
                        "No image"
                    })
                    .color(palette.subdued),
                );
            });
            return;
        }

        // Card max-height = sidebar width / 2 (design brief).
        let card_height = (ui.available_width() / 2.0).max(60.0);
        let thumb_box = egui::vec2(
            (ui.available_width() - 2.0 * CARD_PADDING).max(1.0),
            (card_height - 2.0 * CARD_PADDING).max(1.0),
        );
        let path = self.target_path.clone().unwrap_or_default();

        // Item spacing stays 0: every card fills exactly `card_height`.
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().show_rows(ui, card_height, cards.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in range {
                self.texture_sidebar_card(ui, &cards[row], card_height, thumb_box, &path);
            }
        });
    }

    /// One card: full-width hit area, sub-image centred, caption top-right.
    fn texture_sidebar_card(
        &mut self,
        ui: &mut egui::Ui,
        card: &app::texture_sidebar::SubImageCard,
        height: f32,
        thumb_box: egui::Vec2,
        path: &std::path::Path,
    ) {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());

        let palette = app::theme::palette(ui.ctx());
        let selected = self.card_selected(card);
        let fill = if selected {
            palette.accent
        } else if response.hovered() {
            palette.surface_hover
        } else {
            palette.surface
        };
        ui.painter().rect_filled(rect, 2.0, fill);

        let key = ThumbKey {
            path: path.to_path_buf(),
            kind: card.kind,
            index: card.index,
            layer: if card.kind == SubImageKind::Mip {
                self.current_layer
            } else {
                0
            },
        };

        // Thumbnail first, so the caption always reads on top of it.
        match self.thumb_state(&key) {
            Some(ThumbState::Ready(handle)) => {
                let [tw, th] = handle.size();
                if tw > 0 && th > 0 {
                    // Fit the card box; small mips upscale so they stay
                    // inspectable.
                    let scale = (thumb_box.x / tw as f32).min(thumb_box.y / th as f32);
                    let size = egui::vec2(tw as f32 * scale, th as f32 * scale);
                    let dst = egui::Rect::from_center_size(rect.center(), size);
                    ui.painter().image(
                        handle.id(),
                        dst,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
            }
            Some(ThumbState::Pending) => {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "loading\u{2026}",
                    egui::TextStyle::Small.resolve(ui.style()),
                    palette.subdued,
                );
            }
            Some(ThumbState::Failed) => {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "failed to decode",
                    egui::TextStyle::Small.resolve(ui.style()),
                    palette.subdued,
                );
            }
            None => {}
        }

        // Caption, top-right corner, drawn last.
        let font = egui::TextStyle::Small.resolve(ui.style());
        let text_color = if selected {
            palette.on_accent
        } else {
            palette.subdued
        };
        let galley = ui
            .painter()
            .layout_no_wrap(card.caption.clone(), font.clone(), text_color);
        let pos = egui::pos2(
            rect.right() - CARD_PADDING - galley.size().x,
            rect.top() + 6.0,
        );
        ui.painter()
            .galley(pos, galley, egui::Color32::TRANSPARENT);

        // The sub-image's resolution, bottom-left, same treatment as the
        // caption (mirrored offsets).
        let size_galley = ui.painter().layout_no_wrap(
            format!("{}x{}", card.size.0, card.size.1),
            font,
            text_color,
        );
        let size_pos = egui::pos2(
            rect.left() + CARD_PADDING,
            rect.bottom() - 6.0 - size_galley.size().y,
        );
        ui.painter()
            .galley(size_pos, size_galley, egui::Color32::TRANSPARENT);

        if response.clicked() {
            self.card_clicked(card);
        }
        // Lazy load: a card scrolled into view without pixels asks the worker.
        if self.thumb_state(&key).is_none() && self.thumbnail_slots_free() {
            self.request_thumbnail(key, thumb_box.x as u32, thumb_box.y as u32);
        }
    }
}
