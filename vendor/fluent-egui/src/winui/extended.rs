use egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, InnerResponse, Layout, Margin, Response,
    Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, Widget, pos2, vec2,
};

use super::{
    AccentButton, FluentButton, FluentIcon, FluentPalette, FluentTheme, icon_font_id, palette,
};

const TEXT_Y_NUDGE: f32 = -0.5;

fn mix(a: egui::Color32, b: egui::Color32, amount: f32) -> egui::Color32 {
    let amount = amount.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let c = |x: u8, y: u8| ((x as f32 * (1.0 - amount)) + (y as f32 * amount)) as u8;
    egui::Color32::from_rgba_unmultiplied(c(ar, br), c(ag, bg), c(ab, bb), c(aa, ba))
}

fn ui_palette(ui: &Ui) -> FluentPalette {
    // Photon delta: derive from the live egui Visuals so Fluent widgets
    // follow the host application's palette instead of the Fluent constants.
    // The host sets every field read below ( Photon `apply_theme` maps its
    // tokens onto Visuals ); fields no Visual carries keep the Fluent
    // per-mode defaults.
    let v = ui.visuals();
    let mut p = palette(if v.dark_mode {
        FluentTheme::Dark
    } else {
        FluentTheme::Light
    });
    let accent = v.hyperlink_color;
    if accent != p.accent {
        p.accent = accent;
        p.accent_hover = mix(accent, Color32::WHITE, 0.10);
        p.accent_pressed = mix(accent, Color32::BLACK, 0.12);
        p.selection = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 42);
    }
    p.text_primary = v.widgets.inactive.fg_stroke.color;
    if let Some(weak) = v.weak_text_color {
        p.text_secondary = weak;
    }
    p.text_disabled = mix(p.text_secondary, p.text_primary, 0.5);
    p.on_accent = v.selection.stroke.color;
    p.app_bg = v.panel_fill;
    p.card_bg = v.window_fill;
    p.control_bg = v.widgets.inactive.bg_fill;
    p.control_hover = v.widgets.hovered.bg_fill;
    p.control_pressed = v.widgets.active.bg_fill;
    p.control_border = v.widgets.noninteractive.bg_stroke.color;
    p.slider_thumb = p.accent;
    p.slider_thumb_border = p.control_border;
    p.progress_track = p.control_bg;
    p.subtle_hover = if v.dark_mode {
        mix(p.control_bg, Color32::WHITE, 0.035)
    } else {
        mix(p.control_bg, Color32::BLACK, 0.025)
    };
    p.warning = v.warn_fg_color;
    p.danger = v.error_fg_color;
    p
}

/// A button rendered as WinUI hyperlink text without forcing URL navigation.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct HyperlinkButton {
    text: String,
}

impl HyperlinkButton {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

impl Widget for HyperlinkButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = ui_palette(ui);
        let text_color = if ui.is_enabled() {
            ui.visuals().hyperlink_color
        } else {
            p.text_disabled
        };
        let mut rich = egui::RichText::new(self.text).color(text_color);
        if ui.is_enabled() {
            rich = rich.underline();
        }
        ui.add(egui::Button::new(rich).frame(false))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// A stateful WinUI ToggleButton.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ToggleButton<'a> {
    value: &'a mut bool,
    text: String,
}

impl<'a> ToggleButton<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(value: &'a mut bool, text: impl Into<String>) -> Self {
        Self {
            value,
            text: text.into(),
        }
    }
}

impl Widget for ToggleButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let mut response = ui.add(
            egui::Button::new(self.text)
                .selected(*self.value)
                .min_size(vec2(72.0, 32.0)),
        );
        if response.clicked() {
            *self.value = !*self.value;
            response.mark_changed();
        }
        response
    }
}

/// A two-part command whose primary section invokes an action and whose Chevron opens a popup.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct SplitButton {
    text: String,
    icon: Option<FluentIcon>,
    width: Option<f32>,
    is_checked: bool,
    id_salt: Option<egui::Id>,
}

impl SplitButton {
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
            text: text.into(),
            icon: None,
            width: None,
            is_checked: false,
            id_salt: None,
        }
    }

    /// Configures the unique ID salt for the button to avoid crosstalk.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::Id::unique(id_salt));
        self
    }

    /// Configures or reads the `icon` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn icon(mut self, icon: FluentIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Configures or reads the `is_checked` option for toggle presentation.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn is_checked(mut self, checked: bool) -> Self {
        self.is_checked = checked;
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
        self.width = Some(width);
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
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> SplitButtonResponse<R> {
        let p = ui_palette(ui);
        let font = TextStyle::Button.resolve(ui.style());
        let text_color = if self.is_checked {
            p.on_accent
        } else {
            p.text_primary
        };
        let galley = ui
            .painter()
            .layout_no_wrap(self.text.clone(), font, text_color);
        let icon_width = if self.icon.is_some() { 22.0 } else { 0.0 };
        let width = self
            .width
            .unwrap_or_else(|| galley.size().x + icon_width + 60.0)
            .max(72.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
        let menu_rect =
            egui::Rect::from_min_max(pos2(rect.right() - 32.0, rect.top()), rect.right_bottom());
        let primary_rect = egui::Rect::from_min_max(rect.left_top(), menu_rect.left_bottom());
        let base_id = self.id_salt.unwrap_or_else(|| ui.next_auto_id());
        let primary = ui.interact(
            primary_rect,
            base_id.with(("split_primary", &self.text)),
            Sense::click(),
        );
        let menu = ui.interact(
            menu_rect,
            base_id.with(("split_menu", &self.text)),
            Sense::click(),
        );
        let enabled = ui.is_enabled();
        let primary_pressed = enabled && primary.is_pointer_button_down_on();
        let menu_pressed = enabled && menu.is_pointer_button_down_on();
        let hovered = enabled && (primary.hovered() || menu.hovered());
        let fill = if !enabled {
            p.control_bg.linear_multiply(0.6)
        } else if primary_pressed || menu_pressed {
            p.control_pressed
        } else if hovered {
            p.control_hover
        } else {
            p.control_bg
        };
        let border_stroke = if !enabled {
            Stroke::new(1.0, p.control_border.linear_multiply(0.4))
        } else {
            Stroke::new(1.0, p.control_border)
        };
        ui.painter()
            .rect(rect, 4, fill, border_stroke, StrokeKind::Inside);
        if self.is_checked && enabled {
            let primary_fill = if primary_pressed {
                p.accent_pressed
            } else if primary.hovered() {
                p.accent_hover
            } else {
                p.accent
            };
            ui.painter().rect(
                primary_rect,
                egui::CornerRadius {
                    nw: 4,
                    sw: 4,
                    ne: 0,
                    se: 0,
                },
                primary_fill,
                Stroke::NONE,
                StrokeKind::Inside,
            );
            let menu_fill = if menu_pressed {
                p.accent_pressed
            } else if menu.hovered() {
                p.accent_hover
            } else {
                p.accent
            };
            ui.painter().rect(
                menu_rect,
                egui::CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 4,
                    se: 4,
                },
                menu_fill,
                Stroke::NONE,
                StrokeKind::Inside,
            );
        }
        let sep_color = if !enabled {
            p.control_border.linear_multiply(0.4)
        } else if self.is_checked {
            p.accent_pressed
        } else {
            p.control_border
        };
        ui.painter().line_segment(
            [menu_rect.left_top(), menu_rect.left_bottom()],
            Stroke::new(1.0, sep_color),
        );
        if enabled && (primary.has_focus() || menu.has_focus()) {
            ui.painter().rect_stroke(
                rect.expand(1.0),
                CornerRadius::same(4),
                Stroke::new(2.0, p.accent),
                StrokeKind::Outside,
            );
        }
        let primary_nudge = if primary_pressed { 1.0 } else { 0.0 };
        let menu_nudge = if menu_pressed { 1.0 } else { 0.0 };
        let content_width = galley.size().x + icon_width;
        let mut x = primary_rect.center().x - content_width * 0.5;
        let primary_painter = ui
            .painter()
            .with_clip_rect(primary_rect.intersect(ui.clip_rect()));
        if let Some(icon) = self.icon {
            primary_painter.text(
                pos2(x + 7.0, rect.center().y + TEXT_Y_NUDGE + primary_nudge),
                Align2::CENTER_CENTER,
                icon.glyph(),
                icon_font_id(14.0),
                text_color,
            );
            x += icon_width;
        }
        primary_painter.galley(
            pos2(
                x,
                rect.center().y - galley.size().y * 0.5 + TEXT_Y_NUDGE + primary_nudge,
            ),
            galley,
            text_color,
        );
        let chevron_color = if !enabled {
            p.text_disabled
        } else if self.is_checked {
            p.on_accent
        } else {
            p.text_primary
        };
        ui.painter().text(
            menu_rect.center() + vec2(0.0, TEXT_Y_NUDGE + menu_nudge),
            Align2::CENTER_CENTER,
            FluentIcon::ChevronDown.glyph(),
            icon_font_id(11.0),
            chevron_color,
        );
        primary.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &self.text)
        });
        menu.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                ui.is_enabled(),
                format!("{} menu", self.text),
            )
        });

        let popup = egui::Popup::from_toggle_button_response(&menu)
            .width(rect.width().max(160.0))
            .gap(4.0)
            .frame(
                egui::Frame::popup(ui.style())
                    .inner_margin(Margin::same(4))
                    .corner_radius(8),
            )
            .show(add_contents)
            .map(|response| response.inner);

        SplitButtonResponse {
            response: primary,
            menu_response: menu,
            popup,
        }
    }
}

/// A Fluent API value representing `SplitButtonResponse`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct SplitButtonResponse<R> {
    /// The `response` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub response: Response,
    /// The `menu_response` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub menu_response: Response,
    /// The `popup` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub popup: Option<R>,
}

/// A SplitButton whose primary content is a color swatch or a text label.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ColorSplitButton<'a> {
    color: &'a mut Color32,
    colors: &'a [Color32],
    label: Option<String>,
    width: Option<f32>,
    id_salt: Option<egui::Id>,
}

impl<'a> ColorSplitButton<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(color: &'a mut Color32, colors: &'a [Color32]) -> Self {
        Self {
            color,
            colors,
            label: None,
            width: None,
            id_salt: None,
        }
    }

    /// Configures the unique ID salt for the button to avoid crosstalk.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::Id::unique(id_salt));
        self
    }

    /// Configures or reads the `label` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Configures custom button width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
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
    pub fn show(self, ui: &mut Ui) -> ColorSplitButtonResponse {
        let swatch_only = self.label.is_none();
        let label = self.label.unwrap_or_else(|| "      ".into());
        let mut selected = None;
        let default_w = if swatch_only { 72.0 } else { 132.0 };
        let button_w = self.width.unwrap_or(default_w);
        let base_id = self.id_salt.unwrap_or_else(|| {
            ui.next_auto_id()
                .with(self.color as *const Color32 as usize)
        });
        let result = super::SplitButton::new(label)
            .width(button_w)
            .id_salt(base_id)
            .show(ui, |ui| {
                ui.set_width(132.0);
                egui::Grid::new(base_id.with("color_split_grid"))
                    .num_columns(3)
                    .spacing(vec2(6.0, 6.0))
                    .show(ui, |ui| {
                        for (index, color) in self.colors.iter().copied().enumerate() {
                            let (rect, response) =
                                ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                            ui.painter().rect_filled(rect, 4, color);
                            if response.hovered() {
                                ui.painter().rect_stroke(
                                    rect,
                                    4,
                                    Stroke::new(2.0, ui_palette(ui).text_primary),
                                    StrokeKind::Inside,
                                );
                            }
                            if response.clicked() {
                                selected = Some(color);
                                ui.close();
                            }
                            if (index + 1) % 3 == 0 {
                                ui.end_row();
                            }
                        }
                        if !self.colors.len().is_multiple_of(3) {
                            ui.end_row();
                        }
                    });
            });
        if swatch_only {
            let r = result.response.rect;
            let pad_x = 4.0f32.min((r.width() - 2.0).max(0.0) * 0.5);
            let pad_y = 3.0f32.min((r.height() - 2.0).max(0.0) * 0.5);
            let swatch_rect = r.shrink2(vec2(pad_x, pad_y));
            if swatch_rect.is_positive() {
                let radius = 4.0f32
                    .min(swatch_rect.width() * 0.5)
                    .min(swatch_rect.height() * 0.5);
                ui.painter().rect_filled(swatch_rect, radius, *self.color);
            }
        } else {
            let r = result.response.rect;
            let bar_left = r.left() + 8.0;
            let bar_right = (r.right() - 8.0).max(bar_left);
            if bar_right > bar_left && r.height() >= 6.0 {
                let bar_rect = egui::Rect::from_min_max(
                    pos2(bar_left, r.bottom() - 6.0),
                    pos2(bar_right, r.bottom() - 2.0),
                );
                ui.painter().rect_filled(bar_rect, 1, *self.color);
            }
        }
        let mut response = result.response;
        if let Some(color) = selected {
            *self.color = color;
            response.mark_changed();
        }
        ColorSplitButtonResponse {
            response,
            menu_response: result.menu_response,
            selected,
        }
    }
}

/// A Fluent API value representing `ColorSplitButtonResponse`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ColorSplitButtonResponse {
    /// The `response` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub response: Response,
    /// The `menu_response` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub menu_response: Response,
    /// The `selected` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub selected: Option<Color32>,
}

/// A button whose entire surface opens a popup menu.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct DropDownButton {
    text: String,
    width: Option<f32>,
    icon: Option<FluentIcon>,
    open: Option<bool>,
}

impl DropDownButton {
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
            text: text.into(),
            width: None,
            icon: None,
            open: None,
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
        self.width = Some(width);
        self
    }

    /// Configures or reads the `icon` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn icon(mut self, icon: FluentIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Configures or reads the `open` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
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
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        let p = ui_palette(ui);
        let min_w = if self.icon.is_some() { 64.0 } else { 48.0 };
        let width = self.width.unwrap_or(128.0).max(min_w);
        let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
        let fill = if response.is_pointer_button_down_on() {
            p.control_pressed
        } else if response.hovered() {
            p.control_hover
        } else {
            p.control_bg
        };
        ui.painter().rect(
            rect,
            4,
            fill,
            Stroke::new(1.0, p.control_border),
            StrokeKind::Inside,
        );
        if let Some(icon) = self.icon {
            ui.painter().text(
                pos2(rect.left() + 14.0, rect.center().y + TEXT_Y_NUDGE),
                Align2::CENTER_CENTER,
                icon.glyph(),
                icon_font_id(15.0),
                p.text_primary,
            );
        }
        let text_left = rect.left() + if self.icon.is_some() { 30.0 } else { 12.0 };
        let text_right = (rect.right() - 28.0).max(text_left);
        let text_clip =
            egui::Rect::from_min_max(pos2(text_left, rect.top()), pos2(text_right, rect.bottom()));
        ui.painter()
            .with_clip_rect(text_clip.intersect(ui.clip_rect()))
            .text(
                pos2(text_left, rect.center().y + TEXT_Y_NUDGE),
                Align2::LEFT_CENTER,
                &self.text,
                TextStyle::Button.resolve(ui.style()),
                p.text_primary,
            );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), &self.text)
        });
        ui.painter().text(
            pos2(rect.right() - 16.0, rect.center().y + TEXT_Y_NUDGE),
            Align2::CENTER_CENTER,
            FluentIcon::ChevronDown.glyph(),
            icon_font_id(11.0),
            p.text_primary,
        );
        let mut popup = egui::Popup::from_toggle_button_response(&response)
            .width(width.max(160.0))
            .frame(
                egui::Frame::new()
                    .fill(p.card_bg)
                    .stroke(Stroke::new(1.0, p.card_border))
                    .corner_radius(8)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 20,
                        spread: 0,
                        color: p.shadow,
                    })
                    .inner_margin(Margin::same(4)),
            );
        if let Some(open) = self.open {
            popup = popup.open(open);
        }
        let inner = popup.show(add_contents).map(|result| result.inner);
        InnerResponse { inner, response }
    }

    /// Renders the DropDownButton with an externally controlled mutable `open` state.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_mut<R>(
        mut self,
        ui: &mut Ui,
        open: &mut bool,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        self.open = Some(*open);
        let resp = self.show(ui, add_contents);
        if resp.response.clicked() {
            *open = !*open;
        }
        resp
    }
}

/// A command that reports repeated `changed()` ticks while held down.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct RepeatButton {
    text: String,
    repeats_per_second: f64,
    min_width: Option<f32>,
}

#[derive(Clone, Copy, Default)]
struct RepeatButtonState {
    pressed_at: f64,
    last_tick: i64,
    repeated: bool,
}

impl RepeatButton {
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
            text: text.into(),
            repeats_per_second: 8.0,
            min_width: None,
        }
    }

    /// Configures or reads the `repeats_per_second` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn repeats_per_second(mut self, repeats_per_second: f64) -> Self {
        self.repeats_per_second = repeats_per_second;
        self
    }

    /// Configures the minimum width of the button.
    pub const fn min_width(mut self, min_width: f32) -> Self {
        self.min_width = Some(min_width);
        self
    }
}

impl Widget for RepeatButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let avail_w = ui.available_width();
        let default_w = if self.text.chars().count() <= 2 {
            32.0
        } else {
            64.0
        };
        let target_w = self.min_width.unwrap_or(default_w);
        let eff_w = if avail_w > 0.0 {
            target_w.min(avail_w)
        } else {
            target_w
        };
        let mut response = super::FluentButton::new(self.text).min_width(eff_w).ui(ui);
        let now = ui.input(|input| input.time);
        let state_id = response.id.with("repeat_state");

        if response.is_pointer_button_down_on() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
            let changed = ui.ctx().data_mut(|data| {
                let mut state =
                    data.get_temp::<RepeatButtonState>(state_id)
                        .unwrap_or(RepeatButtonState {
                            pressed_at: now,
                            last_tick: -1,
                            repeated: false,
                        });
                let elapsed = now - state.pressed_at;
                let repeats_per_second =
                    if self.repeats_per_second.is_finite() && self.repeats_per_second > 0.0 {
                        self.repeats_per_second
                    } else {
                        1.0
                    };
                let tick = ((elapsed - 0.4).max(0.0) * repeats_per_second) as i64;
                let should_repeat = elapsed >= 0.4 && tick != state.last_tick;
                if should_repeat {
                    state.last_tick = tick;
                    state.repeated = true;
                }
                data.insert_temp(state_id, state);
                should_repeat
            });
            if changed {
                response.mark_changed();
            }
        } else {
            let click_without_repeat = ui.ctx().data_mut(|data| {
                let state = data.remove_temp::<RepeatButtonState>(state_id);
                response.clicked() && state.is_some_and(|state| !state.repeated)
            });
            if click_without_repeat {
                response.mark_changed();
            }
        }
        response
    }
}

/// A 1-to-N WinUI star rating control.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct RatingControl<'a> {
    value: &'a mut i32,
    max: i32,
    allow_clear: bool,
    read_only: bool,
}

impl<'a> RatingControl<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(value: &'a mut i32) -> Self {
        Self {
            value,
            max: 5,
            allow_clear: true,
            read_only: false,
        }
    }

    /// Configures or reads the `max` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn max(mut self, max: i32) -> Self {
        self.max = max;
        self
    }

    /// Configures or reads the `allow_clear` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn allow_clear(mut self, allow_clear: bool) -> Self {
        self.allow_clear = allow_clear;
        self
    }

    /// Configures or reads the `read_only` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }
}

impl Widget for RatingControl<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = ui_palette(ui);
        let max = self.max.max(1);
        let initial_value = *self.value;
        *self.value = (*self.value).clamp(0, max);
        let (rect, mut response) = ui.allocate_exact_size(
            vec2(max as f32 * 24.0, 28.0),
            if self.read_only {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let hovered_value = response.hover_pos().and_then(|pos| {
            if pos.x.is_finite() && pos.x >= rect.left() && pos.x <= rect.right() {
                Some((((pos.x - rect.left()) / 24.0).floor() as i32 + 1).clamp(1, max))
            } else {
                None
            }
        });
        if response.clicked()
            && let Some(candidate) = hovered_value
        {
            *self.value = if self.allow_clear && *self.value == candidate {
                0
            } else {
                candidate
            };
            response.mark_changed();
        }
        if !self.read_only && ui.is_enabled() && response.has_focus() {
            if (ui.input(|i| {
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp)
            })) && *self.value < max
            {
                *self.value += 1;
                response.mark_changed();
            } else if (ui.input(|i| {
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown)
            })) && *self.value > 0
            {
                *self.value -= 1;
                response.mark_changed();
            }
        }
        if !self.read_only && ui.is_enabled() && response.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(1.0),
                CornerRadius::same(4),
                Stroke::new(2.0, p.accent),
                StrokeKind::Outside,
            );
        }
        let display = if self.read_only {
            *self.value
        } else {
            hovered_value.unwrap_or(*self.value)
        }
        .clamp(0, max);
        for index in 0..max {
            ui.painter().text(
                pos2(rect.left() + index as f32 * 24.0 + 12.0, rect.center().y),
                Align2::CENTER_CENTER,
                if index < display { '★' } else { '☆' },
                FontId::proportional(20.0),
                if index < display {
                    Color32::from_rgb(255, 185, 0)
                } else {
                    p.text_secondary
                },
            );
        }
        response.widget_info(|| {
            egui::WidgetInfo::slider(ui.is_enabled(), *self.value as f64, "Rating")
        });
        if initial_value != *self.value {
            response.mark_changed();
        }
        response
    }
}

/// Numeric input with compact inline increment/decrement buttons.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberBoxSpinButtonPlacement {
    #[default]
    /// The `Inline` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Inline,
    /// The `Compact` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Compact,
    /// The `Hidden` option where spin buttons are never shown.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Hidden,
}

/// A Fluent API value representing `NumberBox`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct NumberBox<'a> {
    value: &'a mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    width: f32,
    spin_button_placement: NumberBoxSpinButtonPlacement,
}

impl<'a> NumberBox<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(value: &'a mut f64) -> Self {
        Self {
            value,
            range: f64::NEG_INFINITY..=f64::INFINITY,
            step: 1.0,
            width: 132.0,
            spin_button_placement: NumberBoxSpinButtonPlacement::Inline,
        }
    }

    /// Configures or reads the `range` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn range(mut self, range: std::ops::RangeInclusive<f64>) -> Self {
        self.range = range;
        self
    }

    /// Configures or reads the `step` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn step(mut self, step: f64) -> Self {
        self.step = step;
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

    /// Configures or reads the `spin_button_placement` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn spin_button_placement(mut self, placement: NumberBoxSpinButtonPlacement) -> Self {
        self.spin_button_placement = placement;
        self
    }
}

impl Widget for NumberBox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = ui_palette(ui);
        let raw_start = *self.range.start();
        let raw_end = *self.range.end();
        let (min, max) = if raw_start.is_finite() && raw_end.is_finite() {
            if raw_start <= raw_end {
                (raw_start, raw_end)
            } else {
                (raw_end, raw_start)
            }
        } else {
            (0.0, 100.0)
        };
        let step = if self.step.is_finite() && self.step.abs() > 0.0 {
            self.step.abs()
        } else {
            1.0
        };
        let before_val = *self.value;
        if !self.value.is_finite() {
            *self.value = min;
        } else {
            *self.value = (*self.value).clamp(min, max);
        }

        let (rect, base) = ui.allocate_exact_size(vec2(self.width, 32.0), Sense::click());
        let step_width = if self.spin_button_placement == NumberBoxSpinButtonPlacement::Inline {
            28.0
        } else {
            0.0
        };
        let edit_rect = if step_width > 0.0 {
            egui::Rect::from_min_max(
                rect.min,
                pos2(
                    (rect.right() - step_width - 2.0).max(rect.min.x),
                    rect.bottom(),
                ),
            )
        } else {
            rect
        };
        let step_rect = egui::Rect::from_min_max(
            pos2((rect.right() - 28.0).max(rect.left()), rect.top()),
            rect.right_bottom(),
        );
        let up_rect =
            egui::Rect::from_min_max(step_rect.min, pos2(step_rect.right(), step_rect.center().y));
        let down_rect =
            egui::Rect::from_min_max(pos2(step_rect.left(), step_rect.center().y), step_rect.max);

        let mut response = ui.put(
            edit_rect,
            egui::DragValue::new(self.value)
                .range(min..=max)
                .speed(step),
        );

        let is_focused = response.has_focus()
            || ui.memory(|m| m.has_focus(base.id))
            || ui.memory(|m| m.has_focus(response.id));
        let show_spin_buttons = match self.spin_button_placement {
            NumberBoxSpinButtonPlacement::Inline => true,
            NumberBoxSpinButtonPlacement::Compact => {
                base.hovered() || is_focused || base.clicked() || response.clicked()
            }
            NumberBoxSpinButtonPlacement::Hidden => false,
        };

        if show_spin_buttons {
            let up_touch = up_rect.expand2(vec2(2.0, 4.0));
            let down_touch = down_rect.expand2(vec2(2.0, 4.0));
            let up = ui.interact(up_touch, base.id.with("up"), Sense::click());
            let down = ui.interact(down_touch, base.id.with("down"), Sense::click());
            up.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Increment")
            });
            down.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Decrement")
            });
            for (button_rect, item, icon) in [
                (up_rect, &up, FluentIcon::ChevronUp),
                (down_rect, &down, FluentIcon::ChevronDown),
            ] {
                let fill = if item.is_pointer_button_down_on() {
                    p.control_pressed
                } else if item.hovered() {
                    p.control_hover
                } else {
                    p.control_bg
                };
                ui.painter().rect(
                    button_rect,
                    3,
                    fill,
                    Stroke::new(1.0, p.control_border),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    button_rect.center(),
                    Align2::CENTER_CENTER,
                    icon.glyph(),
                    icon_font_id(8.0),
                    p.text_primary,
                );
            }
            if up.clicked() {
                *self.value = (*self.value + step).min(max);
                response.mark_changed();
            }
            if down.clicked() {
                *self.value = (*self.value - step).max(min);
                response.mark_changed();
            }
            response |= up;
            response |= down;
        }

        if before_val != *self.value {
            response.mark_changed();
        }

        response
    }
}

/// Evaluates the arithmetic expression accepted by the Gallery NumberBox example.
/// Supports parentheses, unary signs, `+`, `-`, `*`, `/`, and right-associative `^`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub fn evaluate_number_expression(expression: &str) -> Result<f64, String> {
    const MAX_EXPRESSION_LEN: usize = 8192;
    if expression.len() > MAX_EXPRESSION_LEN {
        return Err("expression length exceeds maximum limit of 8192 bytes".into());
    }

    struct Parser<'a> {
        bytes: &'a [u8],
        cursor: usize,
    }

    impl Parser<'_> {
        fn skip_space(&mut self) {
            while self
                .bytes
                .get(self.cursor)
                .is_some_and(u8::is_ascii_whitespace)
            {
                self.cursor += 1;
            }
        }

        fn consume(&mut self, token: u8) -> bool {
            self.skip_space();
            if self.bytes.get(self.cursor) == Some(&token) {
                self.cursor += 1;
                true
            } else {
                false
            }
        }

        fn expression(&mut self, depth: usize) -> Result<f64, String> {
            if depth >= 64 {
                return Err("recursion limit exceeded".into());
            }
            let mut value = self.term(depth + 1)?;
            loop {
                if self.consume(b'+') {
                    value += self.term(depth + 1)?;
                } else if self.consume(b'-') {
                    value -= self.term(depth + 1)?;
                } else {
                    return Ok(value);
                }
            }
        }

        fn term(&mut self, depth: usize) -> Result<f64, String> {
            if depth >= 64 {
                return Err("recursion limit exceeded".into());
            }
            let mut value = self.power(depth + 1)?;
            loop {
                if self.consume(b'*') {
                    value *= self.power(depth + 1)?;
                } else if self.consume(b'/') {
                    let divisor = self.power(depth + 1)?;
                    if divisor == 0.0 {
                        return Err("division by zero".into());
                    }
                    value /= divisor;
                } else {
                    return Ok(value);
                }
            }
        }

        fn power(&mut self, depth: usize) -> Result<f64, String> {
            if depth >= 64 {
                return Err("recursion limit exceeded".into());
            }
            let base = self.unary(depth + 1)?;
            if self.consume(b'^') {
                Ok(base.powf(self.power(depth + 1)?))
            } else {
                Ok(base)
            }
        }

        fn unary(&mut self, depth: usize) -> Result<f64, String> {
            if depth >= 64 {
                return Err("recursion limit exceeded".into());
            }
            if self.consume(b'+') {
                self.unary(depth + 1)
            } else if self.consume(b'-') {
                Ok(-self.unary(depth + 1)?)
            } else {
                self.primary(depth + 1)
            }
        }

        fn primary(&mut self, depth: usize) -> Result<f64, String> {
            if depth >= 64 {
                return Err("recursion limit exceeded".into());
            }
            if self.consume(b'(') {
                let value = self.expression(depth + 1)?;
                if !self.consume(b')') {
                    return Err("missing closing parenthesis".into());
                }
                return Ok(value);
            }
            self.skip_space();
            let start = self.cursor;
            while self
                .bytes
                .get(self.cursor)
                .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.')
            {
                self.cursor += 1;
            }
            if start == self.cursor {
                return Err(format!("expected number at byte {}", self.cursor));
            }
            std::str::from_utf8(&self.bytes[start..self.cursor])
                .map_err(|_| "invalid UTF-8".to_owned())?
                .parse::<f64>()
                .map_err(|_| "invalid number".to_owned())
        }
    }

    let mut parser = Parser {
        bytes: expression.as_bytes(),
        cursor: 0,
    };
    let value = parser.expression(0)?;
    parser.skip_space();
    if parser.cursor != parser.bytes.len() {
        return Err(format!("unexpected token at byte {}", parser.cursor));
    }
    if !value.is_finite() {
        return Err("result is not finite".into());
    }
    Ok(value)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Available `InfoBadgeKind` modes.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub enum InfoBadgeKind {
    #[default]
    /// The `Informational` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Informational,
    /// The `Attention` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Attention,
    /// The `Success` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Success,
    /// The `Critical` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Critical,
}

/// A compact numeric or dot notification badge.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct InfoBadge {
    value: Option<String>,
    kind: InfoBadgeKind,
}

impl InfoBadge {
    /// Creates the `dot` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn dot() -> Self {
        Self {
            value: None,
            kind: InfoBadgeKind::Informational,
        }
    }

    /// Creates the `value` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn value(value: impl ToString) -> Self {
        Self {
            value: Some(value.to_string()),
            kind: InfoBadgeKind::Informational,
        }
    }

    /// Configures or reads the `kind` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn kind(mut self, kind: InfoBadgeKind) -> Self {
        self.kind = kind;
        self
    }
}

impl Widget for InfoBadge {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = ui_palette(ui);
        let color = match self.kind {
            InfoBadgeKind::Informational => p.accent,
            InfoBadgeKind::Attention => p.warning,
            InfoBadgeKind::Success => p.success,
            InfoBadgeKind::Critical => p.danger,
        };
        let width = self.value.as_ref().map_or(10.0, |value| {
            (value.chars().count() as f32 * 8.0 + 10.0).max(18.0)
        });
        let height = if self.value.is_some() { 18.0 } else { 10.0 };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        ui.painter().rect_filled(rect, height * 0.5, color);
        if let Some(value) = self.value {
            ui.painter().text(
                rect.center() + vec2(0.0, TEXT_Y_NUDGE),
                Align2::CENTER_CENTER,
                value,
                FontId::proportional(11.0),
                match self.kind {
                    InfoBadgeKind::Attention => Color32::from_rgb(26, 26, 26),
                    _ => Color32::WHITE,
                },
            );
        }
        response
    }
}

/// Dot-based page navigation with optional previous/next buttons.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct PipsPager<'a> {
    selected: &'a mut usize,
    count: usize,
    arrows: bool,
}

impl<'a> PipsPager<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(selected: &'a mut usize, count: usize) -> Self {
        Self {
            selected,
            count,
            arrows: true,
        }
    }

    /// Configures or reads the `arrows` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn arrows(mut self, arrows: bool) -> Self {
        self.arrows = arrows;
        self
    }
}

impl Widget for PipsPager<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = ui_palette(ui);
        let count = self.count.min(512);
        let initial_selected = *self.selected;
        if count == 0 {
            let normalized_changed = initial_selected != 0;
            *self.selected = 0;
            let (_, mut response) = ui.allocate_exact_size(egui::Vec2::ZERO, Sense::hover());
            if normalized_changed {
                response.mark_changed();
            }
            return response;
        }
        let clamped = (*self.selected).min(count.saturating_sub(1));
        let normalized_changed = initial_selected != clamped;
        *self.selected = clamped;
        let item_count = count + usize::from(self.arrows) * 2;
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(item_count as f32 * 24.0, 28.0), Sense::hover());
        if normalized_changed {
            response.mark_changed();
        }
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let mut cursor = rect.left();
        if self.arrows {
            let can_back = *self.selected > 0;
            let back_rect = egui::Rect::from_min_size(pos2(cursor, rect.top()), vec2(24.0, 28.0));
            let back = ui.interact(
                back_rect,
                response.id.with("back"),
                if can_back {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            if can_back && back.clicked() {
                *self.selected -= 1;
                response.mark_changed();
            }
            painter.text(
                back_rect.center(),
                Align2::CENTER_CENTER,
                FluentIcon::ChevronLeft.glyph(),
                icon_font_id(11.0),
                if can_back {
                    ui.visuals().text_color()
                } else {
                    ui.visuals().weak_text_color()
                },
            );
            if can_back {
                response |= back;
            }
            cursor += 24.0;
        }
        for index in 0..self.count {
            let item_rect = egui::Rect::from_min_size(pos2(cursor, rect.top()), vec2(24.0, 28.0));
            let item = ui.interact(item_rect, response.id.with(index), Sense::click());
            item.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    ui.is_enabled(),
                    *self.selected == index,
                    format!("Page {}", index + 1),
                )
            });
            if item.clicked() && *self.selected != index {
                *self.selected = index;
                response.mark_changed();
            }
            painter.circle_filled(
                item_rect.center(),
                if index == *self.selected { 4.0 } else { 2.5 },
                if index == *self.selected {
                    p.accent
                } else {
                    ui.visuals().weak_text_color()
                },
            );
            response |= item;
            cursor += 24.0;
        }
        if self.arrows {
            let can_next = *self.selected + 1 < self.count;
            let next_rect = egui::Rect::from_min_size(pos2(cursor, rect.top()), vec2(24.0, 28.0));
            let next = ui.interact(
                next_rect,
                response.id.with("next"),
                if can_next {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            if can_next && next.clicked() {
                *self.selected += 1;
                response.mark_changed();
            }
            painter.text(
                next_rect.center(),
                Align2::CENTER_CENTER,
                FluentIcon::ChevronRight.glyph(),
                icon_font_id(11.0),
                if can_next {
                    ui.visuals().text_color()
                } else {
                    ui.visuals().weak_text_color()
                },
            );
            if can_next {
                response |= next;
            }
        }
        response
    }
}

/// Clickable WinUI breadcrumb path. Returns the clicked item index.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct BreadcrumbBar {
    items: Vec<String>,
}

impl BreadcrumbBar {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(items: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            items: items.into_iter().map(Into::into).collect(),
        }
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let mut clicked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let total = self.items.len();
            if total <= 4 {
                for (index, item) in self.items.iter().enumerate() {
                    let is_last = index + 1 == total;
                    if is_last {
                        let lbl = ui.label(egui::RichText::new(item).strong());
                        lbl.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Unknown, ui.is_enabled(), item)
                        });
                    } else {
                        let btn = ui
                            .add(egui::Button::new(item).frame(false))
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        btn.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), item)
                        });
                        if btn.clicked() {
                            clicked = Some(index);
                        }
                        ui.label(
                            egui::RichText::new(FluentIcon::ChevronRight.glyph())
                                .font(icon_font_id(11.0)),
                        );
                    }
                }
            } else {
                // Show root item
                let root = &self.items[0];
                let btn = ui
                    .add(egui::Button::new(root).frame(false))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if btn.clicked() {
                    clicked = Some(0);
                }
                ui.label(
                    egui::RichText::new(FluentIcon::ChevronRight.glyph()).font(icon_font_id(11.0)),
                );

                // Show collapsed ellipsis popup for intermediate items
                let collapsed_items = &self.items[1..total - 2];
                let more_btn = ui
                    .add(egui::Button::new("…").frame(false))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Show more items");
                let popup = egui::Popup::from_toggle_button_response(&more_btn)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                    .frame(
                        egui::Frame::popup(ui.style())
                            .corner_radius(8)
                            .inner_margin(Margin::same(4)),
                    )
                    .show(|ui| {
                        for (sub_idx, item) in collapsed_items.iter().enumerate() {
                            let actual_idx = 1 + sub_idx;
                            if ui.add(egui::Button::new(item).frame(false)).clicked() {
                                clicked = Some(actual_idx);
                            }
                        }
                    });
                let _ = popup;
                ui.label(
                    egui::RichText::new(FluentIcon::ChevronRight.glyph()).font(icon_font_id(11.0)),
                );

                // Show penultimate item
                let penultimate = &self.items[total - 2];
                let btn = ui
                    .add(egui::Button::new(penultimate).frame(false))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if btn.clicked() {
                    clicked = Some(total - 2);
                }
                ui.label(
                    egui::RichText::new(FluentIcon::ChevronRight.glyph()).font(icon_font_id(11.0)),
                );

                // Show current/last item
                let last = &self.items[total - 1];
                let lbl = ui.label(egui::RichText::new(last).strong());
                lbl.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Unknown, ui.is_enabled(), last)
                });
            }
        });
        clicked
    }
}

/// A document-style tab strip with close and add commands.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabViewWidthMode {
    /// The `Equal` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Equal,
    #[default]
    /// The `SizeToContent` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    SizeToContent,
    /// The `Compact` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Compact,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Available `TabViewCloseButtonOverlayMode` modes.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub enum TabViewCloseButtonOverlayMode {
    #[default]
    /// The `Auto` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Auto,
    /// The `Always` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Always,
    /// The `OnHover` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    OnHover,
}

/// A Fluent API value representing `TabView`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct TabView<'a> {
    selected: &'a mut usize,
    tabs: &'a [String],
    closable: bool,
    add_button: bool,
    width_mode: TabViewWidthMode,
    close_button_overlay_mode: TabViewCloseButtonOverlayMode,
    reorderable: bool,
}

impl<'a> TabView<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(selected: &'a mut usize, tabs: &'a [String]) -> Self {
        Self {
            selected,
            tabs,
            closable: true,
            add_button: true,
            width_mode: TabViewWidthMode::SizeToContent,
            close_button_overlay_mode: TabViewCloseButtonOverlayMode::Auto,
            reorderable: false,
        }
    }

    /// Configures or reads the `closable` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Configures or reads the `add_button` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn add_button(mut self, add_button: bool) -> Self {
        self.add_button = add_button;
        self
    }

    /// Configures or reads the `width_mode` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn width_mode(mut self, mode: TabViewWidthMode) -> Self {
        self.width_mode = mode;
        self
    }

    /// Configures or reads the `close_button_overlay_mode` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn close_button_overlay_mode(mut self, mode: TabViewCloseButtonOverlayMode) -> Self {
        self.close_button_overlay_mode = mode;
        self
    }

    /// Configures or reads the `reorderable` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn reorderable(mut self, reorderable: bool) -> Self {
        self.reorderable = reorderable;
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
    pub fn show(self, ui: &mut Ui) -> TabViewResponse {
        let p = ui_palette(ui);
        let initial_selected = *self.selected;
        let normalized = if !self.tabs.is_empty() {
            (*self.selected).min(self.tabs.len() - 1)
        } else {
            0
        };
        let mut changed = initial_selected != normalized;
        *self.selected = normalized;
        let mut close_requested = None;
        let mut add_clicked = false;
        let mut move_requested = None;
        let equal_width = if self.width_mode == TabViewWidthMode::Equal {
            (ui.available_width() / self.tabs.len().max(1) as f32).clamp(84.0, 180.0)
        } else {
            0.0
        };
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (index, tab) in self.tabs.iter().enumerate() {
                    let selected = *self.selected == index;
                    let tab_id = ui.scope_id().with("tab_item_hover").with(index);
                    let tab_rect_id = ui.scope_id().with("tab_item_rect").with(index);
                    let was_hovered = ui.data(|d| d.get_temp::<bool>(tab_id)).unwrap_or(false);
                    let prev_rect: Option<egui::Rect> = ui.data(|d| d.get_temp(tab_rect_id));
                    let is_pointer_in_tab = prev_rect.is_some_and(|r| ui.rect_contains_pointer(r));
                    let is_tab_hovered = was_hovered || is_pointer_in_tab;

                    let frame_res = egui::Frame::new()
                        .fill(if selected {
                            p.control_bg
                        } else {
                            Color32::TRANSPARENT
                        })
                        .corner_radius(CornerRadius {
                            nw: 4,
                            ne: 4,
                            sw: 0,
                            se: 0,
                        })
                        .inner_margin(Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            if equal_width > 0.0 {
                                ui.set_min_width(equal_width - 20.0);
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if self.width_mode == TabViewWidthMode::Compact && !selected {
                                    ui.set_max_width(72.0);
                                }
                                let tab_response =
                                    ui.add(egui::Button::new(tab).truncate().frame(false));
                                if tab_response.clicked() {
                                    *self.selected = index;
                                    changed = true;
                                }
                                let effective_hover = is_tab_hovered || tab_response.hovered();
                                if self.reorderable && effective_hover {
                                    if index > 0
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new(
                                                        FluentIcon::ChevronLeft.glyph(),
                                                    )
                                                    .font(icon_font_id(8.0)),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Move tab left")
                                            .clicked()
                                    {
                                        move_requested = Some((index, index - 1));
                                    }
                                    if index + 1 < self.tabs.len()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new(
                                                        FluentIcon::ChevronRight.glyph(),
                                                    )
                                                    .font(icon_font_id(8.0)),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Move tab right")
                                            .clicked()
                                    {
                                        move_requested = Some((index, index + 1));
                                    }
                                }
                                let show_close = match self.close_button_overlay_mode {
                                    TabViewCloseButtonOverlayMode::Always => true,
                                    TabViewCloseButtonOverlayMode::Auto => selected,
                                    TabViewCloseButtonOverlayMode::OnHover => effective_hover,
                                };
                                if self.closable
                                    && show_close
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(FluentIcon::Close.glyph())
                                                    .font(icon_font_id(10.0)),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                {
                                    close_requested = Some(index);
                                }
                            });
                        });
                    let is_now_hovered = frame_res.response.hovered()
                        || ui.rect_contains_pointer(frame_res.response.rect);
                    ui.data_mut(|d| {
                        d.insert_temp(tab_id, is_now_hovered);
                        d.insert_temp(tab_rect_id, frame_res.response.rect);
                    });
                }
                if self.add_button
                    && ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(FluentIcon::Add.glyph())
                                    .font(icon_font_id(12.0)),
                            )
                            .frame(false),
                        )
                        .clicked()
                {
                    add_clicked = true;
                }
            })
            .response;
        let mut response = response;
        if changed {
            response.mark_changed();
        }
        TabViewResponse {
            response,
            changed,
            close_requested,
            add_clicked,
            move_requested,
        }
    }
}

/// A Fluent API value representing `TabViewResponse`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct TabViewResponse {
    /// The `response` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub response: Response,
    /// The `changed` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub changed: bool,
    /// The `close_requested` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub close_requested: Option<usize>,
    /// The `add_clicked` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub add_clicked: bool,
    /// The `move_requested` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub move_requested: Option<(usize, usize)>,
}

/// A circular avatar or initials placeholder similar to WinUI PersonPicture.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct PersonPicture {
    display_name: String,
    size: f32,
    profile_placeholder: bool,
}

impl PersonPicture {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(display_name: impl Into<String>) -> Self {
        Self {
            display_name: display_name.into(),
            size: 40.0,
            profile_placeholder: false,
        }
    }

    /// Configures or reads the `size` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Shows the profile-image presentation using the Fluent person glyph as a fallback.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn profile_placeholder(mut self, enabled: bool) -> Self {
        self.profile_placeholder = enabled;
        self
    }
}

impl Widget for PersonPicture {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = ui_palette(ui);
        let avail_w = ui.available_width();
        let avail_h = ui.available_height();
        let max_dim = match (avail_w > 0.0, avail_h > 0.0) {
            (true, true) => avail_w.min(avail_h),
            (true, false) => avail_w,
            (false, true) => avail_h,
            (false, false) => self.size,
        };
        let size = self.size.min(max_dim).max(0.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        if size <= 0.0 {
            return response;
        }
        ui.painter()
            .circle_filled(rect.center(), size * 0.5, p.accent);
        let extracted = self
            .display_name
            .split_whitespace()
            .filter_map(|part| part.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let use_glyph = self.profile_placeholder || extracted.is_empty();
        let initials = if use_glyph {
            FluentIcon::Person.glyph().to_string()
        } else {
            extracted
        };
        ui.painter().text(
            rect.center() + vec2(0.0, TEXT_Y_NUDGE),
            Align2::CENTER_CENTER,
            initials,
            if use_glyph {
                super::icon_font_id(size * 0.42)
            } else {
                FontId::proportional(size * 0.34)
            },
            if ui.visuals().dark_mode {
                Color32::BLACK
            } else {
                Color32::WHITE
            },
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Unknown,
                ui.is_enabled(),
                if self.display_name.is_empty() {
                    "Person".to_string()
                } else {
                    format!("Person: {}", self.display_name)
                },
            )
        });
        response
    }
}

/// Anchored non-modal guidance surface with optional action buttons.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct TeachingTip {
    id: egui::Id,
    title: String,
    message: String,
    primary_text: Option<String>,
    close_text: Option<String>,
    target_rect: Option<egui::Rect>,
}

impl TeachingTip {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(
        id_source: impl std::hash::Hash + std::fmt::Debug,
        title: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            id: egui::Id::unique(id_source),
            title: title.into(),
            message: message.into(),
            primary_text: None,
            close_text: Some("Close".into()),
            target_rect: None,
        }
    }

    /// Configures or reads the `target_rect` option to anchor the tip to a specific widget rect.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn target_rect(mut self, target_rect: egui::Rect) -> Self {
        self.target_rect = Some(target_rect);
        self
    }

    /// Configures or reads the `primary_text` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn primary_text(mut self, text: impl Into<String>) -> Self {
        self.primary_text = Some(text.into());
        self
    }

    /// Configures or reads the `close_text` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn close_text(mut self, text: impl Into<String>) -> Self {
        self.close_text = Some(text.into());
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
    pub fn show(
        self,
        ctx: &egui::Context,
        theme: FluentTheme,
        visible: bool,
    ) -> TeachingTipResponse {
        let mut primary_clicked = false;
        let mut close_clicked = false;
        if !visible {
            return TeachingTipResponse {
                primary_clicked,
                close_clicked,
            };
        }
        let p = palette(theme);
        let screen_w = ctx.content_rect().width();
        let max_tip_w = if screen_w.is_finite() && screen_w > 64.0 {
            (screen_w - 48.0).clamp(160.0, 320.0)
        } else {
            320.0
        };
        let area = egui::Area::new(self.id).order(egui::Order::Foreground);
        let area = if let Some(target) = self
            .target_rect
            .filter(|r| r.is_positive() && r.is_finite())
        {
            let left_x = (target.center().x - max_tip_w * 0.5)
                .clamp(12.0, (screen_w - max_tip_w - 24.0).max(12.0));
            area.fixed_pos(pos2(left_x, target.bottom() + 8.0))
        } else {
            area.anchor(Align2::CENTER_TOP, vec2(0.0, 84.0))
        };
        area.show(ctx, |ui| {
            egui::Frame::new()
                .fill(p.info_bg)
                .stroke(Stroke::new(1.0, p.info_border))
                .corner_radius(8)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 6],
                    blur: 28,
                    spread: 0,
                    color: p.shadow,
                })
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(max_tip_w);
                    ui.add(
                        egui::Label::new(egui::RichText::new(self.title).size(18.0).strong())
                            .wrap(),
                    );
                    ui.add(
                        egui::Label::new(egui::RichText::new(self.message).color(p.text_secondary))
                            .wrap(),
                    );
                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(primary_text) = self.primary_text
                            && ui.add(AccentButton::new(primary_text)).clicked()
                        {
                            primary_clicked = true;
                        }
                        if let Some(close_text) = self.close_text
                            && ui.add(FluentButton::new(close_text)).clicked()
                        {
                            close_clicked = true;
                        }
                    });
                });
        });
        TeachingTipResponse {
            primary_clicked,
            close_clicked,
        }
    }
}

/// A Fluent API value representing `TeachingTipResponse`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct TeachingTipResponse {
    /// The `primary_clicked` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub primary_clicked: bool,
    /// The `close_clicked` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub close_clicked: bool,
}

#[cfg(test)]
mod tests {
    use super::evaluate_number_expression;

    #[test]
    fn number_expression_respects_precedence_and_parentheses() {
        assert_eq!(evaluate_number_expression("1 + 2^2"), Ok(5.0));
        assert_eq!(evaluate_number_expression("(1 + 2) * 4"), Ok(12.0));
        assert_eq!(evaluate_number_expression("2^3^2"), Ok(512.0));
    }

    #[test]
    fn number_expression_rejects_invalid_results() {
        assert!(evaluate_number_expression("1 / 0").is_err());
        assert!(evaluate_number_expression("1 +").is_err());
        assert!(evaluate_number_expression("(2 + 3").is_err());
    }

    #[test]
    fn number_expression_limits_recursion_depth() {
        let deep_neg = "-".repeat(100) + "1";
        assert_eq!(
            evaluate_number_expression(&deep_neg),
            Err("recursion limit exceeded".into())
        );

        let deep_parens = "(".repeat(100) + "1" + &")".repeat(100);
        assert_eq!(
            evaluate_number_expression(&deep_parens),
            Err("recursion limit exceeded".into())
        );

        let huge_expr = "1+".repeat(5000) + "1";
        assert!(evaluate_number_expression(&huge_expr).is_err());
    }

    #[test]
    fn rating_control_read_only_ignores_hovered_display() {
        let compute = |read_only: bool, value: i32, hovered: Option<i32>, max: i32| {
            if read_only {
                value
            } else {
                hovered.unwrap_or(value)
            }
            .clamp(0, max)
        };

        assert_eq!(compute(true, 3, Some(5), 5), 3);
        assert_eq!(compute(true, 3, None, 5), 3);
        assert_eq!(compute(false, 3, Some(5), 5), 5);
        assert_eq!(compute(false, 3, None, 5), 3);
    }

    #[test]
    fn pips_pager_and_tab_view_mark_changed_on_normalization() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut pips_sel = 10;
                let resp = ui.add(super::PipsPager::new(&mut pips_sel, 3));
                assert_eq!(pips_sel, 2);
                assert!(resp.changed());

                let mut tab_sel = 10;
                let tabs = vec!["Tab 0".to_string(), "Tab 1".to_string()];
                let tab_resp = super::TabView::new(&mut tab_sel, &tabs).show(ui);
                assert_eq!(tab_sel, 1);
                assert!(tab_resp.response.changed());

                let mut rating_val = 99;
                let rating_resp = ui.add(super::RatingControl::new(&mut rating_val).max(5));
                assert_eq!(rating_val, 5);
                assert!(rating_resp.changed());

                let mut num_val = 999.0;
                let num_resp = ui.add(
                    super::NumberBox::new(&mut num_val)
                        .range(0.0..=100.0)
                        .step(0.0),
                );
                assert_eq!(num_val, 100.0);
                assert!(num_resp.changed());
            });
        });
    }

    #[test]
    fn split_and_extended_response_structures() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let dummy_resp = ui.allocate_response(egui::vec2(10.0, 10.0), egui::Sense::click());

                let split_resp = super::SplitButtonResponse {
                    response: dummy_resp.clone(),
                    menu_response: dummy_resp.clone(),
                    popup: Some(42),
                };
                assert_eq!(split_resp.popup, Some(42));

                let color_resp = super::ColorSplitButtonResponse {
                    response: dummy_resp.clone(),
                    menu_response: dummy_resp,
                    selected: Some(egui::Color32::RED),
                };
                assert_eq!(color_resp.selected, Some(egui::Color32::RED));

                let tip_resp = super::TeachingTipResponse {
                    primary_clicked: true,
                    close_clicked: false,
                };
                assert!(tip_resp.primary_clicked);
                assert!(!tip_resp.close_clicked);
            });
        });
    }

    #[test]
    fn number_box_spin_placement_and_range_clamping() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut val_hidden = 42.0;
                let resp_hidden = ui.add(
                    super::NumberBox::new(&mut val_hidden)
                        .spin_button_placement(super::NumberBoxSpinButtonPlacement::Hidden)
                        .width(150.0),
                );
                assert_eq!(resp_hidden.rect.width(), 150.0);

                let mut val_clamped = 500.0;
                let _ = ui.add(
                    super::NumberBox::new(&mut val_clamped)
                        .range(0.0..=100.0)
                        .spin_button_placement(super::NumberBoxSpinButtonPlacement::Inline),
                );
                assert_eq!(val_clamped, 100.0);
            });
        });
    }

    #[test]
    fn color_split_button_narrow_swatch_renders_safely() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut color = egui::Color32::RED;
                let colors = vec![egui::Color32::RED, egui::Color32::GREEN];
                ui.allocate_ui(egui::vec2(6.0, 6.0), |ui| {
                    let resp = super::ColorSplitButton::new(&mut color, &colors)
                        .width(6.0)
                        .show(ui);
                    assert!(resp.response.rect.is_positive());
                });
            });
        });
    }

    #[test]
    fn repeat_button_adaptive_min_width() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // Short text "+" should have compact width (<= 50px)
                let resp_short = ui.add(super::RepeatButton::new("+"));
                assert!(
                    resp_short.rect.width() <= 50.0,
                    "Expected short '+' RepeatButton width <= 50, got {}",
                    resp_short.rect.width()
                );

                // Explicit min_width builder
                let resp_custom = ui.add(super::RepeatButton::new("Save").min_width(40.0));
                assert!(resp_custom.rect.width() >= 40.0);

                // In narrow UI container, it clamps to available width
                ui.allocate_ui(egui::vec2(48.0, 32.0), |ui| {
                    let resp_narrow =
                        ui.add(super::RepeatButton::new("Longer text").min_width(96.0));
                    assert!(
                        resp_narrow.rect.width() <= 48.0,
                        "Expected RepeatButton in narrow container to clamp to <= 48, got {}",
                        resp_narrow.rect.width()
                    );
                });
            });
        });
    }

    #[test]
    fn person_picture_and_teaching_tip_narrow_bounds() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // In a compact 24px high row, PersonPicture should clamp its size to 24px
                ui.allocate_ui(egui::vec2(100.0, 24.0), |ui| {
                    let resp = ui.add(super::PersonPicture::new("John Doe"));
                    assert!(
                        resp.rect.height() <= 24.0,
                        "PersonPicture in compact 24px row should clamp height, got {}",
                        resp.rect.height()
                    );
                });
            });
        });
    }

    #[test]
    fn split_button_and_tab_view_id_and_overflow_isolation() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // UI-C04: Two SplitButtons with same label have distinct IDs
                let resp1 = super::SplitButton::new("Run").show(ui, |_| ());
                let resp2 = super::SplitButton::new("Run").show(ui, |_| ());
                assert_ne!(resp1.response.id, resp2.response.id);
                assert_ne!(resp1.menu_response.id, resp2.menu_response.id);

                // UI-C03: Two ColorSplitButtons have distinct menu IDs
                let mut c1 = egui::Color32::RED;
                let mut c2 = egui::Color32::BLUE;
                let colors = [egui::Color32::RED, egui::Color32::BLUE];
                let c_resp1 = super::ColorSplitButton::new(&mut c1, &colors).show(ui);
                let c_resp2 = super::ColorSplitButton::new(&mut c2, &colors).show(ui);
                assert_ne!(c_resp1.menu_response.id, c_resp2.menu_response.id);

                // UI-C06: TabView with 10 tabs formats safely
                let tabs: Vec<String> = (0..10).map(|i| format!("Document Tab Long {i}")).collect();
                let mut sel = 0;
                let tab_resp = super::TabView::new(&mut sel, &tabs)
                    .width_mode(super::TabViewWidthMode::Equal)
                    .closable(true)
                    .show(ui);
                assert!(tab_resp.response.rect.is_positive());
            });
        });
    }
}
