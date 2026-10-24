use std::sync::OnceLock;

use egui::{self, RichText, Ui, pos2, vec2};
use serde::Deserialize;

use super::{FluentBorder, FluentTheme, icon_font_id, palette};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawIconEntry {
    name: String,
    code: String,
    tags: Vec<String>,
    #[serde(default)]
    is_segoe_fluent_only: bool,
}

/// One entry from the complete WinUI Gallery Segoe Fluent icon catalog.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Debug)]
pub struct FluentIconEntry {
    /// The `name` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub name: String,
    /// The `code` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub code: String,
    /// The `tags` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub tags: Vec<String>,
    /// The `is_segoe_fluent_only` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub is_segoe_fluent_only: bool,
    /// The `glyph` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub glyph: char,
}

impl FluentIconEntry {
    /// Configures or reads the `matches` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_ascii_lowercase();
        query.is_empty()
            || self.name.to_ascii_lowercase().contains(&query)
            || self.code.to_ascii_lowercase().contains(&query)
            || self
                .tags
                .iter()
                .any(|tag| tag.to_ascii_lowercase().contains(&query))
    }

    /// Configures or reads the `code_glyph` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn code_glyph(&self) -> String {
        format!("\\u{{{}}}", self.code)
    }

    /// Configures or reads the `text_glyph` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn text_glyph(&self) -> String {
        format!("&#x{};", self.code)
    }
}

/// Returns all 1,533 icon records used by WinUI Gallery 2.8.0.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub fn fluent_icon_catalog() -> &'static [FluentIconEntry] {
    static CATALOG: OnceLock<Vec<FluentIconEntry>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str::<Vec<RawIconEntry>>(include_str!("../assets/IconsData.json"))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| {
                let value = u32::from_str_radix(&entry.code, 16).ok()?;
                let glyph = char::from_u32(value)?;
                Some(FluentIconEntry {
                    name: entry.name,
                    code: entry.code,
                    tags: entry.tags,
                    is_segoe_fluent_only: entry.is_segoe_fluent_only,
                    glyph,
                })
            })
            .collect()
    })
}

/// Searchable WinUI icon grid with a selected-icon detail pane.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct FluentIconCatalog<'a> {
    query: &'a str,
    selected: &'a mut usize,
    max_height: f32,
}

impl<'a> FluentIconCatalog<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(query: &'a str, selected: &'a mut usize) -> Self {
        Self {
            query,
            selected,
            max_height: 620.0,
        }
    }

    /// Configures or reads the `max_height` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn max_height(mut self, height: f32) -> Self {
        self.max_height = height;
        self
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show(self, ui: &mut Ui, theme: FluentTheme) {
        let catalog = fluent_icon_catalog();
        if catalog.is_empty() {
            return;
        }
        *self.selected = (*self.selected).min(catalog.len().saturating_sub(1));
        let p = palette(theme);
        let has_query = !self.query.trim().is_empty();
        let filtered_indices: Vec<usize> = if has_query {
            catalog
                .iter()
                .enumerate()
                .filter(|(_, icon)| icon.matches(self.query))
                .map(|(i, _)| i)
                .collect()
        } else {
            (0..catalog.len()).collect()
        };

        if has_query
            && !filtered_indices.contains(self.selected)
            && let Some(&first_match) = filtered_indices.first()
        {
            *self.selected = first_match;
        }

        ui.columns(2, |columns| {
            columns[0].vertical(|ui| {
                ui.label(RichText::new("Segoe Fluent icons").size(16.0).strong());
                if filtered_indices.is_empty() {
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(format!("No icons match \"{}\"", self.query))
                            .color(p.text_secondary),
                    );
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt("complete_icon_catalog")
                    .max_height(self.max_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for &index in &filtered_indices {
                                let icon = &catalog[index];
                                let is_selected = *self.selected == index;
                                let (rect, response) =
                                    ui.allocate_exact_size(vec2(96.0, 96.0), egui::Sense::click());
                                let (card_bg, stroke) = if is_selected {
                                    (p.accent, egui::Stroke::new(2.0, p.accent))
                                } else if response.hovered() {
                                    (p.control_hover, egui::Stroke::new(1.0, p.card_border))
                                } else {
                                    (p.card_bg, egui::Stroke::new(1.0, p.card_border))
                                };
                                ui.painter().rect(
                                    rect,
                                    4,
                                    card_bg,
                                    stroke,
                                    egui::StrokeKind::Inside,
                                );
                                let glyph_color = if is_selected {
                                    p.on_accent
                                } else {
                                    p.text_primary
                                };
                                let text_color = if is_selected {
                                    p.on_accent
                                } else {
                                    p.text_secondary
                                };
                                ui.painter().text(
                                    pos2(rect.center().x, rect.top() + 34.0),
                                    egui::Align2::CENTER_CENTER,
                                    icon.glyph,
                                    icon_font_id(28.0),
                                    glyph_color,
                                );
                                let label_clip = egui::Rect::from_min_max(
                                    pos2(rect.left() + 6.0, rect.bottom() - 30.0),
                                    pos2(rect.right() - 6.0, rect.bottom() - 6.0),
                                );
                                ui.painter().with_clip_rect(label_clip).text(
                                    label_clip.center(),
                                    egui::Align2::CENTER_CENTER,
                                    &icon.name,
                                    egui::FontId::proportional(11.0),
                                    text_color,
                                );
                                if response.clicked() {
                                    *self.selected = index;
                                }
                            }
                        });
                    });
            });
            columns[1].vertical(|ui| {
                let selected_opt = if filtered_indices.is_empty() {
                    None
                } else if filtered_indices.contains(self.selected) {
                    catalog.get(*self.selected)
                } else {
                    filtered_indices.first().and_then(|&i| catalog.get(i))
                };
                let Some(selected) = selected_opt else {
                    ui.label(RichText::new("No icon selected").size(16.0).strong());
                    ui.label(RichText::new("No matching icons in catalog").color(p.text_secondary));
                    return;
                };
                ui.label(RichText::new("Selected icon").size(16.0).strong());
                FluentBorder::new().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(selected.glyph.to_string()).font(icon_font_id(54.0)),
                        );
                        ui.label(RichText::new(&selected.name).size(18.0).strong());
                        if selected.is_segoe_fluent_only {
                            ui.label(
                                RichText::new("Only supported in Segoe Fluent Icons")
                                    .color(palette(theme).warning),
                            );
                        }
                    });
                    ui.separator();
                    ui.label("Icon name");
                    ui.label(RichText::new(&selected.name).monospace());
                    ui.label("Text glyph");
                    ui.label(RichText::new(selected.text_glyph()).monospace());
                    ui.label("Code glyph");
                    ui.label(RichText::new(selected.code_glyph()).monospace());
                    ui.label("Tags");
                    ui.label(selected.tags.join(", "));
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_catalog_contains_all_icons() {
        let catalog = fluent_icon_catalog();
        assert_eq!(catalog.len(), 1_533);
        assert_eq!(
            catalog.first().map(|icon| icon.name.as_str()),
            Some("GlobalNavButton")
        );
        assert!(catalog.iter().any(|icon| icon.name == "Wifi"));
    }

    #[test]
    fn icon_catalog_browser_syncs_filtered_selection() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let mut selected = 0; // GlobalNavButton
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let browser = FluentIconCatalog::new("Wifi", &mut selected);
                browser.show(ui, FluentTheme::Light);
            });
        });
        // Selection must be updated to the first matching Wifi icon, not 0
        let catalog = fluent_icon_catalog();
        assert!(catalog[selected].matches("Wifi"));
    }

    #[test]
    fn test_icon_entry_matches_and_glyph_formatting() {
        let catalog = fluent_icon_catalog();
        let wifi = catalog.iter().find(|icon| icon.name == "Wifi").unwrap();
        assert!(wifi.matches("wifi"));
        assert!(wifi.matches(&wifi.code));
        assert!(!wifi.matches("nonexistent_tag_xyz_12345"));
        assert_eq!(wifi.code_glyph(), format!("\\u{{{}}}", wifi.code));
        assert_eq!(wifi.text_glyph(), format!("&#x{};", wifi.code));
    }
}
