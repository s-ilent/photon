//! System dark/light on Linux. winit 0.30 reports no theme there — X11
//! returns `None` and Wayland only exposes an app-set CSD theme — so egui's
//! `raw.system_theme` never arrives and `Appearance::System` cannot follow
//! the OS. The XDG settings portal (`org.freedesktop.appearance` /
//! `color-scheme`) is what KDE and GNOME both publish; a watcher thread
//! mirrors it onto a channel the main thread polls, and the value fills the
//! report wherever winit leaves it unset.
//!
//! Actual system colours beyond dark/light (accent, widget fills) are not
//! reachable through any egui/winit signal — the palette stays the fixed
//! Breeze presets.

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
    fn color_scheme_values_map_to_themes() {
        assert_eq!(theme_from_color_scheme(1), Some(egui::Theme::Dark));
        assert_eq!(theme_from_color_scheme(2), Some(egui::Theme::Light));
        // 0 = no preference; anything else is out of contract.
        assert_eq!(theme_from_color_scheme(0), None);
        assert_eq!(theme_from_color_scheme(7), None);
    }
}
