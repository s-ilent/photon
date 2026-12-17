#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    Alphabetical,
    AlphabeticalDesc,
    #[default]
    DateModified,
    DateModifiedOldest,
    FileSize,
    FileSizeSmallest,
}

impl SortMode {
    pub fn label(&self) -> &'static str {
        match self {
            SortMode::Alphabetical => "Name (A-Z)",
            SortMode::AlphabeticalDesc => "Name (Z-A)",
            SortMode::DateModified => "Date (Newest)",
            SortMode::DateModifiedOldest => "Date (Oldest)",
            SortMode::FileSize => "Size (Largest)",
            SortMode::FileSizeSmallest => "Size (Smallest)",
        }
    }
}

/// Light, dark, or follow the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    Dark,
    Light,
    System,
}

impl Appearance {
    pub fn label(self) -> &'static str {
        match self {
            Appearance::Dark => "Dark",
            Appearance::Light => "Light",
            Appearance::System => "Follow system",
        }
    }

    pub const ALL: [Appearance; 3] = [Appearance::Dark, Appearance::Light, Appearance::System];
}

/// How HDR presentation is selected at startup.
///
/// `Auto` follows the display's reported HDR headroom and the surface's
/// scRGB support. `On`/`Off` force the choice for testing or when the
/// platform reports the display incorrectly. The surface format is fixed
/// when the window is created, so a change applies on restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HdrMode {
    #[default]
    Auto,
    On,
    Off,
}

impl HdrMode {
    pub fn label(self) -> &'static str {
        match self {
            HdrMode::Auto => "Auto",
            HdrMode::On => "On",
            HdrMode::Off => "Off",
        }
    }

    pub const ALL: [HdrMode; 3] = [HdrMode::Auto, HdrMode::On, HdrMode::Off];
}

/// Curve used when a float source is tonemapped to SDR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Tonemap {
    #[default]
    Reinhard = 0,
    Aces = 1,
    Hable = 2,
}

impl Tonemap {
    pub fn label(self) -> &'static str {
        match self {
            Tonemap::Reinhard => "Reinhard",
            Tonemap::Aces => "ACES",
            Tonemap::Hable => "Hable",
        }
    }

    pub const ALL: [Tonemap; 3] = [Tonemap::Reinhard, Tonemap::Aces, Tonemap::Hable];
}

/// The colour family. Each family has a light and a dark variant; the
/// appearance setting picks which one is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaletteFamily {
    #[default]
    Dracula,
    Solarized,
    Nord,
    /// KDE Breeze colours (blue accent, light and dark variants).
    System,
    /// Fluent 2 (Microsoft WinUI) colours, from the vendored fluent-egui
    /// palette: #202020/#F3F3F3 surfaces, #60CDFF/#005FB8 accent.
    Fluent,
}

impl PaletteFamily {
    pub fn label(self) -> &'static str {
        match self {
            PaletteFamily::Dracula => "Dracula",
            PaletteFamily::Solarized => "Solarized",
            PaletteFamily::Nord => "Nord",
            PaletteFamily::System => "System",
            PaletteFamily::Fluent => "Fluent",
        }
    }

    pub const ALL: [PaletteFamily; 5] = [
        PaletteFamily::Dracula,
        PaletteFamily::Solarized,
        PaletteFamily::Nord,
        PaletteFamily::System,
        PaletteFamily::Fluent,
    ];
}

/// When the view resets (back to fit) on an image switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoomReset {
    /// Reset on every switch.
    Always,
    /// Reset only when the new image's dimensions differ from the previous one.
    #[default]
    DimensionChange,
    /// Never reset; zoom and pan carry over between all images.
    Never,
}

impl ZoomReset {
    pub fn label(&self) -> &'static str {
        match self {
            ZoomReset::Always => "Always",
            ZoomReset::DimensionChange => "When dimensions change",
            ZoomReset::Never => "Never",
        }
    }
}

/// A dock edge to align against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Left,
    Right,
}

impl Side {
    pub fn label(self) -> &'static str {
        match self {
            Side::Left => "Left",
            Side::Right => "Right",
        }
    }
}

/// Slider range and load-time clamp for `exposure`: the HDR shader's
/// `exp2(exposure)` overflows to inf/NaN beyond it, and config.ron can carry
/// anything.
pub(crate) const EXPOSURE_RANGE: std::ops::RangeInclusive<f32> = -6.0..=6.0;

/// User-facing settings. Persisted to `config.ron` (see `app/config.rs`).
/// `#[serde(default)]` fills missing fields from `Default` so partial or
/// older config files stay loadable.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Light, dark, or follow the OS (`theme::Palette::effective`).
    pub appearance: Appearance,
    /// The colour family; `appearance` selects its light or dark variant.
    pub palette: PaletteFamily,
    /// Pre-`appearance` config field (`dark_mode: bool`). Read for migration
    /// and consumed by `config::parse_config`; never written back.
    #[serde(
        rename = "dark_mode",
        default,
        skip_serializing,
        deserialize_with = "deserialize_legacy_bool"
    )]
    pub legacy_dark_mode: Option<bool>,
    pub font_size: f32,
    pub scale_to_fit: bool,
    pub use_sharp_scaling: bool,
    pub checkerboard_bg: bool,
    /// Repeat the image on a grid across the canvas ("seamless texture" view).
    pub tile_repeat: bool,
    /// Zoom-reset behavior on image switch; see `ZoomReset`.
    pub zoom_reset: ZoomReset,
    /// How an image is fitted to the window on load / re-fit; see `FitMode`.
    pub fit_mode: crate::app::view::FitMode,
    /// Where the OS window is placed when the window rules apply.
    pub window_position: crate::app::window_rules::WindowPosition,
    /// How the OS window is sized when the window rules apply.
    pub window_size: crate::app::window_rules::WindowSize,
    /// When the window rules are applied (launch, every image, only when the
    /// image does not fit).
    pub window_rules_apply: crate::app::window_rules::WindowRulesApply,
    /// `WindowSize::Custom` width in points.
    pub window_custom_width: f32,
    /// `WindowSize::Custom` height in points.
    pub window_custom_height: f32,
    /// Last window rectangle, saved for the Remember modes. Written only when
    /// the window settles, never per frame.
    pub window_last_geometry: Option<crate::app::window_rules::WindowGeometry>,
    /// The restored (non-maximized) rectangle, so closing while maximized does
    /// not persist a maximized size.
    pub window_restored_geometry: Option<crate::app::window_rules::WindowGeometry>,
    /// Hold the current magnification across navigation (Roadmap §3). When on,
    /// switching images keeps the locked zoom and recentres instead of applying
    /// the `zoom_reset` policy.
    pub lock_zoom: bool,
    /// Exposure in EV applied to HDR (float) sources before tonemapping
    /// (Roadmap §5b / shader M4). Ignored for non-HDR images. Clamped to
    /// `EXPOSURE_RANGE` when loaded from config.
    pub exposure: f32,
    /// Present HDR sources on an HDR display through an scRGB surface
    /// (`Rgba16Float` + `ExtendedSrgbLinear`). `Auto` follows the display's
    /// reported headroom; `On`/`Off` force it. Applied at startup, so a change
    /// needs a restart. Default `Auto`.
    pub hdr_mode: HdrMode,
    /// Curve applied to float sources when rendering to SDR.
    pub tonemap: Tonemap,
    /// Pre-`hdr_mode` config field (`hdr_output: bool`). Read for migration
    /// and consumed by `config::parse_config`; never written back.
    #[serde(
        rename = "hdr_output",
        default,
        skip_serializing,
        deserialize_with = "deserialize_legacy_bool"
    )]
    pub legacy_hdr_output: Option<bool>,
    /// Convert embedded RGB ICC profiles to sRGB for display (Roadmap §9).
    /// Screen only: copy/save stay in the source colour space. Default on.
    pub apply_icc: bool,
    /// Ignore the image's alpha channel when drawing: the canvas shows it
    /// opaque. Screen only — copy and save keep the real pixels. Default off.
    pub alpha_opaque: bool,
    /// Auto-play animated GIF/APNG/WebP when displayed (Roadmap §2). Manual
    /// play/pause still works when off. Default on.
    pub animate_images: bool,
    /// Carry the source file's Exif/XMP/IPTC/ICC blocks into saved JPEG/PNG
    /// output (Roadmap §9). Default on; off saves pixels only. Other formats
    /// never carry metadata.
    pub preserve_metadata: bool,
    /// Watch the open folder for filesystem changes and refresh the listing.
    /// Opt-in, default off: no watcher thread runs unless enabled.
    pub watch_folder: bool,
    pub sort_mode: SortMode,
    /// Which edge the file-list sidebar docks to.
    pub sidebar_side: Side,
    /// Which side of the sidebar its text entries align against.
    pub sidebar_align: Side,
    /// Persisted layout (UI-DESIGN §1): sidebar width in points, clamped into
    /// the usable range when applied; `200.0` matches the panel default.
    pub sidebar_width: f32,
    /// Whether the file-list sidebar is shown.
    pub sidebar_open: bool,
    /// Which edge the texture inspection sidebar docks to (default: opposite
    /// the file list).
    pub texture_sidebar_side: Side,
    /// Persisted layout: texture sidebar width in points, clamped like the
    /// file sidebar's.
    pub texture_sidebar_width: f32,
    /// Whether the texture inspection sidebar is shown.
    pub texture_sidebar_open: bool,
    /// Open state of the Preferences window.
    pub preferences_open: bool,
    /// Open state of the Image Information window.
    pub info_open: bool,
    /// Open state of the Batch Convert window.
    pub convert_open: bool,
    /// Per-command shortcut overrides as `(cli_name, shortcut text)` deltas
    /// from the defaults; `None` text = explicitly unbound (Roadmap §10).
    pub shortcut_overrides: Vec<(String, Option<String>)>,
    /// Gesture → action presets behind the three mouse modes (Roadmap §10).
    pub mouse_presets: crate::app::MousePresets,
}

/// Read an old `field: bool` config value into an `Option<bool>`. Old configs
/// write a bare bool; a missing field keeps the default (`None`).
fn deserialize_legacy_bool<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct LegacyDarkMode;

    impl<'de> serde::de::Visitor<'de> for LegacyDarkMode {
        type Value = Option<bool>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a boolean")
        }

        fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
            Ok(Some(value))
        }

        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
    }

    // Old configs write a bare bool, not `Some(..)`, so inspect the value
    // directly instead of asking for an option.
    deserializer.deserialize_any(LegacyDarkMode)
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            palette: PaletteFamily::default(),
            legacy_dark_mode: None,
            font_size: 16.0,
            scale_to_fit: true,
            use_sharp_scaling: false,
            checkerboard_bg: true,
            tile_repeat: false,
            zoom_reset: ZoomReset::default(),
            fit_mode: crate::app::view::FitMode::ReduceOnly,
            window_position: crate::app::window_rules::WindowPosition::default(),
            window_size: crate::app::window_rules::WindowSize::default(),
            window_rules_apply: crate::app::window_rules::WindowRulesApply::default(),
            window_custom_width: 1024.0,
            window_custom_height: 768.0,
            window_last_geometry: None,
            window_restored_geometry: None,
            lock_zoom: false,
            exposure: 0.0,
            hdr_mode: HdrMode::Auto,
            tonemap: Tonemap::default(),
            legacy_hdr_output: None,
            apply_icc: true,
            alpha_opaque: false,
            animate_images: true,
            preserve_metadata: true,
            watch_folder: false,
            sort_mode: SortMode::default(),
            sidebar_side: Side::Left,
            sidebar_align: Side::Left,
            sidebar_width: 200.0,
            sidebar_open: false,
            texture_sidebar_side: Side::Right,
            texture_sidebar_width: 260.0,
            texture_sidebar_open: false,
            preferences_open: false,
            info_open: false,
            convert_open: false,
            shortcut_overrides: Vec::new(),
            mouse_presets: crate::app::MousePresets::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_mode_label() {
        assert_eq!(SortMode::Alphabetical.label(), "Name (A-Z)");
        assert_eq!(SortMode::AlphabeticalDesc.label(), "Name (Z-A)");
        assert_eq!(SortMode::DateModified.label(), "Date (Newest)");
        assert_eq!(SortMode::DateModifiedOldest.label(), "Date (Oldest)");
        assert_eq!(SortMode::FileSize.label(), "Size (Largest)");
        assert_eq!(SortMode::FileSizeSmallest.label(), "Size (Smallest)");
    }

    #[test]
    fn appearance_label() {
        assert_eq!(Appearance::Dark.label(), "Dark");
        assert_eq!(Appearance::Light.label(), "Light");
        assert_eq!(Appearance::System.label(), "Follow system");
    }

    #[test]
    fn palette_family_label() {
        assert_eq!(PaletteFamily::Dracula.label(), "Dracula");
        assert_eq!(PaletteFamily::Solarized.label(), "Solarized");
        assert_eq!(PaletteFamily::Nord.label(), "Nord");
        assert_eq!(PaletteFamily::System.label(), "System");
    }

    #[test]
    fn zoom_reset_label() {
        assert_eq!(ZoomReset::Always.label(), "Always");
        assert_eq!(ZoomReset::DimensionChange.label(), "When dimensions change");
        assert_eq!(ZoomReset::Never.label(), "Never");
    }

    #[test]
    fn side_label() {
        assert_eq!(Side::Left.label(), "Left");
        assert_eq!(Side::Right.label(), "Right");
    }

    #[test]
    fn folder_watching_is_off_by_default() {
        assert!(!AppSettings::default().watch_folder);
    }

    #[test]
    fn texture_sidebar_defaults_opposite_the_file_list() {
        let settings = AppSettings::default();
        assert_eq!(settings.texture_sidebar_side, Side::Right);
        assert_eq!(settings.texture_sidebar_width, 260.0);
        assert!(!settings.texture_sidebar_open);
    }
}
