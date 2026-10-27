//! Chrome icon glyphs, resolved from semantic names.
//!
//! Two sets ship behind one interface:
//! - the default: Fluent catalog glyphs, resolved **by name** — the catalog
//!   is generated from the shipped font, and only shapes verified on the
//!   `icon_sheet` render check are used (the CrossPlatform font fills many
//!   codepoints with unrelated glyphs, so a name proves nothing by itself);
//! - `--features phosphor-icons`: the previous Phosphor set, the same
//!   semantic names onto `egui_phosphor::regular` constants.
//!
//! A name the active set has no glyph for is `None`; the call sites then draw
//! their token fallback (`widgets::minus_line`, `widgets::question_badge`).

#[cfg(not(feature = "phosphor-icons"))]
use std::collections::HashMap;
#[cfg(not(feature = "phosphor-icons"))]
use std::sync::OnceLock;

/// Every semantic name the chrome asks for. The completeness test resolves
/// each one in the active set, or accepts it as a token-fallback name.
#[cfg(test)]
pub(crate) const USED: &[&str] = &[
    // toolbar
    "OpenFile",
    "Save",
    "Copy",
    "Paste",
    "Switch",
    "Cut",
    "OpenPane",
    "ChevronRight",
    "ChevronLeft",
    "FullScreen",
    "Zoom",
    "AlphaOpaque",
    "Mouse",
    "Info",
    "Settings",
    // info bar transport
    "Play",
    "Pause",
    // overlay + batch marks
    "ErrorMark",
    "QuestionMark",
    "MinusMark",
    "ChromeClose",
    // sidebar file types
    "FileImage",
    "FilePhoto",
    "FileLayers",
    "FileHdr",
    "FileGeneric",
    "CheckMark",
    "Sort",
];

/// Names the Fluent set has no verified glyph for; drawn with tokens.
#[cfg(test)]
const TOKEN_FALLBACKS: &[&str] = &["MinusMark", "QuestionMark"];

#[cfg(not(feature = "phosphor-icons"))]
fn lookup(name: &str) -> Option<char> {
    fn catalog() -> &'static HashMap<&'static str, char> {
        static MAP: OnceLock<HashMap<&'static str, char>> = OnceLock::new();
        MAP.get_or_init(|| {
            fluent_egui::winui::fluent_icon_catalog()
                .iter()
                .map(|e| (e.name.as_str(), e.glyph))
                .collect()
        })
    }
    // Semantic name → verified catalog name. Several names share a shape on
    // purpose: the Fluent set has no working minus or question glyph, so
    // those names fall back to the token-drawn marks.
    let catalog_name = match name {
        "OpenFile" => "OpenFile",
        "Save" => "Save",
        "Copy" => "Copy",
        "Paste" => "Paste",
        "Switch" => "Switch",
        "Cut" => "Cut",
        "OpenPane" => "OpenPane",
        "ChevronRight" => "ChevronRight",
        "ChevronLeft" => return None,
        "FullScreen" => "FullScreen",
        "Zoom" => "Zoom",
        // A 2x2 grid reads as the transparency checkerboard; the catalog's
        // "Tiles" and the transparency-named entries are scrambled or absent.
        "AlphaOpaque" => "GridView",
        "Mouse" => "Mouse",
        "Info" => "Info",
        "Settings" => "Settings",
        "Play" => "Play",
        "Pause" => "Pause",
        "ErrorMark" | "ChromeClose" => "ChromeClose",
        "CheckMark" => "CheckMark",
        "Sort" => "Sort",
        "FileImage" | "FilePhoto" => "Picture",
        "FileLayers" => "Library",
        "FileHdr" => "Brightness",
        "FileGeneric" => "Document",
        "QuestionMark" | "MinusMark" => return None,
        _ => return None,
    };
    catalog().get(catalog_name).copied()
}

#[cfg(feature = "phosphor-icons")]
fn lookup(name: &str) -> Option<char> {
    use egui_phosphor::regular as ph;
    let glyph: &'static str = match name {
        "OpenFile" => ph::FOLDER_OPEN,
        "Save" => ph::FLOPPY_DISK,
        "Copy" => ph::COPY,
        "Paste" => ph::CLIPBOARD,
        "Switch" => ph::ARROWS_CLOCKWISE,
        "Cut" => ph::SCISSORS,
        "OpenPane" => ph::SIDEBAR_SIMPLE,
        "ChevronRight" => ph::CARET_RIGHT,
        "ChevronLeft" => ph::CARET_LEFT,
        "FullScreen" => ph::ARROWS_OUT_SIMPLE,
        "Zoom" => ph::FRAME_CORNERS,
        "AlphaOpaque" => ph::CHECKERBOARD,
        "Mouse" => ph::MOUSE_SIMPLE,
        "Info" => ph::INFO,
        "Settings" => ph::GEAR,
        "Play" => ph::PLAY,
        "Pause" => ph::PAUSE,
        "ErrorMark" => ph::X_CIRCLE,
        "QuestionMark" => ph::QUESTION,
        "MinusMark" => ph::MINUS,
        "ChromeClose" => ph::X,
        "CheckMark" => ph::CHECK,
        "Sort" => ph::SORT_ASCENDING,
        "FileImage" => ph::FILE_PNG,
        "FilePhoto" => ph::FILE_JPG,
        "FileLayers" => ph::CUBE,
        "FileHdr" => ph::SUN_HORIZON,
        "FileGeneric" => ph::FILE,
        _ => return None,
    };
    glyph.chars().next()
}

/// The glyph the active icon set draws for `name`, or `None` where it has
/// none (the call site draws its token fallback).
pub(crate) fn glyph(name: &str) -> Option<char> {
    lookup(name)
}

/// `glyph` as a string for widget text APIs; `None` yields an empty string.
pub(crate) fn text(name: &str) -> String {
    glyph(name).map(|c| c.to_string()).unwrap_or_default()
}

/// The font that draws this set's glyphs. Always used explicitly: a PUA
/// codepoint resolved through the proportional chain can land in a
/// CJK-capable system UI font that maps the same range to its own glyphs.
pub(crate) fn font_id(size: f32) -> egui::FontId {
    let size = if size.is_finite() && size > 0.0 {
        size
    } else {
        1.0
    };
    #[cfg(not(feature = "phosphor-icons"))]
    {
        fluent_egui::winui::icon_font_id(size)
    }
    #[cfg(feature = "phosphor-icons")]
    {
        egui::FontId::new(size, egui::FontFamily::Name("phosphor".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_used_icon_name_resolves_or_has_a_token_fallback() {
        for name in USED {
            let resolved = glyph(name).is_some();
            let fallback = TOKEN_FALLBACKS.contains(name);
            assert!(
                resolved || fallback,
                "icon name {name:?} has neither a glyph nor a token fallback"
            );
        }
    }

    /// The Phosphor set covers every name — no token fallback needed there.
    #[test]
    #[cfg(feature = "phosphor-icons")]
    fn the_phosphor_set_covers_every_name() {
        for name in USED {
            assert!(
                glyph(name).is_some(),
                "{name:?} missing from the Phosphor set"
            );
        }
    }
}
