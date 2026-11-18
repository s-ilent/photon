use crate::app;
use crate::app::icons;
use eframe::egui;

/// Panel id shared by the panel and its resize interaction. The resize
/// response lives at `<panel id>__resize` — an egui convention, not a public
/// API: re-check it on an egui upgrade.
pub(crate) const PANEL_ID: &str = "sidebar";

/// Minimum sidebar width in points; matches the panel's `min_size`.
pub(crate) const MIN_WIDTH: f32 = 200.0;

/// Clamp a persisted or captured sidebar width into the usable range. The
/// upper bound is half the window so a stale value cannot squeeze the canvas
/// away; a NaN width falls back to the minimum.
pub(crate) fn clamp_width(width: f32, window_width: f32) -> f32 {
    if width.is_nan() {
        return MIN_WIDTH;
    }
    let max = if window_width.is_finite() {
        (window_width * 0.5).max(MIN_WIDTH)
    } else {
        MIN_WIDTH
    };
    width.clamp(MIN_WIDTH, max)
}

impl app::PhotonApp {
    pub(crate) fn ui_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Sort:");
            fluent_egui::winui::fluent_combo_box("sort_mode", self.settings.sort_mode.label())
                .show_ui(ui, |ui| {
                    let before = self.settings.sort_mode;
                    for mode in [
                        app::SortMode::Alphabetical,
                        app::SortMode::AlphabeticalDesc,
                        app::SortMode::DateModified,
                        app::SortMode::DateModifiedOldest,
                        app::SortMode::FileSize,
                        app::SortMode::FileSizeSmallest,
                    ] {
                        crate::ui::widgets::combo_row(
                            ui,
                            &mut self.settings.sort_mode,
                            mode,
                            mode.label(),
                        );
                    }
                    if self.settings.sort_mode != before {
                        self.sort_images(self.settings.sort_mode);
                    }
                });
        });

        ui.separator();

        let num_images = self.images.len();
        let row_height = 28.0;

        let mut scroll_area = egui::ScrollArea::vertical();
        if self.scroll_to_target {
            let view_height = ui.available_height();
            let target_top = self.current_index as f32 * row_height;
            let scroll_offset = target_top - (view_height / 2.0) + (row_height / 2.0);
            scroll_area = scroll_area.vertical_scroll_offset(scroll_offset.max(0.0));
            self.scroll_to_target = false;
        }

        // Item spacing must stay 0: each row keeps the exact `row_height`
        // the scroll math assumes.
        ui.spacing_mut().item_spacing.y = 0.0;

        scroll_area.show_rows(ui, row_height, num_images, |ui, row_range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let align = self.settings.sidebar_align;
            for row in row_range {
                if sidebar_row(
                    ui,
                    &self.images[row],
                    row == self.current_index,
                    row_height,
                    align,
                ) {
                    self.current_index = row;
                    self.request_current();
                }
            }
        });
    }
}

/// One sidebar entry: a full-width hit area with the filetype icon and a
/// middle-elided file name, aligned to the configured side. Returns true when
/// the entry was clicked.
fn sidebar_row(
    ui: &mut egui::Ui,
    path: &std::path::Path,
    is_selected: bool,
    row_height: f32,
    align: app::Side,
) -> bool {
    let response = ui
        .allocate_response(
            egui::vec2(ui.available_width(), row_height),
            egui::Sense::click(),
        )
        .on_hover_text(path.display().to_string());

    let palette = app::theme::palette(ui.ctx());
    let fill = if is_selected {
        Some(palette.accent)
    } else if response.hovered() {
        Some(palette.surface_hover)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(response.rect, 0.0, fill);
    }

    let text_color = if is_selected {
        palette.on_accent
    } else {
        palette.fg
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let max_width = (response.rect.width() - 16.0).max(0.0);
    let prefix = format!("{}  ", icons::text(file_type_icon(path)));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let text = middle_elide(&name, max_width, &prefix, |candidate| {
        ui.painter()
            .layout_no_wrap(candidate, font.clone(), text_color)
            .size()
            .x
    });

    let galley = ui
        .painter()
        .layout_no_wrap(format!("{prefix}{text}"), font, text_color);
    let x = match align {
        app::Side::Right => response.rect.right() - 8.0 - galley.size().x,
        app::Side::Left => response.rect.left() + 8.0,
    };
    let pos = egui::pos2(x, response.rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(pos, galley, egui::Color32::TRANSPARENT);

    response.clicked()
}

/// macOS-style middle elision: keep the head and tail of `name` with an
/// ellipsis between until the composed `prefix + name` line fits `max_width`
/// (measured by `width_of`). Binary search over the kept-character count, so
/// a pathological name costs a handful of layout calls.
fn middle_elide(
    name: &str,
    max_width: f32,
    prefix: &str,
    mut width_of: impl FnMut(String) -> f32,
) -> String {
    if width_of(format!("{prefix}{name}")) <= max_width {
        return name.to_owned();
    }
    let chars: Vec<char> = name.chars().collect();
    let build = |keep: usize| -> String {
        let head = keep / 2;
        let tail = keep - head;
        let mut out: String = chars[..head].iter().collect();
        out.push('\u{2026}');
        out.extend(chars[chars.len() - tail..].iter());
        out
    };

    let mut lo = 0usize;
    let mut hi = chars.len();
    let mut best = String::from("\u{2026}");
    while lo <= hi {
        let keep = (lo + hi) / 2;
        let candidate = build(keep);
        if width_of(format!("{prefix}{candidate}")) <= max_width {
            best = candidate;
            lo = keep + 1;
        } else if keep == 0 {
            break;
        } else {
            hi = keep - 1;
        }
    }
    best
}

/// Fluent filetype glyphs where they exist, a generic document otherwise.
/// Compressed GPU textures and HDR sources get their own category glyphs so a
/// mixed folder reads at a glance.
fn file_type_icon(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "FileImage",
        Some("jpg") | Some("jpeg") => "FilePhoto",
        Some("dds") => "FileLayers",
        Some("hdr") | Some("exr") => "FileHdr",
        _ => "FileGeneric",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A monospace-ish measurer: every char is 10 wide, the prefix 20.
    fn measurer() -> impl FnMut(String) -> f32 {
        |text: String| text.chars().count() as f32 * 10.0 + 10.0 // + padding
    }

    #[test]
    fn short_names_pass_through() {
        let mut width_of = measurer();
        // prefix + name is 8 chars: 80 + 10 padding = 90 wide, fits 100.
        assert_eq!(
            middle_elide("a.png", 100.0, "\u{f115}  ", &mut width_of),
            "a.png"
        );
    }

    #[test]
    fn long_names_keep_head_and_tail_with_an_ellipsis() {
        let mut width_of = measurer();
        let name = "abcdefghij".repeat(4); // 40 chars: 400 wide + prefix/padding
        let elided = middle_elide(&name, 120.0, "P  ", &mut width_of);
        assert!(elided.contains('\u{2026}'));
        assert!(elided.starts_with('a'), "keeps the head: {elided}");
        assert!(elided.ends_with('j'), "keeps the tail: {elided}");
        // The result actually fits: prefix (3) + elided + padding <= 12 chars.
        assert!(format!("P  {elided}").chars().count() * 10 + 10 <= 120);
    }

    #[test]
    fn a_hopeless_name_elides_to_the_ellipsis() {
        let mut width_of = measurer();
        let elided = middle_elide("abcdef", 15.0, "", &mut width_of);
        assert_eq!(elided, "\u{2026}");
    }

    #[test]
    fn width_clamp_keeps_the_sidebar_usable() {
        // Below the minimum.
        assert_eq!(clamp_width(120.0, 1024.0), MIN_WIDTH);
        // A normal width passes through.
        assert_eq!(clamp_width(300.0, 1024.0), 300.0);
        // Above half the window.
        assert_eq!(clamp_width(900.0, 1024.0), 512.0);
        // A window narrower than twice the minimum still allows the minimum.
        assert_eq!(clamp_width(300.0, 300.0), MIN_WIDTH);
        // Non-finite values fall back to something usable.
        assert_eq!(clamp_width(f32::NAN, 1024.0), MIN_WIDTH);
        assert_eq!(clamp_width(f32::INFINITY, 1024.0), 512.0);
        assert_eq!(clamp_width(300.0, f32::NAN), MIN_WIDTH);
    }

    #[test]
    fn file_type_icon_maps_extensions_and_lowercases() {
        assert_eq!(file_type_icon(std::path::Path::new("a.png")), icons::FILE_PNG);
        assert_eq!(file_type_icon(std::path::Path::new("a.PNG")), icons::FILE_PNG);
        assert_eq!(file_type_icon(std::path::Path::new("a.jpg")), icons::FILE_JPG);
        assert_eq!(file_type_icon(std::path::Path::new("a.JPEG")), icons::FILE_JPG);
        assert_eq!(file_type_icon(std::path::Path::new("a.dds")), icons::CUBE);
        assert_eq!(file_type_icon(std::path::Path::new("a.hdr")), icons::SUN_HORIZON);
        assert_eq!(file_type_icon(std::path::Path::new("a.EXR")), icons::SUN_HORIZON);
        assert_eq!(file_type_icon(std::path::Path::new("a.webp")), icons::FILE);
        assert_eq!(file_type_icon(std::path::Path::new("noext")), icons::FILE);
    }
}
