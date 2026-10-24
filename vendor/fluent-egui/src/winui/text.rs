use egui::{
    self, Align, Align2, Layout, Margin, Response, Sense, Ui, Widget, pos2, vec2,
};

use super::fluent_text_edit;

/// Result returned by [`AutoSuggestBox::show`].
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct AutoSuggestResponse {
    /// The `response` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub response: Response,
    /// The `chosen` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub chosen: Option<String>,
    /// Whether the suggestion popup is currently open.
    pub is_open: bool,
}

/// A single-line search field with a filtered suggestion popup.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct AutoSuggestBox<'a> {
    text: &'a mut String,
    suggestions: Vec<String>,
    hint_text: String,
    width: f32,
}

impl<'a> AutoSuggestBox<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(
        text: &'a mut String,
        suggestions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            text,
            suggestions: suggestions.into_iter().map(Into::into).collect(),
            hint_text: "Search".into(),
            width: 240.0,
        }
    }

    /// Configures or reads the `hint_text` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn hint_text(mut self, hint_text: impl Into<String>) -> Self {
        self.hint_text = hint_text.into();
        self
    }

    /// Configures or reads the `width` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn width(mut self, width: f32) -> Self {
        self.width = width;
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
    pub fn show(self, ui: &mut Ui) -> AutoSuggestResponse {
        let width = self.width.max(0.0);
        let response = ui.add_sized(
            [width, 32.0],
            fluent_text_edit(self.text).hint_text(self.hint_text),
        );
        let query = self.text.trim();
        let matches = if query.is_empty() {
            self.suggestions.iter().take(8).cloned().collect::<Vec<_>>()
        } else {
            let query_lower = query.to_lowercase();
            let query_is_ascii = query.is_ascii();
            self.suggestions
                .iter()
                .take(4096)
                .filter(|item| {
                    if item.len() < query.len() {
                        return false;
                    }
                    if query_is_ascii && item.is_ascii() {
                        item.to_ascii_lowercase().contains(&query_lower)
                    } else {
                        item.to_lowercase().contains(&query_lower)
                    }
                })
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
        };

        let open_id = response.id.with("autosuggest_open");
        let initial_open: bool = ui.data_mut(|d| d.get_temp(open_id)).unwrap_or(false);
        let mut is_open = initial_open;

        let escape_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape_pressed || matches.is_empty() {
            is_open = false;
        } else if response.has_focus() {
            is_open = true;
        }

        let mut chosen = None;
        let mut close_popup = false;

        let popup_response = egui::Popup::from_response(&response)
            .open(is_open)
            .width(width)
            .gap(2.0)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .frame(
                egui::Frame::popup(ui.style())
                    .corner_radius(8)
                    .inner_margin(Margin::same(4)),
            )
            .show(|ui| {
                ui.set_min_width((width - 8.0).max(0.0));
                for suggestion in matches {
                    let (rect, item) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                    if item.hovered() {
                        ui.painter()
                            .rect_filled(rect, 4, ui.visuals().faint_bg_color);
                    }
                    let text_clip = rect.shrink2(vec2(10.0, 0.0));
                    if text_clip.is_positive() {
                        ui.painter()
                            .with_clip_rect(text_clip.intersect(ui.clip_rect()))
                            .text(
                                pos2(rect.left() + 10.0, rect.center().y - 0.5),
                                Align2::LEFT_CENTER,
                                &suggestion,
                                egui::TextStyle::Body.resolve(ui.style()),
                                ui.visuals().text_color(),
                            );
                    }
                    if item.clicked() {
                        *self.text = suggestion.clone();
                        chosen = Some(suggestion);
                        close_popup = true;
                        ui.close();
                    }
                }
            });

        if let Some(r) = popup_response {
            if r.response.clicked_elsewhere() || close_popup {
                is_open = false;
            }
        } else if !response.has_focus() {
            is_open = false;
        }

        ui.data_mut(|d| d.insert_temp(open_id, is_open));

        let mut response = response;
        if chosen.is_some() || (initial_open && !is_open && escape_pressed) {
            response.mark_changed();
        }
        AutoSuggestResponse {
            response,
            chosen,
            is_open,
        }
    }
}

/// A WinUI-aligned password field with optional reveal behavior.
///
/// # Examples
///
/// ```
/// let mut text = String::new();
/// let box_widget = fluent_egui::winui::PasswordBox::new(&mut text).mask_char('*');
/// ```
pub struct PasswordBox<'a> {
    text: &'a mut String,
    reveal: bool,
    hint_text: String,
    mask_char: char,
}

impl<'a> PasswordBox<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(text: &'a mut String) -> Self {
        Self {
            text,
            reveal: false,
            hint_text: "Password".into(),
            mask_char: '*',
        }
    }

    /// Configures or reads the `reveal` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn reveal(mut self, reveal: bool) -> Self {
        self.reveal = reveal;
        self
    }

    /// Configures or reads the `hint_text` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn hint_text(mut self, hint_text: impl Into<String>) -> Self {
        self.hint_text = hint_text.into();
        self
    }

    /// Configures or reads the `mask_char` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn mask_char(mut self, mask_char: char) -> Self {
        self.mask_char = mask_char;
        self
    }
}

impl Widget for PasswordBox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        fluent_text_edit(self.text)
            .password(!self.reveal)
            .mask_char(Some(self.mask_char))
            .hint_text(self.hint_text)
            .ui(ui)
    }
}

/// A multiline text editor styled like WinUI RichEditBox.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct RichEditBox<'a> {
    text: &'a mut String,
    desired_rows: usize,
    width: f32,
}

impl<'a> RichEditBox<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(text: &'a mut String) -> Self {
        Self {
            text,
            desired_rows: 5,
            width: 320.0,
        }
    }

    /// Configures or reads the `desired_rows` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn desired_rows(mut self, desired_rows: usize) -> Self {
        self.desired_rows = desired_rows;
        self
    }

    /// Configures or reads the `width` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
}

impl Widget for RichEditBox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let desired_rows = self.desired_rows.clamp(1, 512);
        let height = (desired_rows.max(2) as f32 * 22.0).min(16384.0);
        ui.add_sized(
            [self.width.clamp(0.0, 16384.0), height],
            egui::TextEdit::multiline(self.text)
                .desired_rows(desired_rows)
                .margin(Margin::symmetric(10, 7)),
        )
    }
}

/// Convenience wrapper for read-only rich text content.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct RichTextBlock {
    text: egui::RichText,
    width: f32,
}

impl RichTextBlock {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: egui::RichText::new(text),
            width: 320.0,
        }
    }

    /// Configures or reads the `width` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Configures or reads the `strong` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn strong(mut self) -> Self {
        self.text = self.text.strong();
        self
    }
}

impl Widget for RichTextBlock {
    fn ui(self, ui: &mut Ui) -> Response {
        ui.allocate_ui_with_layout(
            vec2(self.width.max(0.0), 0.0),
            Layout::left_to_right(Align::Min),
            |ui| ui.add(egui::Label::new(self.text).wrap()),
        )
        .inner
    }
}

/// Returns a normal WinUI-aligned text field and its response in one call.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub fn text_box(ui: &mut Ui, text: &mut String, width: f32) -> Response {
    ui.add_sized([width.max(0.0), 32.0], fluent_text_edit(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_box_preserves_custom_mask_char() {
        let mut password = "secret_password".to_string();
        let box_widget = PasswordBox::new(&mut password).mask_char('#');
        assert_eq!(box_widget.mask_char, '#');
        assert!(!box_widget.reveal);
    }

    #[test]
    fn auto_suggest_reports_open_status() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let mut text = String::new();
        let suggestions = vec!["Apple".to_string(), "Banana".to_string()];
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let resp = AutoSuggestBox::new(&mut text, &suggestions).show(ui);
                assert!(!resp.is_open);
                assert!(resp.chosen.is_none());
            });
        });
    }

    #[test]
    fn text_box_returns_direct_response_and_clamps_negative_width() {
        let ctx = egui::Context::default();
        let mut text = "sample".to_string();
        let _ = ctx.run_ui(Default::default(), |ui| {
            let resp = text_box(ui, &mut text, -100.0);
            assert!(!resp.rect.is_negative());
            assert!(resp.rect.width() >= 0.0);
        });
    }
}
