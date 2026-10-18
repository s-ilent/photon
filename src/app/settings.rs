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

/// User-facing settings. Persisted to `config.ron` (see `app/config.rs`);
/// Which edge something docks to / aligns against.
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

/// `#[serde(default)]` fills missing fields from `Default` so partial or
/// older config files stay loadable.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub dark_mode: bool,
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
    /// How the OS window is resized to the image on load (Roadmap §3); see
    /// `FitWindow`. Explicit View-menu actions apply it too.
    pub fit_window: crate::app::view::FitWindow,
    /// Hold the current magnification across navigation (Roadmap §3). When on,
    /// switching images keeps the locked zoom and recentres instead of applying
    /// the `zoom_reset` policy.
    pub lock_zoom: bool,
    /// Exposure in EV applied to HDR (float) sources before tonemapping
    /// (Roadmap §5b / shader M4). Ignored for non-HDR images.
    pub exposure: f32,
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

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_mode: true,
            font_size: 16.0,
            scale_to_fit: true,
            use_sharp_scaling: false,
            checkerboard_bg: true,
            tile_repeat: false,
            zoom_reset: ZoomReset::default(),
            fit_mode: crate::app::view::FitMode::ReduceOnly,
            fit_window: crate::app::view::FitWindow::DontFit,
            lock_zoom: false,
            exposure: 0.0,
            sort_mode: SortMode::default(),
            sidebar_side: Side::Left,
            sidebar_align: Side::Left,
            sidebar_width: 200.0,
            sidebar_open: false,
            preferences_open: false,
            info_open: false,
            convert_open: false,
            shortcut_overrides: Vec::new(),
            mouse_presets: crate::app::MousePresets::default(),
        }
    }
}
