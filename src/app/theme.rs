use crate::app::{Appearance, PaletteFamily};
use eframe::egui;

/// The named colour tokens every palette variant fills. UI code reads them
/// through [`palette`] instead of hardcoding a theme colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Palette {
    /// Window and panel fill.
    pub(crate) bg: egui::Color32,
    /// Raised widget fill at rest (buttons, checkboxes).
    pub(crate) surface: egui::Color32,
    /// Raised widget fill under the pointer.
    pub(crate) surface_hover: egui::Color32,
    /// Recessed fill (text edits, scroll wells).
    pub(crate) well: egui::Color32,
    /// Separators, window outlines, noninteractive strokes.
    pub(crate) stroke: egui::Color32,
    /// Primary text.
    pub(crate) fg: egui::Color32,
    /// Secondary text and chrome.
    pub(crate) subdued: egui::Color32,
    /// Selection fill and pressed widget fill.
    pub(crate) accent: egui::Color32,
    /// Text and icons over `accent` (selection, pressed widgets). This is
    /// `bg` for the Dracula/Nord/Solarized variants and Breeze's published
    /// `#fcfcfc` for the System family.
    pub(crate) on_accent: egui::Color32,
    pub(crate) error: egui::Color32,
    pub(crate) warning: egui::Color32,
    pub(crate) ok: egui::Color32,
    /// Whether this is a dark variant.
    pub(crate) dark: bool,
}

impl Palette {
    pub(crate) const fn dracula_dark() -> Self {
        Self {
            bg: egui::Color32::from_rgb(40, 42, 54),
            surface: egui::Color32::from_rgb(68, 71, 90),
            surface_hover: egui::Color32::from_rgb(98, 114, 164),
            well: egui::Color32::from_rgb(30, 31, 41),
            stroke: egui::Color32::from_rgb(68, 71, 90),
            fg: egui::Color32::from_rgb(248, 248, 242),
            // Near Dracula's comment blue; lightened to clear 4.5:1 on `bg`.
            subdued: egui::Color32::from_rgb(142, 146, 166),
            accent: egui::Color32::from_rgb(189, 147, 249),
            on_accent: egui::Color32::from_rgb(40, 42, 54),
            error: egui::Color32::from_rgb(255, 85, 85),
            warning: egui::Color32::from_rgb(255, 184, 108),
            ok: egui::Color32::from_rgb(80, 250, 123),
            dark: true,
        }
    }

    /// Alucard, Dracula's published light counterpart (dracula-theme spec):
    /// background, Selection, Foreground, Comment, Purple, Red, Orange,
    /// Green. `surface_hover` and `well` are derived tints.
    pub(crate) const fn alucard_light() -> Self {
        Self {
            bg: egui::Color32::from_rgb(255, 251, 235),
            surface: egui::Color32::from_rgb(207, 207, 222),
            // Selection darkened: the raised fill needs a visible hover step.
            surface_hover: egui::Color32::from_rgb(191, 191, 210),
            well: egui::Color32::from_rgb(255, 255, 255),
            stroke: egui::Color32::from_rgb(207, 207, 222),
            fg: egui::Color32::from_rgb(31, 31, 31),
            subdued: egui::Color32::from_rgb(108, 102, 75),
            accent: egui::Color32::from_rgb(100, 74, 201),
            on_accent: egui::Color32::from_rgb(255, 251, 235),
            error: egui::Color32::from_rgb(203, 58, 42),
            warning: egui::Color32::from_rgb(163, 77, 20),
            ok: egui::Color32::from_rgb(20, 113, 10),
            dark: false,
        }
    }

    /// Solarized Dark: base03/base02 surfaces, base1/base0 text, blue accent,
    /// Solarized red/orange/green semantics.
    pub(crate) const fn solarized_dark() -> Self {
        Self {
            bg: egui::Color32::from_rgb(0, 43, 54),
            surface: egui::Color32::from_rgb(7, 54, 66),
            // base02 lifted toward base01; base01 itself leaves base1 text
            // below 3:1.
            surface_hover: egui::Color32::from_rgb(11, 57, 68),
            well: egui::Color32::from_rgb(0, 33, 43),
            stroke: egui::Color32::from_rgb(88, 110, 117),
            fg: egui::Color32::from_rgb(147, 161, 161),
            subdued: egui::Color32::from_rgb(131, 148, 150),
            accent: egui::Color32::from_rgb(38, 139, 210),
            on_accent: egui::Color32::from_rgb(0, 43, 54),
            error: egui::Color32::from_rgb(220, 50, 47),
            warning: egui::Color32::from_rgb(203, 75, 22),
            ok: egui::Color32::from_rgb(133, 153, 0),
            dark: true,
        }
    }

    /// Solarized Light: base3/base2 surfaces, base02/base01 text, blue
    /// accent. `surface_hover` and `well` are derived shades.
    pub(crate) const fn solarized_light() -> Self {
        Self {
            bg: egui::Color32::from_rgb(253, 246, 227),
            surface: egui::Color32::from_rgb(238, 232, 213),
            // base2 darkened one step for the hover fill.
            surface_hover: egui::Color32::from_rgb(230, 223, 204),
            well: egui::Color32::from_rgb(255, 255, 255),
            stroke: egui::Color32::from_rgb(147, 161, 161),
            fg: egui::Color32::from_rgb(7, 54, 66),
            subdued: egui::Color32::from_rgb(88, 110, 117),
            accent: egui::Color32::from_rgb(38, 139, 210),
            // base03 reads on the blue in both variants.
            on_accent: egui::Color32::from_rgb(0, 43, 54),
            error: egui::Color32::from_rgb(220, 50, 47),
            warning: egui::Color32::from_rgb(203, 75, 22),
            ok: egui::Color32::from_rgb(133, 153, 0),
            dark: false,
        }
    }

    /// Nord Dark: Polar Night (surfaces), Snow Storm (text), Frost accent,
    /// Aurora semantics. `well` is Polar Night darkened.
    pub(crate) const fn nord_dark() -> Self {
        Self {
            bg: egui::Color32::from_rgb(46, 52, 64),
            surface: egui::Color32::from_rgb(59, 66, 82),
            surface_hover: egui::Color32::from_rgb(67, 76, 94),
            well: egui::Color32::from_rgb(36, 41, 51),
            stroke: egui::Color32::from_rgb(76, 86, 106),
            fg: egui::Color32::from_rgb(236, 239, 244),
            subdued: egui::Color32::from_rgb(216, 222, 233),
            accent: egui::Color32::from_rgb(136, 192, 208),
            on_accent: egui::Color32::from_rgb(46, 52, 64),
            error: egui::Color32::from_rgb(191, 97, 106),
            warning: egui::Color32::from_rgb(235, 203, 139),
            ok: egui::Color32::from_rgb(163, 190, 140),
            dark: true,
        }
    }

    /// Nord Light (derived): Snow Storm surfaces, Polar Night text, Frost
    /// accent. The Aurora semantics are darkened to read on the light base;
    /// `stroke`, `well` and the hover tint are derived.
    pub(crate) const fn nord_light() -> Self {
        Self {
            bg: egui::Color32::from_rgb(236, 239, 244),
            surface: egui::Color32::from_rgb(229, 233, 240),
            surface_hover: egui::Color32::from_rgb(216, 222, 233),
            well: egui::Color32::from_rgb(255, 255, 255),
            stroke: egui::Color32::from_rgb(194, 203, 217),
            fg: egui::Color32::from_rgb(46, 52, 64),
            subdued: egui::Color32::from_rgb(76, 86, 106),
            accent: egui::Color32::from_rgb(94, 129, 172),
            on_accent: egui::Color32::from_rgb(255, 255, 255),
            error: egui::Color32::from_rgb(176, 64, 74),
            warning: egui::Color32::from_rgb(163, 93, 31),
            ok: egui::Color32::from_rgb(79, 122, 55),
            dark: false,
        }
    }

    /// KDE Breeze light (native-theme's bundled preset): accent #3daee9,
    /// bg #eff0f1, text #232629, surface #ffffff, muted #707d8a, border
    /// #bcc0bf. The hover fill is a 15% accent tint over `bg`.
    pub(crate) const fn system_light() -> Self {
        Self {
            bg: egui::Color32::from_rgb(239, 240, 241),
            surface: egui::Color32::from_rgb(255, 255, 255),
            surface_hover: egui::Color32::from_rgb(212, 230, 240),
            well: egui::Color32::from_rgb(255, 255, 255),
            stroke: egui::Color32::from_rgb(188, 192, 191),
            fg: egui::Color32::from_rgb(35, 38, 41),
            subdued: egui::Color32::from_rgb(112, 125, 138),
            accent: egui::Color32::from_rgb(61, 174, 233),
            on_accent: egui::Color32::from_rgb(252, 252, 252),
            error: egui::Color32::from_rgb(218, 68, 83),
            warning: egui::Color32::from_rgb(246, 116, 0),
            ok: egui::Color32::from_rgb(39, 174, 96),
            dark: false,
        }
    }

    /// KDE Breeze dark (same preset): bg #202326, text #fcfcfc, surface
    /// #141618, muted #a1a9b1, border #4d545b. The hover fill is a 15%
    /// accent tint over `bg`.
    pub(crate) const fn system_dark() -> Self {
        Self {
            bg: egui::Color32::from_rgb(32, 35, 38),
            surface: egui::Color32::from_rgb(20, 22, 24),
            surface_hover: egui::Color32::from_rgb(36, 56, 67),
            well: egui::Color32::from_rgb(20, 22, 24),
            stroke: egui::Color32::from_rgb(77, 84, 91),
            fg: egui::Color32::from_rgb(252, 252, 252),
            subdued: egui::Color32::from_rgb(161, 169, 177),
            accent: egui::Color32::from_rgb(61, 174, 233),
            on_accent: egui::Color32::from_rgb(252, 252, 252),
            error: egui::Color32::from_rgb(218, 68, 83),
            warning: egui::Color32::from_rgb(246, 116, 0),
            ok: egui::Color32::from_rgb(39, 174, 96),
            dark: true,
        }
    }

    /// The variant a setting resolves to. `os_theme` is the OS dark/light
    /// report (used by Follow system); `sys_palette` is the live OS palette
    /// for the System family, already picked for the appearance — ignored
    /// for the other families, and `None` (read failed) falls back to the
    /// bundled Breeze variant.
    pub(crate) fn effective(
        appearance: Appearance,
        family: PaletteFamily,
        os_theme: Option<egui::Theme>,
        sys_palette: Option<Palette>,
    ) -> Self {
        let dark = match appearance {
            Appearance::Dark => true,
            Appearance::Light => false,
            Appearance::System => os_theme != Some(egui::Theme::Light),
        };
        if dark {
            Self::dark_with(family, sys_palette)
        } else {
            Self::light_with(family, sys_palette)
        }
    }

    pub(crate) fn dark_with(family: PaletteFamily, system: Option<Palette>) -> Self {
        match family {
            PaletteFamily::Dracula => Self::dracula_dark(),
            PaletteFamily::Solarized => Self::solarized_dark(),
            PaletteFamily::Nord => Self::nord_dark(),
            PaletteFamily::System => system.unwrap_or_else(Palette::system_dark),
            PaletteFamily::Fluent => fluent_palette(fluent_egui::winui::FluentTheme::Dark),
        }
    }

    pub(crate) fn light_with(family: PaletteFamily, system: Option<Palette>) -> Self {
        match family {
            PaletteFamily::Dracula => Self::alucard_light(),
            PaletteFamily::Solarized => Self::solarized_light(),
            PaletteFamily::Nord => Self::nord_light(),
            PaletteFamily::System => system.unwrap_or_else(Palette::system_light),
            PaletteFamily::Fluent => fluent_palette(fluent_egui::winui::FluentTheme::Light),
        }
    }

    /// Every named token, for the completeness test.
    #[cfg(test)]
    pub(crate) fn tokens(&self) -> [(&'static str, egui::Color32); 12] {
        [
            ("bg", self.bg),
            ("surface", self.surface),
            ("surface_hover", self.surface_hover),
            ("well", self.well),
            ("stroke", self.stroke),
            ("fg", self.fg),
            ("subdued", self.subdued),
            ("accent", self.accent),
            ("on_accent", self.on_accent),
            ("error", self.error),
            ("warning", self.warning),
            ("ok", self.ok),
        ]
    }
}

/// Map the vendored Fluent palette onto Photon's tokens. Fluent's colours are
/// layered materials with baked-in alpha, so every fill is forced opaque;
/// `well` and `stroke` are derived like the other families' tints (Fluent has
/// no opaque recessed-fill or separator token).
fn fluent_palette(theme: fluent_egui::winui::FluentTheme) -> Palette {
    use fluent_egui::winui::{BackdropKind, ThemeConfig, palette_with_config};
    let p = palette_with_config(
        ThemeConfig::new(theme)
            .with_backdrop(BackdropKind::None)
            .with_material_opacity(1.0),
    );
    let opaque = |c: egui::Color32| egui::Color32::from_rgb(c.r(), c.g(), c.b());
    Palette {
        bg: opaque(p.app_bg),
        surface: opaque(p.control_bg),
        surface_hover: opaque(p.control_hover),
        well: if theme.is_dark() {
            egui::Color32::from_rgb(0x18, 0x18, 0x18)
        } else {
            egui::Color32::WHITE
        },
        stroke: opaque(p.control_hover),
        fg: p.text_primary,
        subdued: p.text_secondary,
        accent: p.accent,
        on_accent: p.on_accent,
        error: opaque(p.danger),
        warning: p.warning,
        ok: p.success,
        dark: theme.is_dark(),
    }
}

/// The one chrome: 2 px widgets, 6 px windows and menus. Spacing stays at
/// egui's defaults. Palette colours never influence geometry.
use crate::ui::metrics::{CARD_RADIUS as LARGE_RADIUS, WIDGET_RADIUS};

/// Context key for the palette in use.
const PALETTE_KEY: &str = "photon_palette";

/// The active palette. Falls back to Dracula dark before the first
/// [`PhotonApp::apply_theme`] (and in tests that never apply a theme).
pub(crate) fn palette(ctx: &egui::Context) -> Palette {
    ctx.data(|data| data.get_temp::<Palette>(egui::Id::unique(PALETTE_KEY)))
        .unwrap_or_else(Palette::dracula_dark)
}

impl crate::app::PhotonApp {
    /// Apply `palette` to egui and publish it for [`palette`] readers.
    pub(crate) fn apply_theme(ctx: &egui::Context, palette: &Palette, font_size: f32) {
        let theme = if palette.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        // Keep egui's active theme style in step with the variant, so popups
        // and windows that resolve the theme themselves see the same mode.
        ctx.set_theme(theme);

        let mut visuals = if palette.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };

        visuals.panel_fill = palette.bg;
        visuals.window_fill = palette.bg;
        visuals.extreme_bg_color = palette.well;
        visuals.faint_bg_color = palette.surface;
        visuals.code_bg_color = palette.surface;
        visuals.hyperlink_color = palette.accent;
        visuals.weak_text_color = Some(palette.subdued);
        visuals.warn_fg_color = palette.warning;
        visuals.error_fg_color = palette.error;
        visuals.window_stroke = egui::Stroke::new(1.0_f32, palette.stroke);
        visuals.window_corner_radius = egui::CornerRadius::same(LARGE_RADIUS);
        visuals.menu_corner_radius = egui::CornerRadius::same(LARGE_RADIUS);
        visuals.selection.bg_fill = palette.accent;
        visuals.selection.stroke = egui::Stroke::new(1.0_f32, palette.on_accent);

        // Buttons and checkboxes read `weak_bg_fill`/`bg_fill` per state, so
        // both must be set: a raised surface at rest, a lifted hover, and the
        // accent when pressed. Controls are borderless.
        let radius = egui::CornerRadius::same(WIDGET_RADIUS);
        visuals.widgets.noninteractive.weak_bg_fill = palette.bg;
        visuals.widgets.noninteractive.bg_fill = palette.bg;
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, palette.fg);
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, palette.stroke);
        visuals.widgets.noninteractive.corner_radius = radius;

        visuals.widgets.inactive.weak_bg_fill = palette.surface;
        visuals.widgets.inactive.bg_fill = palette.surface;
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, palette.fg);
        visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.inactive.corner_radius = radius;

        visuals.widgets.hovered.weak_bg_fill = palette.surface_hover;
        visuals.widgets.hovered.bg_fill = palette.surface_hover;
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5_f32, palette.fg);
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, palette.fg);
        visuals.widgets.hovered.corner_radius = radius;

        visuals.widgets.active.weak_bg_fill = palette.accent;
        visuals.widgets.active.bg_fill = palette.accent;
        // Text over the accent pressed fill. egui derives
        // `strong_text_color()` from this colour, so `ui.strong` text and an
        // uncoloured `Spinner` would paint in `on_accent`; both set a colour
        // explicitly (see `ui::batch_window::header_label`, `ui::overlay`).
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.5_f32, palette.on_accent);
        visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.active.corner_radius = radius;

        visuals.widgets.open.weak_bg_fill = palette.surface_hover;
        visuals.widgets.open.bg_fill = palette.surface_hover;
        visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, palette.fg);
        visuals.widgets.open.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.open.corner_radius = radius;

        ctx.set_visuals(visuals);
        ctx.data_mut(|data| data.insert_temp(egui::Id::unique(PALETTE_KEY), *palette));
        apply_style(ctx, font_size);
    }

    /// Re-apply the palette the current settings resolve to. Also records the
    /// system theme the palette was derived from, so `sync_system_theme` can
    /// detect OS theme changes.
    pub(crate) fn apply_current_theme(&mut self, ctx: &egui::Context) {
        let system = self.reported_system_theme(ctx);
        let sys_palette = match self.settings.appearance {
            Appearance::Dark => self.system_theme.pick(true),
            Appearance::Light => self.system_theme.pick(false),
            Appearance::System => self.system_theme.pick(system != Some(egui::Theme::Light)),
        };
        let palette = Palette::effective(
            self.settings.appearance,
            self.settings.palette,
            system,
            sys_palette,
        );
        Self::apply_theme(ctx, &palette, self.settings.font_size);
        self.last_system_theme = if self.settings.appearance == Appearance::System {
            system
        } else {
            None
        };
    }

    /// The OS dark/light report: winit's, or the XDG settings portal's on
    /// Linux where winit has none (`app/system_theme.rs`).
    fn reported_system_theme(&mut self, ctx: &egui::Context) -> Option<egui::Theme> {
        self.poll_portal_theme();
        ctx.system_theme().or(self.portal_system_theme)
    }

    /// Drain the portal watcher's pending reports.
    fn poll_portal_theme(&mut self) {
        let Some(rx) = self.portal_theme_rx.as_ref() else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(update) => self.portal_system_theme = update,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                // The watcher died (no session bus, or the portal vanished):
                // keep the last report rather than snapping back to unknown.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            }
        }
    }

    /// Follow the OS theme while `Appearance::System` is selected: re-apply
    /// whenever the reported theme changes, including unknown → known. A
    /// flip also re-reads the live OS theme — the platform palette usually
    /// flips with it.
    pub(crate) fn sync_system_theme(&mut self, ctx: &egui::Context) {
        if self.settings.appearance != Appearance::System {
            self.last_system_theme = None;
            return;
        }
        let system = self.reported_system_theme(ctx);
        if self.last_system_theme != system {
            self.system_theme = crate::app::system_theme::SystemTheme::read();
            self.apply_current_theme(ctx);
        }
    }

    pub(crate) fn load_fonts(ctx: &egui::Context) {
        let mut fonts = egui::FontDefinitions::default();

        // The icon fonts go in ahead of the system UI font: a PUA codepoint
        // must reach the icon font, and CJK-capable UI fonts map parts of the
        // private-use area to their own glyphs (a Japanese UI font drew the
        // mouse/gear icons as unrelated shapes).
        #[cfg(feature = "phosphor-icons")]
        {
            egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
            if let Some(vec) = fonts.families.get_mut(&egui::FontFamily::Proportional)
                && let Some(at) = vec.iter().position(|n| n == "phosphor")
            {
                let name = vec.remove(at);
                vec.insert(0, name);
            }
        }

        if let Some(face) = system_ui_face() {
            fonts.font_data.insert(
                "system_ui".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(face.data.to_vec())),
            );
            if let Some(vec) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                vec.insert(0, "system_ui".to_owned());
            }
            if let Some(vec) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                vec.insert(0, "system_ui".to_owned());
            }
        }

        // Fluent widgets draw their icon glyphs from the vendored icon font
        // (needed in both builds — the Fluent controls use it internally).
        fluent_egui::winui::add_icon_font(&mut fonts);

        ctx.set_fonts(fonts);
    }
}

/// The OS UI font's bytes, best effort. The platform's own configured UI
/// font (KDE `kdeglobals`, GNOME, macOS, Windows) wins; a generic
/// `sans-serif` substitute is the second try. Total failure yields `None`
/// and Photon falls back to egui's bundled fonts — the fallback chain must
/// stay drawable, egui 0.37 panics on glyphs no font has.
fn system_ui_face() -> Option<native_theme::fonts::SystemFace> {
    use native_theme::fonts::system_face;
    use native_theme::theme::FontStyle;

    // The theme read also carries the OS-configured font choice; reuse it.
    let configured = crate::app::system_theme::SystemTheme::read().font;

    #[cfg(target_os = "macos")]
    let fallback_family = "SF Pro".to_owned();
    #[cfg(windows)]
    let fallback_family = "Segoe UI".to_owned();
    #[cfg(all(unix, not(target_os = "macos")))]
    let fallback_family = native_theme::fonts::substitute_family("sans-serif")
        .unwrap_or_else(|| "sans-serif".to_owned());

    let (family, weight) = match configured {
        Some(choice) => (choice.family, choice.weight),
        None => (fallback_family, 400),
    };
    system_face(&family, weight, FontStyle::Normal)
}

/// Apply the shared text style: no selectable text anywhere (Photon is a
/// viewer — egui's selectable labels engage a text-selection cursor with its
/// own scroll behavior) and the user's font size on every text style.
fn apply_style(ctx: &egui::Context, font_size: f32) {
    let mut style = (*ctx.global_style()).clone();
    style.interaction.selectable_labels = false;
    // One metrics vocabulary: egui-native controls take the same control
    // height and padding the Fluent widgets use, so a form row lines up
    // whatever draws each control.
    style.spacing.button_padding = egui::vec2(
        crate::ui::metrics::BUTTON_PAD_X,
        crate::ui::metrics::BUTTON_PAD_Y,
    );
    style.spacing.interact_size.y = crate::ui::metrics::CONTROL_HEIGHT;
    for text_style in [
        egui::TextStyle::Body,
        egui::TextStyle::Monospace,
        egui::TextStyle::Button,
        egui::TextStyle::Heading,
    ] {
        if let Some(font_id) = style.text_styles.get_mut(&text_style) {
            font_id.size = font_size;
        }
    }
    ctx.set_global_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// sRGB relative luminance (WCAG 2.x).
    fn relative_luminance(color: egui::Color32) -> f32 {
        fn linear(value: u8) -> f32 {
            let channel = value as f32 / 255.0;
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }

    fn contrast_ratio(a: egui::Color32, b: egui::Color32) -> f32 {
        let (a, b) = (relative_luminance(a), relative_luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Legibility floors per token role. Breeze publishes its warning/success
    /// tones as fill colours; they sit below normal-text guidance, so those
    /// roles and `on_accent` use the lower floors and are used for short
    /// labels and icons.
    const MIN_FG: f32 = 5.5;
    const MIN_SUBDUED: f32 = 3.5;
    const MIN_ERROR: f32 = 3.0;
    const MIN_WARNING: f32 = 2.4;
    const MIN_OK: f32 = 2.5;
    const MIN_ON_ACCENT: f32 = 2.4;
    const MIN_ON_SURFACE: f32 = 4.0;

    fn variants() -> [(&'static str, Palette); 10] {
        [
            ("Dracula Dark", Palette::dracula_dark()),
            ("Alucard Light", Palette::alucard_light()),
            ("Solarized Light", Palette::solarized_light()),
            ("Solarized Dark", Palette::solarized_dark()),
            ("Nord Light", Palette::nord_light()),
            ("Nord Dark", Palette::nord_dark()),
            ("System Light", Palette::system_light()),
            ("System Dark", Palette::system_dark()),
            (
                "Fluent Light",
                Palette::light_with(PaletteFamily::Fluent, None),
            ),
            (
                "Fluent Dark",
                Palette::dark_with(PaletteFamily::Fluent, None),
            ),
        ]
    }

    fn assert_legible(name: &str, palette: Palette) {
        let ratio = |a, b| contrast_ratio(a, b);
        let check = |token: &str, color, floor: f32, against| {
            let value = ratio(color, against);
            assert!(
                value >= floor,
                "{name}: {token} {value:.2} < {floor} (against {against:?})"
            );
        };
        check("fg/bg", palette.fg, MIN_FG, palette.bg);
        check("subdued/bg", palette.subdued, MIN_SUBDUED, palette.bg);
        check("error/bg", palette.error, MIN_ERROR, palette.bg);
        check("warning/bg", palette.warning, MIN_WARNING, palette.bg);
        check("ok/bg", palette.ok, MIN_OK, palette.bg);
        check(
            "on_accent/accent",
            palette.on_accent,
            MIN_ON_ACCENT,
            palette.accent,
        );
        // Raised surfaces carry the same text; guard their hover and rest
        // fills too.
        check("fg/surface", palette.fg, MIN_ON_SURFACE, palette.surface);
        check(
            "fg/surface_hover",
            palette.fg,
            MIN_ON_SURFACE,
            palette.surface_hover,
        );
    }

    #[test]
    fn every_variant_meets_the_contrast_floor() {
        for (name, palette) in variants() {
            assert_legible(name, palette);
        }
    }

    #[test]
    fn every_variant_fills_the_token_set() {
        let expected = [
            "bg",
            "surface",
            "surface_hover",
            "well",
            "stroke",
            "fg",
            "subdued",
            "accent",
            "on_accent",
            "error",
            "warning",
            "ok",
        ];
        for (name, palette) in variants() {
            let tokens = palette.tokens();
            assert_eq!(tokens.len(), expected.len(), "{name}: token count");
            for (index, (token, color)) in tokens.iter().enumerate() {
                assert_eq!(*token, expected[index], "{name}: token order");
                assert_ne!(
                    *color,
                    egui::Color32::TRANSPARENT,
                    "{name}: {token} is transparent"
                );
            }
        }
    }

    #[test]
    fn appearance_selects_the_variant_and_falls_back_to_dark() {
        assert_eq!(
            Palette::effective(
                Appearance::Light,
                PaletteFamily::Nord,
                Some(egui::Theme::Dark),
                None
            ),
            Palette::nord_light()
        );
        assert_eq!(
            Palette::effective(
                Appearance::Dark,
                PaletteFamily::Nord,
                Some(egui::Theme::Light),
                None
            ),
            Palette::nord_dark()
        );
        assert_eq!(
            Palette::effective(
                Appearance::System,
                PaletteFamily::Solarized,
                Some(egui::Theme::Light),
                None
            ),
            Palette::solarized_light()
        );
        assert_eq!(
            Palette::effective(
                Appearance::System,
                PaletteFamily::Solarized,
                Some(egui::Theme::Dark),
                None
            ),
            Palette::solarized_dark()
        );
        // Unknown system theme: dark variant.
        assert_eq!(
            Palette::effective(Appearance::System, PaletteFamily::Dracula, None, None),
            Palette::dracula_dark()
        );
    }

    #[test]
    fn follow_system_reapplies_on_change_and_unknown() {
        let ctx = egui::Context::default();
        let mut app = crate::app::PhotonApp::new();
        app.settings.appearance = Appearance::System;
        app.settings.palette = PaletteFamily::Nord;

        let pass = |system: Option<egui::Theme>, app: &mut crate::app::PhotonApp| {
            ctx.begin_pass(egui::RawInput {
                system_theme: system,
                ..Default::default()
            });
            app.sync_system_theme(&ctx);
            let active = palette(&ctx);
            let mut output = ctx.end_pass();
            output.textures_delta.clear();
            active
        };

        assert_eq!(
            pass(Some(egui::Theme::Dark), &mut app),
            Palette::nord_dark()
        );
        // A reported change re-applies that frame.
        assert_eq!(
            pass(Some(egui::Theme::Light), &mut app),
            Palette::nord_light()
        );
        // Losing the report falls back to the dark variant.
        assert_eq!(pass(None, &mut app), Palette::nord_dark());
        // Unknown -> known also re-applies.
        assert_eq!(
            pass(Some(egui::Theme::Light), &mut app),
            Palette::nord_light()
        );
    }

    /// On Linux the winit report is always None; the XDG portal's value
    /// (drained into `portal_system_theme`) must drive the follow-system
    /// re-apply in its place.
    #[test]
    fn portal_report_drives_follow_system_when_winit_reports_nothing() {
        let ctx = egui::Context::default();
        let mut app = crate::app::PhotonApp::new();
        app.settings.appearance = Appearance::System;
        app.settings.palette = PaletteFamily::Nord;

        let pass = |app: &mut crate::app::PhotonApp| {
            ctx.begin_pass(egui::RawInput::default());
            app.sync_system_theme(&ctx);
            let active = palette(&ctx);
            let mut output = ctx.end_pass();
            output.textures_delta.clear();
            active
        };

        // The watcher's initial report lands.
        app.portal_system_theme = Some(egui::Theme::Light);
        assert_eq!(pass(&mut app), Palette::nord_light());
        // A portal update re-applies that frame.
        app.portal_system_theme = Some(egui::Theme::Dark);
        assert_eq!(pass(&mut app), Palette::nord_dark());
        // Losing the report (portal gone, scheme "no preference") falls back
        // to the dark variant.
        app.portal_system_theme = None;
        assert_eq!(pass(&mut app), Palette::nord_dark());
    }

    /// Palette colour never changes geometry: every variant applies egui's
    /// default spacing and the same radii.
    #[test]
    fn every_palette_uses_the_standard_chrome() {
        let ctx = egui::Context::default();
        for (name, palette) in variants() {
            crate::app::PhotonApp::apply_theme(&ctx, &palette, 14.0);
            let style = ctx.global_style();
            // Everything is egui's default except the two metrics the
            // vocabulary pins (see `apply_style`): the button padding and the
            // control height the Fluent widgets also use.
            let expected = egui::Spacing {
                button_padding: egui::vec2(
                    crate::ui::metrics::BUTTON_PAD_X,
                    crate::ui::metrics::BUTTON_PAD_Y,
                ),
                interact_size: egui::vec2(40.0, crate::ui::metrics::CONTROL_HEIGHT),
                ..egui::Spacing::default()
            };
            assert_eq!(style.spacing, expected, "{name}: spacing");
            assert_eq!(
                style.visuals.widgets.inactive.corner_radius,
                egui::CornerRadius::same(WIDGET_RADIUS),
                "{name}: widget radius"
            );
            assert_eq!(
                style.visuals.window_corner_radius,
                egui::CornerRadius::same(LARGE_RADIUS),
                "{name}: window radius"
            );
            assert_eq!(
                style.visuals.menu_corner_radius,
                egui::CornerRadius::same(LARGE_RADIUS),
                "{name}: menu radius"
            );
        }
    }
}
