//! The Preferences window (Roadmap §10): Sophia's master-detail schema — a
//! category column on the left, the selected page in a scrolling detail pane.
//! Settings apply live; the config writer persists them when they change.

use crate::app;
use crate::app::settings::Side;
use crate::commands::{self, Command};
use eframe::egui;
use fluent_egui::winui::{FluentButton, fluent_combo_box};

const PAGES: [&str; 4] = ["General", "View", "Mouse", "Shortcuts"];

/// The detail pane carries one content column of this width: centred when the
/// pane is wider, clamped to the pane at narrow sizes. One column for every
/// page keeps the form (and the Shortcuts table) at the same x across pages.
/// 520 pt gives the field column 328 pt, enough for the longest checkbox
/// caption ("Checkerboard behind transparent images", 288 pt, plus the box).
const CONTENT_WIDTH: f32 = 520.0;

impl app::PhotonApp {
    /// Render the Preferences surface while it is open: a native OS child
    /// window (viewport), like the Batch Convert surface — its title bar,
    /// resizing and close button belong to the window manager. Called from
    /// `main` each frame, after the panels, so the live-applied settings are
    /// observed as complete edits.
    pub(crate) fn show_settings_viewport(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut builder = egui::ViewportBuilder::default()
            .with_title("Preferences")
            // Wide enough that the detail pane exceeds the content column, so
            // the forms show single-line and the column stays centred.
            .with_inner_size([660.0, 430.0])
            .with_min_inner_size([480.0, 320.0])
            .with_active(true);
        // Open beside the main window, on its monitor, rather than wherever
        // the OS would place an unpositioned child.
        if let Some(pos) = self.child_viewport_pos(ctx, egui::vec2(660.0, 430.0)) {
            builder = builder.with_position(pos);
        }
        if ctx.embed_viewports() {
            builder.min_inner_size = None;
        }
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("preferences"),
            builder,
            |ui, class| {
                if class == egui::ViewportClass::Immediate {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.settings_open = false;
                        self.binding_capture = None;
                        return;
                    }
                    egui::CentralPanel::default().show(ui, |ui| {
                        self.preferences_body(ui);
                    });
                } else {
                    // Embedded fallback: the surface is a child Ui of the host.
                    self.preferences_body(ui);
                }
            },
        );
    }

    /// The master-detail body: category column on the left, the selected
    /// page in the detail pane.
    fn preferences_body(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.preferences_page = self.preferences_page.min(PAGES.len() - 1);
        // A plain `horizontal` reserves one interact-row of height; the
        // master-detail row needs the full window height.
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
            ui.allocate_ui(egui::vec2(120.0, ui.available_height()), |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    for (index, label) in PAGES.iter().enumerate() {
                        if ui
                            .selectable_label(self.preferences_page == index, *label)
                            .clicked()
                        {
                            self.preferences_page = index;
                        }
                    }
                });
            });
            ui.separator();
            // One centred content column, so a page switch never moves the
            // form. The pane fills the window height (the shrink-to-content
            // default collapses it to a sliver while the grid inside is
            // still measuring itself).
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail = ui.available_width();
                    let column = CONTENT_WIDTH.min(avail);
                    // The scroll content inherits the master-detail row's
                    // horizontal layout; give the page a vertical one, and
                    // centre the column in it. The column must be a widget-like
                    // child (allocate_ui_with_layout): a `with_layout` scope
                    // anchors at the cursor's left, so Center would not move it.
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(column, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_min_width(column);
                                match self.preferences_page {
                                    0 => self.general_page(ui, &ctx),
                                    1 => self.view_page(ui),
                                    2 => self.mouse_page(ui),
                                    _ => self.shortcuts_page(ui, &ctx),
                                }
                            },
                        );
                    });
                });
        });
    }

    /// Theme, fonts, and the sidebar's placement.
    fn general_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::ui::widgets::settings_card(ui, "Theme", |ui| {
            crate::ui::widgets::setting_row(
                ui,
                "Appearance",
                Some("Light or dark chrome."),
                crate::ui::metrics::CONTROL_COLUMN,
                |ui| {
                    let before = self.settings.appearance;
                    fluent_combo_box("appearance", self.settings.appearance.label()).show_ui(
                        ui,
                        |ui| {
                            for appearance in app::Appearance::ALL {
                                crate::ui::widgets::combo_row(
                                    ui,
                                    &mut self.settings.appearance,
                                    appearance,
                                    appearance.label(),
                                );
                            }
                        },
                    );
                    if self.settings.appearance != before {
                        self.apply_current_theme(ctx);
                    }
                },
            );
            crate::ui::widgets::settings_separator(ui);
            crate::ui::widgets::setting_row(
                ui,
                "Palette",
                Some("The colour family; System reads the OS theme."),
                crate::ui::metrics::CONTROL_COLUMN,
                |ui| {
                    let before = self.settings.palette;
                    fluent_combo_box("palette", self.settings.palette.label()).show_ui(ui, |ui| {
                        for palette in app::PaletteFamily::ALL {
                            crate::ui::widgets::combo_row(
                                ui,
                                &mut self.settings.palette,
                                palette,
                                palette.label(),
                            );
                        }
                    });
                    if self.settings.palette != before {
                        self.apply_current_theme(ctx);
                    }
                },
            );
            crate::ui::widgets::settings_separator(ui);
            // Full-width block: a side column clips the slider once the value
            // box and the bar no longer fit at the user's font size.
            crate::ui::widgets::setting_block(ui, "Font size", Some("Chrome text size."), |ui| {
                let font_size =
                    crate::ui::widgets::slider(ui, &mut self.settings.font_size, 10.0..=60.0);
                // Apply on release, not per drag tick: the re-layout under a
                // held pointer moves the slider and the value runs away. A
                // typed value (no drag) applies directly.
                let released =
                    font_size.drag_stopped() || (font_size.changed() && !font_size.dragged());
                if released && self.settings.font_size != self.last_font_size {
                    self.last_font_size = self.settings.font_size;
                    self.apply_current_theme(ctx);
                }
            });
        });
        ui.add_space(crate::ui::metrics::SECTION_GAP);
        crate::ui::widgets::settings_card(ui, "File list", |ui| {
            crate::ui::widgets::setting_row(
                ui,
                "Sidebar",
                Some("Which edge the file list docks to."),
                crate::ui::metrics::CONTROL_COLUMN,
                |ui| self.sidebar_side_control(ui),
            );
            crate::ui::widgets::settings_separator(ui);
            crate::ui::widgets::setting_row(
                ui,
                "Texture sidebar",
                Some("Which edge the texture inspection panel docks to."),
                crate::ui::metrics::CONTROL_COLUMN,
                |ui| self.texture_sidebar_side_control(ui),
            );
            crate::ui::widgets::settings_separator(ui);
            crate::ui::widgets::setting_row(
                ui,
                "Text alignment",
                Some("Filename alignment in the list."),
                crate::ui::metrics::CONTROL_COLUMN,
                |ui| self.sidebar_align_control(ui),
            );
            crate::ui::widgets::settings_separator(ui);
            crate::ui::widgets::setting_row(
                ui,
                "Folder watching",
                Some("Refresh when files change on disk."),
                crate::ui::metrics::CHECKBOX_SIDE,
                |ui| {
                    crate::ui::widgets::checkbox(ui, &mut self.settings.watch_folder, "");
                },
            );
        });
        ui.add_space(crate::ui::metrics::SECTION_GAP);
        crate::ui::widgets::settings_card(ui, "Metadata", |ui| {
            crate::ui::widgets::setting_row(
                ui,
                "Preserve when saving",
                Some("Exif, XMP, IPTC and ICC blocks are re-embedded in saved files."),
                crate::ui::metrics::CHECKBOX_SIDE,
                |ui| {
                    crate::ui::widgets::checkbox(ui, &mut self.settings.preserve_metadata, "");
                },
            );
        });
    }

    fn sidebar_side_control(&mut self, ui: &mut egui::Ui) {
        fluent_combo_box("sidebar_side", self.settings.sidebar_side.label()).show_ui(ui, |ui| {
            for side in [Side::Left, Side::Right] {
                crate::ui::widgets::combo_row(
                    ui,
                    &mut self.settings.sidebar_side,
                    side,
                    side.label(),
                );
            }
        });
    }

    fn texture_sidebar_side_control(&mut self, ui: &mut egui::Ui) {
        fluent_combo_box(
            "texture_sidebar_side",
            self.settings.texture_sidebar_side.label(),
        )
        .show_ui(ui, |ui| {
            for side in [Side::Left, Side::Right] {
                crate::ui::widgets::combo_row(
                    ui,
                    &mut self.settings.texture_sidebar_side,
                    side,
                    side.label(),
                );
            }
        });
    }

    fn sidebar_align_control(&mut self, ui: &mut egui::Ui) {
        fluent_combo_box("sidebar_align", self.settings.sidebar_align.label()).show_ui(ui, |ui| {
            for side in [Side::Left, Side::Right] {
                crate::ui::widgets::combo_row(
                    ui,
                    &mut self.settings.sidebar_align,
                    side,
                    side.label(),
                );
            }
        });
    }

    /// Window placement and sizing (Preferences → View → Window). Position
    /// modes are hidden where the platform cannot place windows (Wayland).
    fn window_card(&mut self, ui: &mut egui::Ui) {
        use app::window_rules::{WindowPosition, WindowRulesApply, WindowSize};
        crate::ui::widgets::settings_card(ui, "Window", |ui| {
            let can_position = app::window_rules::positioning_supported();
            crate::ui::widgets::setting_row(
                ui,
                "Position",
                Some(if can_position {
                    "Where the window is placed when the rules apply."
                } else {
                    "This platform lets the compositor place windows."
                }),
                crate::ui::metrics::CONTROL_COLUMN_WIDE,
                |ui| {
                    ui.add_enabled_ui(can_position, |ui| {
                        fluent_combo_box("window_position", self.settings.window_position.label())
                            .show_ui(ui, |ui| {
                                for mode in WindowPosition::ALL {
                                    crate::ui::widgets::combo_row(
                                        ui,
                                        &mut self.settings.window_position,
                                        mode,
                                        mode.label(),
                                    );
                                }
                            });
                    });
                },
            );
            crate::ui::widgets::settings_separator(ui);
            crate::ui::widgets::setting_row(
                ui,
                "Size",
                Some("How the window is sized when the rules apply."),
                crate::ui::metrics::CONTROL_COLUMN_WIDE,
                |ui| {
                    fluent_combo_box("window_size", self.settings.window_size.label()).show_ui(
                        ui,
                        |ui| {
                            for mode in WindowSize::ALL {
                                crate::ui::widgets::combo_row(
                                    ui,
                                    &mut self.settings.window_size,
                                    mode,
                                    mode.label(),
                                );
                            }
                        },
                    );
                },
            );
            if self.settings.window_size == WindowSize::Custom {
                crate::ui::widgets::settings_separator(ui);
                crate::ui::widgets::setting_row(
                    ui,
                    "Custom size",
                    Some("Width and height in points; clamped to the minimum window."),
                    crate::ui::metrics::CONTROL_COLUMN_WIDE,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.settings.window_custom_width)
                                    .range(320.0..=16384.0)
                                    .speed(1.0)
                                    .suffix(" w"),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.settings.window_custom_height)
                                    .range(240.0..=16384.0)
                                    .speed(1.0)
                                    .suffix(" h"),
                            );
                        });
                    },
                );
            }
            crate::ui::widgets::settings_separator(ui);
            crate::ui::widgets::setting_row(
                ui,
                "Apply",
                Some("When the position and size rules run."),
                crate::ui::metrics::CONTROL_COLUMN_WIDE,
                |ui| {
                    fluent_combo_box(
                        "window_rules_apply",
                        self.settings.window_rules_apply.label(),
                    )
                    .show_ui(ui, |ui| {
                        for mode in WindowRulesApply::ALL {
                            crate::ui::widgets::combo_row(
                                ui,
                                &mut self.settings.window_rules_apply,
                                mode,
                                mode.label(),
                            );
                        }
                    });
                },
            );
            crate::ui::widgets::settings_separator(ui);
            // Apply the rules now, so a change can be checked without
            // reopening an image.
            let has_image = self.image_dimensions.is_some();
            if ui
                .add_enabled(has_image, egui::Button::new("Apply now"))
                .on_hover_text("Apply the window rules to the current image.")
                .clicked()
            {
                self.pending_window_fit = true;
            }
        });
    }

    /// How images meet the viewport.
    fn view_page(&mut self, ui: &mut egui::Ui) {
        crate::ui::widgets::settings_card(ui, "Opening images", |ui| {
            let rows = [
                (
                    "Scale to fit",
                    "Fit each image to the canvas when switching.",
                ),
                ("Fit mode", "How a smaller canvas treats a larger image."),
            ];
            for (index, (title, desc)) in rows.iter().enumerate() {
                if index > 0 {
                    crate::ui::widgets::settings_separator(ui);
                }
                match index {
                    0 => crate::ui::widgets::setting_row(
                        ui,
                        title,
                        Some(desc),
                        crate::ui::metrics::CHECKBOX_SIDE,
                        |ui| {
                            crate::ui::widgets::checkbox(ui, &mut self.settings.scale_to_fit, "");
                        },
                    ),
                    _ => crate::ui::widgets::setting_row(
                        ui,
                        title,
                        Some(desc),
                        crate::ui::metrics::CONTROL_COLUMN_WIDE,
                        |ui| {
                            fluent_combo_box("fit_mode", self.settings.fit_mode.label()).show_ui(
                                ui,
                                |ui| {
                                    for mode in [
                                        app::view::FitMode::DontFit,
                                        app::view::FitMode::ReduceOnly,
                                        app::view::FitMode::AlwaysFit,
                                    ] {
                                        crate::ui::widgets::combo_row(
                                            ui,
                                            &mut self.settings.fit_mode,
                                            mode,
                                            mode.label(),
                                        );
                                    }
                                },
                            );
                        },
                    ),
                }
            }
        });
        ui.add_space(crate::ui::metrics::SECTION_GAP);
        self.window_card(ui);
        ui.add_space(crate::ui::metrics::SECTION_GAP);
        crate::ui::widgets::settings_card(ui, "Zoom and scaling", |ui| {
            let mut lock_zoom = self.settings.lock_zoom;
            let rows = [
                ("Reset zoom", "When switching restores the fit."),
                ("Lock zoom", "Keep the zoom level across navigation."),
                ("Sharp scaling", "Nearest-neighbour pixels when magnified."),
            ];
            for (index, (title, desc)) in rows.iter().enumerate() {
                if index > 0 {
                    crate::ui::widgets::settings_separator(ui);
                }
                match index {
                    0 => crate::ui::widgets::setting_row(
                        ui,
                        title,
                        Some(desc),
                        crate::ui::metrics::CONTROL_COLUMN_WIDE,
                        |ui| {
                            fluent_combo_box("zoom_reset", self.settings.zoom_reset.label())
                                .show_ui(ui, |ui| {
                                    for mode in [
                                        app::ZoomReset::Always,
                                        app::ZoomReset::DimensionChange,
                                        app::ZoomReset::Never,
                                    ] {
                                        crate::ui::widgets::combo_row(
                                            ui,
                                            &mut self.settings.zoom_reset,
                                            mode,
                                            mode.label(),
                                        );
                                    }
                                });
                        },
                    ),
                    1 => crate::ui::widgets::setting_row(
                        ui,
                        title,
                        Some(desc),
                        crate::ui::metrics::CHECKBOX_SIDE,
                        |ui| {
                            if crate::ui::widgets::checkbox(ui, &mut lock_zoom, "").changed() {
                                self.settings.lock_zoom = lock_zoom;
                                if lock_zoom {
                                    self.zoom_lock.lock(self.zoom);
                                } else {
                                    self.zoom_lock.unlock();
                                }
                            }
                        },
                    ),
                    _ => crate::ui::widgets::setting_row(
                        ui,
                        title,
                        Some(desc),
                        crate::ui::metrics::CHECKBOX_SIDE,
                        |ui| {
                            crate::ui::widgets::checkbox(
                                ui,
                                &mut self.settings.use_sharp_scaling,
                                "",
                            );
                        },
                    ),
                }
            }
        });
        ui.add_space(crate::ui::metrics::SECTION_GAP);
        crate::ui::widgets::settings_card(ui, "Canvas", |ui| {
            let rows = [
                ("Checkerboard", "Behind transparent images."),
                ("Tile repeat", "Seamless repeat view."),
                (
                    "Colour management",
                    "Apply embedded ICC profiles on screen.",
                ),
                ("Animation", "Play animated images automatically."),
            ];
            for (index, (title, desc)) in rows.iter().enumerate() {
                if index > 0 {
                    crate::ui::widgets::settings_separator(ui);
                }
                let value = match index {
                    0 => &mut self.settings.checkerboard_bg,
                    1 => &mut self.settings.tile_repeat,
                    2 => &mut self.settings.apply_icc,
                    _ => &mut self.settings.animate_images,
                };
                crate::ui::widgets::setting_row(
                    ui,
                    title,
                    Some(desc),
                    crate::ui::metrics::CHECKBOX_SIDE,
                    |ui| {
                        crate::ui::widgets::checkbox(ui, value, "");
                    },
                );
            }
        });
        ui.add_space(crate::ui::metrics::SECTION_GAP);
        crate::ui::widgets::settings_card(ui, "HDR", |ui| {
            // The rail needs a contrast fill on cards (see General → Font size).
            let palette = crate::app::theme::palette(ui.ctx());
            crate::ui::widgets::setting_row(
                ui,
                "HDR output",
                Some("Auto follows the display. On/Off force scRGB. Applies at restart."),
                crate::ui::metrics::CONTROL_COLUMN_WIDE,
                |ui| {
                    let mut mode = self.settings.hdr_mode;
                    fluent_combo_box("hdr_mode", mode.label()).show_ui(ui, |ui| {
                        for candidate in crate::app::HdrMode::ALL {
                            crate::ui::widgets::combo_row(
                                ui,
                                &mut mode,
                                candidate,
                                candidate.label(),
                            );
                        }
                    });
                    self.settings.hdr_mode = mode;
                },
            );
            crate::ui::widgets::settings_separator(ui);
            crate::ui::widgets::setting_row(
                ui,
                "Exposure (EV)",
                Some("Applied to float sources before the tonemap."),
                crate::ui::metrics::CONTROL_COLUMN_WIDE,
                |ui| {
                    ui.scope(|ui| {
                        ui.visuals_mut().widgets.inactive.bg_fill = palette.well;
                        ui.add(
                            egui::Slider::new(
                                &mut self.settings.exposure,
                                crate::app::EXPOSURE_RANGE.clone(),
                            )
                            .fixed_decimals(2),
                        );
                    });
                },
            );
            crate::ui::widgets::settings_separator(ui);
            crate::ui::widgets::setting_row(
                ui,
                "Tone map",
                Some("Applied to float sources when HDR output is off."),
                crate::ui::metrics::CONTROL_COLUMN_WIDE,
                |ui| {
                    let mut tonemap = self.settings.tonemap;
                    fluent_combo_box("tonemap", tonemap.label()).show_ui(ui, |ui| {
                        for candidate in crate::app::Tonemap::ALL {
                            crate::ui::widgets::combo_row(
                                ui,
                                &mut tonemap,
                                candidate,
                                candidate.label(),
                            );
                        }
                    });
                    self.settings.tonemap = tonemap;
                },
            );
        });
    }

    /// Gesture → action mapping for the active preset (Roadmap §10). The
    /// selector edits the preset that Tab cycles, so every row always shows
    /// the mapping in force on the canvas.
    fn mouse_page(&mut self, ui: &mut egui::Ui) {
        use crate::app::{MouseGesture, MouseMode, MousePreset};

        let mode = self.mode;
        let mut chosen = mode;
        {
            let preset = self.settings.mouse_presets.for_mode_mut(mode);
            crate::ui::widgets::settings_card(ui, "Preset", |ui| {
                crate::ui::widgets::setting_row(
                    ui,
                    "Mouse preset",
                    Some("The mapping Tab cycles through."),
                    crate::ui::metrics::CONTROL_COLUMN_WIDE,
                    |ui| {
                        fluent_combo_box("mouse_preset", chosen.name()).show_ui(ui, |ui| {
                            for candidate in
                                [MouseMode::Browse, MouseMode::Navigate, MouseMode::Select]
                            {
                                crate::ui::widgets::combo_row(
                                    ui,
                                    &mut chosen,
                                    candidate,
                                    candidate.name(),
                                );
                            }
                        });
                    },
                );
            });
            ui.add_space(crate::ui::metrics::SECTION_GAP);
            crate::ui::widgets::settings_card(ui, "Gestures", |ui| {
                for (index, gesture) in MouseGesture::ALL.iter().enumerate() {
                    if index > 0 {
                        crate::ui::widgets::settings_separator(ui);
                    }
                    crate::ui::widgets::setting_row(
                        ui,
                        gesture.label(),
                        None,
                        crate::ui::metrics::CONTROL_COLUMN_WIDE,
                        |ui| {
                            let mut action = preset.action(*gesture);
                            fluent_combo_box(("mouse_action", gesture), action.label()).show_ui(
                                ui,
                                |ui| {
                                    for &candidate in gesture.allowed_actions() {
                                        crate::ui::widgets::combo_row(
                                            ui,
                                            &mut action,
                                            candidate,
                                            candidate.label(),
                                        );
                                    }
                                },
                            );
                            preset.set_action(*gesture, action);
                        },
                    );
                }
                crate::ui::widgets::settings_separator(ui);
                if ui.add(FluentButton::subtle("Reset Preset")).clicked() {
                    *preset = MousePreset::for_mode(mode);
                }
            });
        }

        // Selecting a different preset switches the active one, matching Tab.
        if chosen != mode {
            self.mode = chosen;
            self.selection_image_rect = None;
            self.selection_start = None;
        }
    }

    /// The per-command shortcut table with its capture flow, as a settings
    /// card: command title left, keycaps and the edit pair right. While a
    /// capture is armed it owns the input: main.rs pauses command dispatch
    /// until the capture resolves. egui-winit rewrites Ctrl+C/X/V into
    /// clipboard command events, so those keys are only observable here.
    fn shortcuts_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::ui::widgets::settings_card(ui, "Keyboard", |ui| {
            let body = egui::TextStyle::Body.resolve(ui.style()).size;
            let small = egui::TextStyle::Small.resolve(ui.style()).size;
            let palette = crate::app::theme::palette(ui.ctx());
            ui.label(
                egui::RichText::new(
                    "Copy and Paste always answer Ctrl+C/V; rebinding adds or removes an extra key.",
                )
                .size(small)
                .color(palette.subdued),
            );
            ui.add_space(6.0);

            if let Some(capture) = self.binding_capture {
                let mut captured = None;
                let mut cancelled = false;
                ctx.input(|i| {
                    for event in &i.events {
                        match *event {
                            egui::Event::Key {
                                key: egui::Key::Escape,
                                pressed: true,
                                ..
                            } => {
                                cancelled = true;
                                break;
                            }
                            egui::Event::Key {
                                key,
                                modifiers,
                                pressed: true,
                                repeat: false,
                                ..
                            } => {
                                captured = Some(egui::KeyboardShortcut {
                                    modifiers,
                                    logical_key: key,
                                });
                                break;
                            }
                            egui::Event::Copy => {
                                captured = Some(egui::KeyboardShortcut::new(
                                    egui::Modifiers::COMMAND,
                                    egui::Key::C,
                                ));
                                break;
                            }
                            egui::Event::Cut => {
                                captured = Some(egui::KeyboardShortcut::new(
                                    egui::Modifiers::COMMAND,
                                    egui::Key::X,
                                ));
                                break;
                            }
                            egui::Event::Paste(_) => {
                                captured = Some(egui::KeyboardShortcut::new(
                                    egui::Modifiers::COMMAND,
                                    egui::Key::V,
                                ));
                                break;
                            }
                            _ => {}
                        }
                    }
                });
                if cancelled {
                    self.binding_capture = None;
                } else if let Some(shortcut) = captured {
                    commands::apply_binding_change(&mut self.bindings, capture, Some(shortcut));
                    self.settings.shortcut_overrides = commands::binding_overrides(&self.bindings);
                    self.binding_capture = None;
                }
            }

            // The control column must hold the widest chord plus the edit
            // pair: a fixed width clipped three-key chords into fragments.
            let widest_chord = Command::all()
                .iter()
                .filter_map(|&command| {
                    self.bindings
                        .iter()
                        .find_map(|(c, s)| if *c == command { *s } else { None })
                        .map(commands::shortcut_to_text)
                })
                .map(|text| crate::ui::widgets::keycap_row_size(ui, &text).x)
                .fold(0.0_f32, f32::max);
            // FluentButton sizes its text plus 24 px of padding.
            let button_font = egui::TextStyle::Button.resolve(ui.style());
            let button_w = |text: &str| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), button_font.clone(), palette.fg)
                    .size()
                    .x
                    + 24.0
            };
            let buttons = button_w("Change") + button_w("Clear");
            let control = widest_chord + buttons + 4.0 * ui.spacing().item_spacing.x + 24.0;
            let row_height = (body * 1.6).max(28.0);
            for &command in Command::all() {
                let binding = self
                    .bindings
                    .iter()
                    .find_map(|(c, s)| if *c == command { *s } else { None });
                let capturing = self.binding_capture == Some(command);
                crate::ui::widgets::setting_row(ui, command.label(), None, control, |ui| {
                    ui.set_min_width(control);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.set_min_height(row_height);
                        if capturing {
                            ui.label(
                                egui::RichText::new("press a key… (Esc cancels)")
                                    .size(small)
                                    .color(palette.subdued),
                            );
                        } else {
                            // Fixed keycap column (rightmost), so the chords
                            // right-align and the buttons keep one x across
                            // rows whatever the chord length.
                            ui.allocate_ui_with_layout(
                                egui::vec2(widest_chord + 8.0, row_height),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.set_min_width(widest_chord + 8.0);
                                    match binding.map(commands::shortcut_to_text) {
                                        Some(text) => {
                                            crate::ui::widgets::keycap_row(ui, &text);
                                        }
                                        None => {
                                            ui.label(
                                                egui::RichText::new("unbound")
                                                    .size(small)
                                                    .color(palette.subdued),
                                            );
                                        }
                                    }
                                },
                            );
                            if ui.add(FluentButton::subtle("Change")).clicked() {
                                self.binding_capture = Some(command);
                            }
                            // An unbound row has nothing to clear; the button
                            // stays visible but disabled.
                            if ui
                                .add_enabled(binding.is_some(), FluentButton::subtle("Clear"))
                                .clicked()
                            {
                                commands::apply_binding_change(&mut self.bindings, command, None);
                                self.settings.shortcut_overrides =
                                    commands::binding_overrides(&self.bindings);
                            }
                        }
                    });
                });
                crate::ui::widgets::settings_separator(ui);
            }
            if ui.add(FluentButton::subtle("Reset All")).clicked() {
                self.bindings = commands::effective_bindings(&[]);
                self.settings.shortcut_overrides = Vec::new();
            }
        });
    }
}

/// Render-check entry (see `ui::render_checks`), wrapped the same way the
/// native viewport wraps the body.
#[cfg(test)]
pub(crate) fn render_check_preferences_body(app: &mut app::PhotonApp, ui: &mut egui::Ui) {
    egui::CentralPanel::default().show(ui, |ui| {
        app.preferences_body(ui);
    });
}
