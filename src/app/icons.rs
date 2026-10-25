//! Fluent icon glyphs resolved from the vendored catalog by name. The
//! catalog is generated from the shipped font, so a name looked up here is
//! exactly the shape the font draws — the `FluentIcon` enum's non-Windows
//! codepoint arms are hand-maintained and draw different shapes for several
//! names, which is why Photon never uses the enum for its own chrome.
//!
//! Every name referenced from Photon code is listed in [`USED`] and covered
//! by a test, so a typo fails loudly instead of drawing tofu.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Icon names Photon's chrome uses, with the surface that draws them. The
/// completeness test resolves each one against the catalog.
#[cfg(test)]
pub(crate) const USED: &[&str] = &[
    // toolbar
    "FolderOpen",
    "Save",
    "Copy",
    "Paste",
    "CopyTo",
    "Cut",
    "OpenPane",
    "ChevronLeft",
    "ChevronRight",
    "FullScreen",
    "Zoom",
    "Mouse",
    "Info",
    "Settings",
    // info bar transport
    "Play",
    "Pause",
    // overlay
    "ErrorBadge",
    "Help",
    // sidebar file types
    "Document",
    "Picture",
    "Photo",
    "Library",
    "Brightness",
    // batch status
    "CheckMark",
    "SubtractBold",
    "ChromeClose",
];

fn map() -> &'static HashMap<&'static str, char> {
    static MAP: OnceLock<HashMap<&'static str, char>> = OnceLock::new();
    MAP.get_or_init(|| {
        fluent_egui::winui::fluent_icon_catalog()
            .iter()
            .map(|e| (e.name.as_str(), e.glyph))
            .collect()
    })
}

/// The glyph the font draws for `name`; panics only in tests, `None` draws
/// nothing at the call sites (which then show their text fallback).
pub(crate) fn glyph(name: &str) -> Option<char> {
    map().get(name).copied()
}

/// `glyph` as a string for widget text APIs; `None` yields an empty string.
pub(crate) fn text(name: &str) -> String {
    glyph(name).map(|c| c.to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_used_icon_name_resolves_in_the_catalog() {
        for name in USED {
            assert!(
                glyph(name).is_some(),
                "icon name {name:?} is not in the catalog"
            );
        }
    }
}
