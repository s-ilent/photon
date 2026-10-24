//! Small shared chrome widgets: keycaps for shortcut hints and chips for
//! compact state readouts. Both draw only palette tokens, so they stay
//! legible in every theme.

use crate::app::theme::{self, Palette};
use eframe::egui;

const KEYCAP_PAD_X: f32 = 4.0;
const KEYCAP_PAD_Y: f32 = 1.0;
const KEYCAP_GAP: f32 = 3.0;
const KEYCAP_RADIUS: u8 = 3;

/// Split a formatted shortcut into one key per cap. egui formats chords as
/// `Ctrl+Shift+Z`; a single key (F11, Space) yields one part.
pub(crate) fn shortcut_parts(text: &str) -> impl Iterator<Item = &str> {
    text.split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
}

/// The slightly reduced font every cap uses.
fn keycap_font(ui: &egui::Ui) -> egui::FontId {
    let body = egui::TextStyle::Body.resolve(ui.style()).size;
    egui::FontId::proportional((body - 2.0).max(9.0))
}

fn keycap_height(ui: &egui::Ui, font: &egui::FontId) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap("X".to_owned(), font.clone(), egui::Color32::WHITE);
    galley.size().y + 2.0 * KEYCAP_PAD_Y
}

fn keycap_width(ui: &egui::Ui, key: &str, font: &egui::FontId) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(key.to_owned(), font.clone(), egui::Color32::WHITE);
    galley.size().x + 2.0 * KEYCAP_PAD_X
}

/// Size of the whole cap row for `text`; zero when it has no parts.
pub(crate) fn keycap_row_size(ui: &egui::Ui, text: &str) -> egui::Vec2 {
    let font = keycap_font(ui);
    let mut width = 0.0;
    let mut count = 0;
    for part in shortcut_parts(text) {
        width += keycap_width(ui, part, &font);
        count += 1;
    }
    if count == 0 {
        return egui::Vec2::ZERO;
    }
    egui::vec2(
        width + KEYCAP_GAP * (count - 1) as f32,
        keycap_height(ui, &font),
    )
}

fn draw_cap(
    ui: &egui::Ui,
    rect: egui::Rect,
    key: &str,
    font: &egui::FontId,
    color: egui::Color32,
    palette: &Palette,
) {
    let radius = egui::CornerRadius::same(KEYCAP_RADIUS);
    ui.painter().rect_filled(rect, radius, palette.surface);
    ui.painter().rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0_f32, palette.stroke),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        key,
        font.clone(),
        color,
    );
}

/// Paint right-aligned caps inside `rect` (the menu button's reserved atom
/// rect). Disabled rows fade their text.
pub(crate) fn paint_keycaps(ui: &egui::Ui, rect: egui::Rect, text: &str, enabled: bool) {
    let palette = theme::palette(ui.ctx());
    let font = keycap_font(ui);
    let color = if enabled {
        palette.fg
    } else {
        palette.fg.gamma_multiply(0.5)
    };
    let height = keycap_height(ui, &font);
    let mut x = rect.right() - keycap_row_size(ui, text).x;
    for part in shortcut_parts(text) {
        let width = keycap_width(ui, part, &font);
        let cap = egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - height * 0.5),
            egui::vec2(width, height),
        );
        draw_cap(ui, cap, part, &font, color, &palette);
        x += width + KEYCAP_GAP;
    }
}

/// Lay a cap row out in the normal widget flow (the Shortcuts table's
/// binding column).
pub(crate) fn keycap_row(ui: &mut egui::Ui, text: &str) {
    let palette = theme::palette(ui.ctx());
    let font = keycap_font(ui);
    let height = keycap_height(ui, &font);
    let color = if ui.is_enabled() {
        palette.fg
    } else {
        palette.fg.gamma_multiply(0.5)
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = KEYCAP_GAP;
        for part in shortcut_parts(text) {
            let width = keycap_width(ui, part, &font);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
            draw_cap(ui, rect, part, &font, color, &palette);
        }
    });
}

/// A menu item with its shortcut rendered as right-aligned keycaps. The caps
/// occupy a custom atom so the button sizes itself around them; without a
/// shortcut this is a plain button.
pub(crate) fn menu_shortcut_item(
    ui: &mut egui::Ui,
    label: &str,
    shortcut: Option<&str>,
    enabled: bool,
) -> egui::Response {
    let Some(shortcut) = shortcut.filter(|text| !text.is_empty()) else {
        return ui.add_enabled(enabled, egui::Button::new(label));
    };
    let id = egui::IdSalt::new(("menu_keycaps", label, shortcut));
    let layout = ui
        .add_enabled_ui(enabled, |ui| {
            egui::Button::new(label)
                .right_text(egui::Atom::custom(id, keycap_row_size(ui, shortcut)))
                .atom_ui(ui)
        })
        .inner;
    if let Some(rect) = layout.rect(id) {
        paint_keycaps(ui, rect, shortcut, enabled);
    }
    layout.response
}

/// A compact state readout: rounded, token-bordered, subdued text. Callers
/// attach the hover explanation.
pub(crate) fn chip(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let palette = theme::palette(ui.ctx());
    let size = (egui::TextStyle::Body.resolve(ui.style()).size - 1.0).max(9.0);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0_f32, palette.stroke))
        .corner_radius(egui::CornerRadius::same(7))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(size).color(palette.subdued));
        })
        .response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_parts_splits_chords() {
        assert_eq!(
            shortcut_parts("Ctrl+Shift+Z").collect::<Vec<_>>(),
            vec!["Ctrl", "Shift", "Z"]
        );
        assert_eq!(shortcut_parts("F11").collect::<Vec<_>>(), vec!["F11"]);
        assert!(shortcut_parts("").next().is_none());
    }
}

/// A checkbox in the Fluent visual language: 20 px rounded box, accent fill
/// with the Fluent checkmark glyph, caption at the live body font and
/// wrapping at the available width (the vendored FluentCheckBox hardcodes a
/// 14 pt no-wrap label and fixed row height, which Photon's forms and
/// font-size setting cannot use). Draws only palette tokens.
pub(crate) fn checkbox(ui: &mut egui::Ui, checked: &mut bool, caption: &str) -> egui::Response {
    let palette = theme::palette(ui.ctx());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = ui.visuals().widgets.inactive.fg_stroke.color;
    let galley = ui.painter().layout_job(egui::text::LayoutJob::simple(
        caption.to_owned(),
        font,
        color,
        ui.available_width(),
    ));
    let box_side = 20.0;
    let height = galley
        .size()
        .y
        .max(box_side)
        .max(ui.spacing().interact_size.y);
    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(28.0 + galley.size().x + 4.0, height),
        egui::Sense::click(),
    );
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let selected = *checked;
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), selected, caption)
    });
    let box_center = egui::pos2(rect.left() + 10.0, rect.center().y);
    let box_rect = egui::Rect::from_center_size(box_center, egui::vec2(box_side, box_side));
    let (fill, stroke) = if selected {
        (palette.accent, palette.accent)
    } else {
        (palette.surface, palette.stroke)
    };
    ui.painter().rect(
        box_rect,
        3.0,
        fill,
        egui::Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    if selected {
        ui.painter().text(
            box_rect.center(),
            egui::Align2::CENTER_CENTER,
            fluent_egui::winui::FluentIcon::Check.glyph(),
            egui::FontId::proportional(14.0),
            palette.on_accent,
        );
    }
    let text_pos = egui::pos2(rect.left() + 28.0, rect.center().y);
    ui.painter().galley(text_pos, galley, color);
    response
}

/// One Fluent combo popup row: the accent selection bar over the item, click
/// selects (and closes the popup). For `T: Copy` enum options.
pub(crate) fn combo_row<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    current: &mut T,
    value: T,
    label: impl Into<String>,
) {
    if fluent_egui::winui::combo_option(ui, label, *current == value).clicked() {
        *current = value;
        ui.close();
    }
}
