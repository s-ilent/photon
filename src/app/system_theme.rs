//! Live OS theme reading behind the System palette family and the UI font:
//! native-theme's platform readers (KDE `kdeglobals`, GNOME portal, macOS,
//! Windows) resolved into Photon's tokens. Every read is best-effort — a
//! failing reader leaves `None` and callers fall back to the bundled Breeze
//! constants / fontconfig substitute.

use crate::app::theme::Palette;

/// What one successful system read produced. `dark`/`light` are both always
/// attempted: the OS supplies both variants, and the Appearance setting —
/// not the OS — picks which one Photon shows.
#[derive(Debug, Clone, Default)]
pub(crate) struct SystemTheme {
    pub(crate) dark: Option<Palette>,
    pub(crate) light: Option<Palette>,
    /// The OS-configured UI font, for the startup font resolution.
    pub(crate) font: Option<FontChoice>,
}

/// A font family the platform says it draws its UI in, plus its weight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FontChoice {
    pub(crate) family: String,
    pub(crate) weight: u16,
}

impl SystemTheme {
    /// Read the OS theme now. On Linux this may parse `kdeglobals` and talk
    /// to the portal; call it at startup and on theme flips, not per frame.
    pub(crate) fn read() -> Self {
        let sys = match native_theme::SystemTheme::from_system() {
            Ok(sys) => sys,
            Err(e) => {
                log::info!("system theme unavailable, using Breeze fallback: {e}");
                return Self::default();
            }
        };
        Self {
            dark: Some(palette_from(&sys.dark, true)),
            light: Some(palette_from(&sys.light, false)),
            font: font_from(&sys),
        }
    }

    /// The variant an appearance setting resolves to, if the read produced
    /// one.
    pub(crate) fn pick(&self, dark: bool) -> Option<Palette> {
        if dark { self.dark } else { self.light }
    }
}

/// Map a resolved theme's defaults onto Photon's twelve tokens. The reader
/// supplies no hover/recessed fills, so those derive like the bundled
/// families' tints: hover is a 15% accent tint over `bg` (the Breeze
/// pattern), the well darkens `bg` (dark) or whitens (light).
fn palette_from(theme: &native_theme::theme::ResolvedTheme, dark: bool) -> Palette {
    use native_theme::color::Rgba;
    let d = &theme.defaults;
    let color = |c: Rgba| egui::Color32::from_rgb(c.r, c.g, c.b);
    let mix = |a: egui::Color32, b: egui::Color32, t: f32| {
        let lerp = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
        egui::Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
    };
    let bg = color(d.background_color);
    let accent = color(d.accent_color);
    let well = if dark {
        mix(bg, egui::Color32::BLACK, 0.35)
    } else {
        egui::Color32::WHITE
    };
    Palette {
        bg,
        surface: color(d.surface_color),
        surface_hover: mix(bg, accent, 0.15),
        well,
        stroke: color(d.border.color),
        fg: color(d.text_color),
        subdued: color(d.muted_color),
        accent,
        on_accent: color(d.accent_text_color),
        error: color(d.danger_color),
        warning: color(d.warning_color),
        ok: color(d.success_color),
        dark,
    }
}

/// The OS UI font. Only the family and weight are taken — the size stays
/// Photon's own setting.
fn font_from(sys: &native_theme::SystemTheme) -> Option<FontChoice> {
    let font = &sys.pick(sys.mode).defaults.font;
    if font.family.is_empty() {
        return None;
    }
    Some(FontChoice {
        family: font.family.to_string(),
        weight: font.weight,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_produces_complete_tokens_or_none() {
        let sys = SystemTheme::read();
        // On a machine with a working reader both variants are complete and
        // carry their dark flag; with none, everything is the fallback.
        if let Some(p) = sys.dark {
            assert!(p.dark);
            assert_eq!(p.tokens().len(), 12);
        }
        if let Some(p) = sys.light {
            assert!(!p.dark);
        }
    }
}
