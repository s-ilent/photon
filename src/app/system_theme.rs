//! Live OS theme reading behind the System palette family and the UI font:
//! native-theme's platform readers (KDE `kdeglobals`, GNOME portal, macOS,
//! Windows) resolved into Photon tokens, plus the XDG settings portal
//! (`org.freedesktop.appearance` / `color-scheme`) as the dark/light report
//! where winit supplies none (winit 0.30 reports no theme on Linux: X11
//! returns `None`, Wayland only an app-set CSD theme). Every read is
//! best-effort — a failing reader leaves `None` and callers fall back to the
//! bundled Breeze constants / fontconfig substitute.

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

/// Windows' `UISettings::GetColorValue(Background)` reports the *system*
/// background, which Windows 11 returns as pure black in dark mode. That is
/// not the WinUI app surface a window fill wants, and the reader also copies
/// it into `surface_color`, so `bg`, `surface` and `well` all collapse to
/// black. Substitute the WinUI 11 solid background and card surface for a
/// pure-black read; every other platform passes through untouched.
#[cfg(target_os = "windows")]
fn platform_surfaces(
    bg: egui::Color32,
    surface: egui::Color32,
    dark: bool,
) -> (egui::Color32, egui::Color32) {
    const WINUI_DARK_BG: egui::Color32 = egui::Color32::from_rgb(0x20, 0x20, 0x20);
    const WINUI_DARK_SURFACE: egui::Color32 = egui::Color32::from_rgb(0x2d, 0x2d, 0x2d);
    if dark && bg == egui::Color32::BLACK {
        let surface = if surface == egui::Color32::BLACK {
            WINUI_DARK_SURFACE
        } else {
            surface
        };
        (WINUI_DARK_BG, surface)
    } else {
        (bg, surface)
    }
}

#[cfg(not(target_os = "windows"))]
fn platform_surfaces(
    bg: egui::Color32,
    surface: egui::Color32,
    _dark: bool,
) -> (egui::Color32, egui::Color32) {
    (bg, surface)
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
    let (bg, surface) = platform_surfaces(
        color(d.background_color),
        color(d.surface_color),
        dark,
    );
    let accent = color(d.accent_color);
    let well = if dark {
        mix(bg, egui::Color32::BLACK, 0.35)
    } else {
        egui::Color32::WHITE
    };
    Palette {
        bg,
        surface,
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

use eframe::egui;

/// Map the portal's `color-scheme` value: 1 prefers dark, 2 prefers light,
/// anything else (0 = no preference) is unknown.
pub(crate) fn theme_from_color_scheme(value: u32) -> Option<egui::Theme> {
    match value {
        1 => Some(egui::Theme::Dark),
        2 => Some(egui::Theme::Light),
        _ => None,
    }
}

/// Spawn the portal watcher. Returns a receiver of theme reports; a failed
/// connection yields a receiver that never produces a value and the app
/// keeps today's behaviour (unknown → dark variant). The thread outlives
/// nothing: it exits when the receiver is dropped.
#[cfg(target_os = "linux")]
pub(crate) fn spawn_portal_watcher() -> Option<std::sync::mpsc::Receiver<Option<egui::Theme>>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("system-theme-portal".into())
        .spawn(move || portal_watcher(&tx))
        .ok()
        .map(|_| rx)
}

/// No-op off Linux: winit delivers the OS theme report there (Windows,
/// macOS), so no portal is needed.
#[cfg(not(target_os = "linux"))]
pub(crate) fn spawn_portal_watcher() -> Option<std::sync::mpsc::Receiver<Option<egui::Theme>>> {
    None
}

/// Connect to the session bus, read the current colour scheme once, then
/// forward every change. Any early failure just ends the thread.
#[cfg(target_os = "linux")]
fn portal_watcher(tx: &std::sync::mpsc::Sender<Option<egui::Theme>>) {
    use zbus::zvariant::Value;

    let Ok(conn) = zbus::blocking::Connection::session() else {
        return;
    };
    let Ok(settings) = zbus::blocking::Proxy::new(
        &conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    ) else {
        return;
    };
    // Subscribe before the initial read so a change in between cannot be
    // missed; zbus buffers the signals until the iterator is polled.
    let Ok(signals) = settings.receive_signal_with_args(
        "SettingChanged",
        &[(0, "org.freedesktop.appearance"), (1, "color-scheme")],
    ) else {
        return;
    };
    let Ok(reply) = settings.call_method(
        "ReadOne",
        &("org.freedesktop.appearance", "color-scheme"),
    ) else {
        return;
    };
    let Ok(Value::U32(scheme)) = reply.body().deserialize::<Value>() else {
        return;
    };
    if tx.send(theme_from_color_scheme(scheme)).is_err() {
        return;
    }
    for signal in signals {
        let Ok((_, _, Value::U32(value))) =
            signal.body().deserialize::<(String, String, Value)>()
        else {
            continue;
        };
        if tx.send(theme_from_color_scheme(value)).is_err() {
            return;
        }
    }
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

    #[test]
    fn color_scheme_values_map_to_themes() {
        assert_eq!(theme_from_color_scheme(1), Some(egui::Theme::Dark));
        assert_eq!(theme_from_color_scheme(2), Some(egui::Theme::Light));
        // 0 = no preference; anything else is out of contract.
        assert_eq!(theme_from_color_scheme(0), None);
        assert_eq!(theme_from_color_scheme(7), None);
    }

    /// Windows 11 reports a pure-black system background in dark mode, which
    /// would collapse `bg`, `surface` and `well` onto black. The substitution
    /// must fire only for that read, and never touch a real colour.
    #[test]
    fn black_system_background_is_replaced_on_windows() {
        let black = egui::Color32::BLACK;
        let (bg, surface) = platform_surfaces(black, black, true);
        if cfg!(target_os = "windows") {
            assert_ne!(bg, black, "dark bg must not stay black");
            assert_ne!(surface, black, "dark surface must not stay black");
            assert_ne!(bg, surface, "bg and surface must stay distinguishable");
        } else {
            assert_eq!((bg, surface), (black, black), "other platforms pass through");
        }
        // A real colour is never rewritten, and light mode is never touched.
        let real = egui::Color32::from_rgb(0x20, 0x20, 0x20);
        assert_eq!(platform_surfaces(real, real, true), (real, real));
        assert_eq!(platform_surfaces(black, black, false), (black, black));
    }
}
