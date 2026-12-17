//! Load and save the user configuration file (`config.ron`).
//!
//! Settings are serialized with serde + RON (`#[serde(default)]` on
//! `AppSettings` means missing fields fall back to defaults; unknown fields
//! are ignored). One unparseable value fails the whole file — we then start
//! from defaults and the next settings change rewrites the file, so nothing
//! is lost beyond the single bad value.

use crate::app::{AppSettings, PhotonApp};
use std::path::PathBuf;

/// Resolve the configuration directory: `$PHOTON_CONFIG_DIR` if set, else the
/// `directories` crate's per-project config dir (XDG config on Linux,
/// `%APPDATA%` on Windows, `~/Library/Application Support` on macOS).
/// `None` when the OS gives us nothing (config disabled).
pub(crate) fn config_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("PHOTON_CONFIG_DIR")
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir));
    }

    directories::ProjectDirs::from("", "", "Photon").map(|dirs| dirs.config_dir().to_path_buf())
}

pub(crate) fn config_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.ron"))
}

/// Parse settings from RON text. Missing or unknown fields fall back to
/// defaults; a malformed file yields defaults (the caller warns).
///
/// Configs written before `appearance` existed carry `dark_mode: bool`; it
/// maps to `Dark`/`Light` so the loaded look is unchanged.
pub(crate) fn parse_config(text: &str) -> AppSettings {
    let mut settings: AppSettings = ron::from_str(text).unwrap_or_else(|e| {
        log::warn!("Config: failed to parse config.ron ({}), using defaults", e);
        AppSettings::default()
    });
    if let Some(dark) = settings.legacy_dark_mode.take() {
        settings.appearance = if dark {
            crate::app::Appearance::Dark
        } else {
            crate::app::Appearance::Light
        };
    }
    if let Some(hdr) = settings.legacy_hdr_output.take() {
        // The old checkbox defaulted to false and every saved config wrote
        // it, so `false` was the default, not a deliberate opt-out. Only an
        // explicit `true` migrates to a forced mode.
        settings.hdr_mode = if hdr {
            crate::app::HdrMode::On
        } else {
            crate::app::HdrMode::Auto
        };
    }
    // A hand-edited config.ron can carry any f32; the HDR shader's
    // exp2(exposure) overflows to NaN beyond the slider's range, and the
    // loaded value would persist forever (save only rewrites changes).
    settings.exposure = settings.exposure.clamp(
        *crate::app::EXPOSURE_RANGE.start(),
        *crate::app::EXPOSURE_RANGE.end(),
    );
    settings
}

/// Serialize settings to pretty RON.
pub(crate) fn serialize_settings(settings: &AppSettings) -> String {
    ron::ser::to_string_pretty(settings, ron::ser::PrettyConfig::default()).unwrap_or_else(|e| {
        log::error!(
            "Config: failed to serialize settings ({}), writing defaults",
            e
        );
        ron::ser::to_string_pretty(&AppSettings::default(), ron::ser::PrettyConfig::default())
            .expect("default settings always serialize")
    })
}

/// Load the persisted settings without instantiating the app.
///
/// `main.rs` calls this before `run_native`, because the surface format and
/// colour space have to be chosen when the window is created.
pub(crate) fn load_settings() -> AppSettings {
    let Some(path) = config_path() else {
        return AppSettings::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    parse_config(&text)
}

impl PhotonApp {
    /// Load `config.ron` at startup, if present and readable.
    pub(crate) fn load_config(&mut self) {
        let Some(path) = config_path() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        self.settings = parse_config(&text);
        self.apply_persisted_layout();
        self.saved_settings = Some(self.settings.clone());
    }

    /// Copy persisted layout state into the live UI fields. The live fields
    /// stay the source of truth; [`Self::save_config_if_changed`] copies them
    /// back before comparing.
    fn apply_persisted_layout(&mut self) {
        self.sidebar_open = self.settings.sidebar_open;
        self.texture_sidebar_open = self.settings.texture_sidebar_open;
        self.settings_open = self.settings.preferences_open;
        self.info_open = self.settings.info_open;
        self.batch.open = self.settings.convert_open;
    }

    /// Write the config file when settings differ from the last write.
    /// Called every frame; the comparison is trivially cheap. Writes go
    /// through a temp file so a crash can't truncate the config.
    pub(crate) fn save_config_if_changed(&mut self) {
        self.settings.sidebar_open = self.sidebar_open;
        self.settings.texture_sidebar_open = self.texture_sidebar_open;
        self.settings.preferences_open = self.settings_open;
        self.settings.info_open = self.info_open;
        self.settings.convert_open = self.batch.open;

        if self.saved_settings.as_ref() == Some(&self.settings) {
            return;
        }
        self.saved_settings = Some(self.settings.clone());

        let Some(path) = config_path() else {
            return;
        };
        if let Some(dir) = path.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            log::error!("Failed to create config dir {:?}: {}", dir, e);
            return;
        }
        let tmp = path.with_extension("ron.tmp");
        let write = std::fs::write(&tmp, serialize_settings(&self.settings))
            .and_then(|()| std::fs::rename(&tmp, &path));
        if let Err(e) = write {
            log::error!("Failed to write config {:?}: {}", path, e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::view::FitMode;
    use crate::app::{Appearance, PaletteFamily, SortMode, ZoomReset};

    #[test]
    fn empty_config_yields_defaults() {
        assert_eq!(parse_config(""), AppSettings::default());
    }

    #[test]
    fn out_of_range_exposure_is_clamped_to_the_slider_range() {
        let parsed = parse_config("(exposure: 1000.0)");
        assert_eq!(parsed.exposure, 6.0);
        let parsed = parse_config("(exposure: -99.0)");
        assert_eq!(parsed.exposure, -6.0);
    }

    #[test]
    fn roundtrip_preserves_settings() {
        let settings = AppSettings {
            alpha_opaque: false,
            appearance: Appearance::Light,
            palette: PaletteFamily::Nord,
            legacy_dark_mode: None,
            font_size: 24.0,
            scale_to_fit: false,
            use_sharp_scaling: true,
            checkerboard_bg: false,
            tile_repeat: true,
            zoom_reset: ZoomReset::Never,
            fit_mode: FitMode::AlwaysFit,
            lock_zoom: true,
            exposure: -1.5,
            hdr_mode: crate::app::HdrMode::On,
            tonemap: crate::app::Tonemap::Aces,
            legacy_hdr_output: None,
            apply_icc: false,
            animate_images: false,
            preserve_metadata: false,
            watch_folder: true,
            window_position: crate::app::window_rules::WindowPosition::RememberLast,
            window_size: crate::app::window_rules::WindowSize::Custom,
            window_rules_apply: crate::app::window_rules::WindowRulesApply::OnEveryImage,
            window_custom_width: 1280.0,
            window_custom_height: 720.0,
            window_last_geometry: Some(crate::app::window_rules::WindowGeometry {
                x: 40.0,
                y: 60.0,
                width: 1280.0,
                height: 720.0,
            }),
            window_restored_geometry: None,
            sort_mode: SortMode::FileSizeSmallest,
            sidebar_side: crate::app::Side::Right,
            sidebar_align: crate::app::Side::Right,
            sidebar_width: 384.0,
            sidebar_open: true,
            texture_sidebar_side: crate::app::Side::Left,
            texture_sidebar_width: 320.0,
            texture_sidebar_open: true,
            preferences_open: true,
            info_open: true,
            convert_open: true,
            shortcut_overrides: vec![
                ("next".into(), Some("Ctrl+N".into())),
                ("fullscreen".into(), None),
            ],
            mouse_presets: crate::app::MousePresets {
                browse: crate::app::MousePreset {
                    double_click: crate::app::MouseAction::FitImage,
                    ..crate::app::MousePreset::browse()
                },
                ..crate::app::MousePresets::default()
            },
        };

        let parsed = parse_config(&serialize_settings(&settings));
        assert_eq!(parsed, settings);
    }

    #[test]
    fn layout_state_roundtrips() {
        let settings = AppSettings {
            sidebar_width: 384.0,
            sidebar_open: true,
            preferences_open: true,
            info_open: true,
            convert_open: true,
            ..AppSettings::default()
        };
        let parsed = parse_config(&serialize_settings(&settings));
        assert_eq!(parsed, settings);
        assert_eq!(parsed.sidebar_width, 384.0);
        assert!(parsed.sidebar_open);
        assert!(parsed.preferences_open);
        assert!(parsed.info_open);
        assert!(parsed.convert_open);
    }

    #[test]
    fn old_config_without_layout_state_gets_defaults() {
        let parsed = parse_config("(\n    dark_mode: false,\n)");
        assert_eq!(parsed.sidebar_width, 200.0);
        assert!(!parsed.sidebar_open);
        assert_eq!(parsed.texture_sidebar_side, crate::app::Side::Right);
        assert_eq!(parsed.texture_sidebar_width, 260.0);
        assert!(!parsed.texture_sidebar_open);
        assert!(!parsed.preferences_open);
        assert!(!parsed.info_open);
        assert!(!parsed.convert_open);
        assert!(parsed.apply_icc);
        assert!(!parsed.watch_folder);
    }

    #[test]
    fn watch_folder_is_opt_in_and_roundtrips() {
        assert!(!AppSettings::default().watch_folder);
        let settings = AppSettings {
            watch_folder: true,
            ..AppSettings::default()
        };
        let text = serialize_settings(&settings);
        assert!(text.contains("watch_folder: true"));
        assert!(parse_config(&text).watch_folder);
        assert!(!parse_config("(watch_folder: false)").watch_folder);
    }

    #[test]
    fn texture_sidebar_layout_roundtrips() {
        let settings = AppSettings {
            texture_sidebar_side: crate::app::Side::Left,
            texture_sidebar_width: 310.5,
            texture_sidebar_open: true,
            ..AppSettings::default()
        };
        let parsed = parse_config(&serialize_settings(&settings));
        assert_eq!(parsed.texture_sidebar_side, crate::app::Side::Left);
        assert_eq!(parsed.texture_sidebar_width, 310.5);
        assert!(parsed.texture_sidebar_open);
    }

    #[test]
    fn shortcut_overrides_parse_from_raw_config() {
        let parsed = parse_config(
            "(\n    shortcut_overrides: [(\"next\", Some(\"Ctrl+N\")), (\"fullscreen\", None)],\n)",
        );
        assert_eq!(
            parsed.shortcut_overrides,
            vec![
                ("next".to_owned(), Some("Ctrl+N".to_owned())),
                ("fullscreen".to_owned(), None),
            ]
        );
    }

    #[test]
    fn partial_config_fills_defaults() {
        let parsed = parse_config("(\n    dark_mode: false,\n)");
        assert_eq!(parsed.appearance, Appearance::Light);
        assert_eq!(parsed.zoom_reset, ZoomReset::DimensionChange);
        assert_eq!(parsed.font_size, 16.0);
    }

    #[test]
    fn partial_config_without_fit_mode_defaults_to_reduce_only() {
        let parsed = parse_config("(\n    dark_mode: false,\n)");
        assert_eq!(parsed.fit_mode, FitMode::ReduceOnly);
    }

    #[test]
    fn old_dark_mode_migrates_to_appearance() {
        assert_eq!(
            parse_config("(\n    dark_mode: false,\n)").appearance,
            Appearance::Light
        );
        assert_eq!(
            parse_config("(\n    dark_mode: true,\n)").appearance,
            Appearance::Dark
        );
    }

    #[test]
    fn appearance_and_palette_roundtrip_without_the_legacy_field() {
        let settings = AppSettings {
            appearance: Appearance::System,
            palette: PaletteFamily::Solarized,
            ..AppSettings::default()
        };
        let text = serialize_settings(&settings);
        assert!(
            !text.contains("dark_mode"),
            "legacy field must not be written"
        );
        let parsed = parse_config(&text);
        assert_eq!(parsed.appearance, Appearance::System);
        assert_eq!(parsed.palette, PaletteFamily::Solarized);
        assert_eq!(parsed.legacy_dark_mode, None);
    }

    #[test]
    fn always_fit_roundtrips_through_ron() {
        let settings = AppSettings {
            fit_mode: FitMode::AlwaysFit,
            ..AppSettings::default()
        };
        let parsed = parse_config(&serialize_settings(&settings));
        assert_eq!(parsed.fit_mode, FitMode::AlwaysFit);
    }

    #[test]
    fn malformed_config_yields_defaults() {
        assert_eq!(
            parse_config("this is not (valid ron"),
            AppSettings::default()
        );
        assert_eq!(
            parse_config("(zoom_reset: sideways)"),
            AppSettings::default()
        );
    }

    #[test]
    fn mouse_presets_roundtrip() {
        let settings = AppSettings {
            mouse_presets: crate::app::MousePresets {
                select: crate::app::MousePreset {
                    double_click: crate::app::MouseAction::ActualSize,
                    ..crate::app::MousePreset::select()
                },
                ..crate::app::MousePresets::default()
            },
            ..AppSettings::default()
        };
        let parsed = parse_config(&serialize_settings(&settings));
        assert_eq!(parsed.mouse_presets, settings.mouse_presets);
    }

    #[test]
    fn old_config_without_mouse_presets_gets_the_defaults() {
        let parsed = parse_config("(\n    dark_mode: false,\n)");
        assert_eq!(parsed.mouse_presets, crate::app::MousePresets::default());
    }

    #[test]
    fn unknown_or_invalid_mouse_entries_fall_back_to_preset_defaults() {
        // `middle_click` is not an action; `select_region` is not a wheel
        // action; `middle_click:` is not a gesture. All keep the Browse
        // default for their gesture.
        let parsed = parse_config(
            "(mouse_presets: (browse: (\n\
                 left_drag: \"middle_click\",\n\
                 wheel_up: \"select_region\",\n\
                 double_click: \"none\",\n\
                 middle_click: \"pan\",\n\
             )))",
        );
        assert_eq!(
            parsed.mouse_presets.browse.left_drag,
            crate::app::MouseAction::Pan
        );
        assert_eq!(
            parsed.mouse_presets.browse.wheel_up,
            crate::app::MouseAction::ZoomIn
        );
        assert_eq!(
            parsed.mouse_presets.browse.double_click,
            crate::app::MouseAction::None
        );
        // Only `browse` is overridden in this fixture.
        assert_eq!(
            parsed.mouse_presets.navigate,
            crate::app::MousePreset::navigate()
        );
        assert_eq!(
            parsed.mouse_presets.select,
            crate::app::MousePreset::select()
        );
    }

    #[test]
    fn partial_preset_keeps_the_other_gesture_defaults() {
        let parsed = parse_config("(mouse_presets: (select: (double_click: \"actual_size\",)))");
        assert_eq!(
            parsed.mouse_presets.select.double_click,
            crate::app::MouseAction::ActualSize
        );
        assert_eq!(
            parsed.mouse_presets.select.left_drag,
            crate::app::MouseAction::SelectRegion
        );
        assert_eq!(
            parsed.mouse_presets.select.wheel_down,
            crate::app::MouseAction::ZoomOut
        );
    }

    #[test]
    fn sort_mode_all_variants_roundtrip() {
        for mode in [
            SortMode::Alphabetical,
            SortMode::AlphabeticalDesc,
            SortMode::DateModified,
            SortMode::DateModifiedOldest,
            SortMode::FileSize,
            SortMode::FileSizeSmallest,
        ] {
            let settings = AppSettings {
                sort_mode: mode,
                ..AppSettings::default()
            };
            let parsed = parse_config(&serialize_settings(&settings));
            assert_eq!(parsed.sort_mode, mode);
        }
    }

    #[test]
    fn zoom_reset_all_variants_roundtrip() {
        for mode in [
            ZoomReset::Always,
            ZoomReset::DimensionChange,
            ZoomReset::Never,
        ] {
            let settings = AppSettings {
                zoom_reset: mode,
                ..AppSettings::default()
            };
            let parsed = parse_config(&serialize_settings(&settings));
            assert_eq!(parsed.zoom_reset, mode);
        }
    }

    #[test]
    fn side_all_variants_roundtrip() {
        for side in [crate::app::Side::Left, crate::app::Side::Right] {
            let settings = AppSettings {
                sidebar_side: side,
                sidebar_align: side,
                ..AppSettings::default()
            };
            let parsed = parse_config(&serialize_settings(&settings));
            assert_eq!(parsed.sidebar_side, side);
            assert_eq!(parsed.sidebar_align, side);
        }
    }

    #[test]
    fn fit_mode_all_variants_roundtrip() {
        for mode in [FitMode::DontFit, FitMode::ReduceOnly, FitMode::AlwaysFit] {
            let settings = AppSettings {
                fit_mode: mode,
                ..AppSettings::default()
            };
            let parsed = parse_config(&serialize_settings(&settings));
            assert_eq!(parsed.fit_mode, mode);
        }
    }

    #[test]
    fn window_rules_all_variants_roundtrip() {
        use crate::app::window_rules::{WindowPosition, WindowRulesApply, WindowSize};
        for mode in WindowPosition::ALL {
            let settings = AppSettings {
                window_position: mode,
                ..AppSettings::default()
            };
            let parsed = parse_config(&serialize_settings(&settings));
            assert_eq!(parsed.window_position, mode);
        }
        for mode in WindowSize::ALL {
            let settings = AppSettings {
                window_size: mode,
                ..AppSettings::default()
            };
            let parsed = parse_config(&serialize_settings(&settings));
            assert_eq!(parsed.window_size, mode);
        }
        for mode in WindowRulesApply::ALL {
            let settings = AppSettings {
                window_rules_apply: mode,
                ..AppSettings::default()
            };
            let parsed = parse_config(&serialize_settings(&settings));
            assert_eq!(parsed.window_rules_apply, mode);
        }
    }

    #[test]
    fn legacy_fit_window_is_ignored_and_defaults_apply() {
        // The old `fit_window` field is gone; a config carrying it must still
        // load, with the new window rules at their defaults.
        let parsed = parse_config("(fit_window: always_resize)");
        assert_eq!(
            parsed.window_size,
            crate::app::window_rules::WindowSize::FitToImage
        );
        assert_eq!(
            parsed.window_position,
            crate::app::window_rules::WindowPosition::Centre
        );
    }

    #[test]
    fn enum_wire_names_pin_the_snake_case_tokens() {
        use crate::app::view::FitMode;

        // Serialization must emit exactly this token for this variant and
        // parsing the token back must select it. A rename silently falls
        // back to defaults for existing config.ron files, so the literals
        // are load-bearing. Default variants are included.
        let d = AppSettings::default();
        let cases: Vec<(&str, &str, AppSettings)> = vec![
            ("appearance", "dark", AppSettings { appearance: Appearance::Dark, ..d.clone() }),
            ("appearance", "light", AppSettings { appearance: Appearance::Light, ..d.clone() }),
            ("appearance", "system", AppSettings { appearance: Appearance::System, ..d.clone() }),
            ("palette", "dracula", AppSettings { palette: PaletteFamily::Dracula, ..d.clone() }),
            ("palette", "solarized", AppSettings { palette: PaletteFamily::Solarized, ..d.clone() }),
            ("palette", "nord", AppSettings { palette: PaletteFamily::Nord, ..d.clone() }),
            ("palette", "system", AppSettings { palette: PaletteFamily::System, ..d.clone() }),
            ("sort_mode", "alphabetical", AppSettings { sort_mode: SortMode::Alphabetical, ..d.clone() }),
            ("sort_mode", "alphabetical_desc", AppSettings { sort_mode: SortMode::AlphabeticalDesc, ..d.clone() }),
            ("sort_mode", "date_modified", AppSettings { sort_mode: SortMode::DateModified, ..d.clone() }),
            ("sort_mode", "date_modified_oldest", AppSettings { sort_mode: SortMode::DateModifiedOldest, ..d.clone() }),
            ("sort_mode", "file_size", AppSettings { sort_mode: SortMode::FileSize, ..d.clone() }),
            ("sort_mode", "file_size_smallest", AppSettings { sort_mode: SortMode::FileSizeSmallest, ..d.clone() }),
            ("zoom_reset", "always", AppSettings { zoom_reset: ZoomReset::Always, ..d.clone() }),
            ("zoom_reset", "dimension_change", AppSettings { zoom_reset: ZoomReset::DimensionChange, ..d.clone() }),
            ("zoom_reset", "never", AppSettings { zoom_reset: ZoomReset::Never, ..d.clone() }),
            ("sidebar_side", "left", AppSettings { sidebar_side: crate::app::Side::Left, ..d.clone() }),
            ("sidebar_side", "right", AppSettings { sidebar_side: crate::app::Side::Right, ..d.clone() }),
            ("sidebar_align", "left", AppSettings { sidebar_align: crate::app::Side::Left, ..d.clone() }),
            ("sidebar_align", "right", AppSettings { sidebar_align: crate::app::Side::Right, ..d.clone() }),
            ("fit_mode", "dont_fit", AppSettings { fit_mode: FitMode::DontFit, ..d.clone() }),
            ("fit_mode", "reduce_only", AppSettings { fit_mode: FitMode::ReduceOnly, ..d.clone() }),
            ("fit_mode", "always_fit", AppSettings { fit_mode: FitMode::AlwaysFit, ..d.clone() }),
            ("window_position", "os_default", AppSettings { window_position: crate::app::window_rules::WindowPosition::OsDefault, ..d.clone() }),
            ("window_position", "centre", AppSettings { window_position: crate::app::window_rules::WindowPosition::Centre, ..d.clone() }),
            ("window_position", "remember_last", AppSettings { window_position: crate::app::window_rules::WindowPosition::RememberLast, ..d.clone() }),
            ("window_position", "follow_cursor", AppSettings { window_position: crate::app::window_rules::WindowPosition::FollowCursor, ..d.clone() }),
            ("window_size", "fit_to_image", AppSettings { window_size: crate::app::window_rules::WindowSize::FitToImage, ..d.clone() }),
            ("window_size", "fit_to_screen", AppSettings { window_size: crate::app::window_rules::WindowSize::FitToScreen, ..d.clone() }),
            ("window_size", "remember_last", AppSettings { window_size: crate::app::window_rules::WindowSize::RememberLast, ..d.clone() }),
            ("window_size", "maximized", AppSettings { window_size: crate::app::window_rules::WindowSize::Maximized, ..d.clone() }),
            ("window_size", "custom", AppSettings { window_size: crate::app::window_rules::WindowSize::Custom, ..d.clone() }),
            ("window_rules_apply", "on_launch", AppSettings { window_rules_apply: crate::app::window_rules::WindowRulesApply::OnLaunch, ..d.clone() }),
            ("window_rules_apply", "on_every_image", AppSettings { window_rules_apply: crate::app::window_rules::WindowRulesApply::OnEveryImage, ..d.clone() }),
            ("window_rules_apply", "when_image_does_not_fit", AppSettings { window_rules_apply: crate::app::window_rules::WindowRulesApply::WhenImageDoesNotFit, ..d }),
        ];
        for (field, token, settings) in cases {
            let text = serialize_settings(&settings);
            let line = format!("{field}: {token},");
            assert!(
                text.lines().any(|l| l.trim() == line),
                "{field} should serialize as `{token}`, got:\n{text}"
            );
            let parsed = parse_config(&text);
            assert_eq!(parsed, settings, "{field}: {token} must parse back");
        }
    }

    #[test]
    fn legacy_hdr_output_migrates_to_a_mode() {
        assert_eq!(parse_config("").hdr_mode, crate::app::HdrMode::Auto);
        assert_eq!(
            parse_config("(hdr_output: true)").hdr_mode,
            crate::app::HdrMode::On
        );
        assert_eq!(
            parse_config("(hdr_output: false)").hdr_mode,
            crate::app::HdrMode::Auto
        );
    }
}
