//! Rendered-output checks (UI-DESIGN §8): draw the tool-window bodies at
//! their real window sizes and save PNGs under `target/snapshots/`. A layout
//! change isn't done when it compiles — re-run this and read the images.

use crate::app::theme::Palette;
use crate::app::{BatchState, PhotonApp};
// Renders serialize on the shared wgpu lock: a harness builds its own wgpu
// context, and two contexts created at once segfault the driver.
use crate::render::GPU_TEST_LOCK as RENDER_LOCK;
use eframe::egui;

const OUT: &str = "target/snapshots";

/// Build a harness with the app fonts and theme applied, sized to `size`.
fn harness<'a>(size: [f32; 2], body: impl FnMut(&mut egui::Ui) + 'a) -> egui_kittest::Harness<'a> {
    harness_with(size, Palette::dracula_dark(), body)
}

/// Like [`harness`], with a chosen palette.
fn harness_with<'a>(
    size: [f32; 2],
    palette: Palette,
    body: impl FnMut(&mut egui::Ui) + 'a,
) -> egui_kittest::Harness<'a> {
    // Fonts must be installed before the harness's first pass: it runs the
    // body once while building, and 0.37 panics on a glyph no font can draw.
    // The theme is applied after construction because the builder sets its own
    // theme after `context_setup`, which would overwrite the palette's style.
    // The render checks themselves are about painting, so the accessible-name
    // audit (a kittest 0.37 default) stays off.
    let harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(size[0], size[1]))
        .with_context_setup(crate::app::PhotonApp::load_fonts)
        .with_accessibility_check(false)
        .build_ui(body);
    crate::app::PhotonApp::apply_theme(
        &harness.ctx,
        &palette,
        crate::app::AppSettings::default().font_size,
    );
    harness
}

/// Render the harness's current frame to `target/snapshots/<path>`.
fn save(mut harness: egui_kittest::Harness<'_>, path: &str) {
    let image = harness.render().expect("kittest render");
    let path = std::path::Path::new(OUT).join(path);
    std::fs::create_dir_all(path.parent().unwrap()).expect("create snapshot dir");
    image.save(&path).expect("save snapshot png");
}

/// Draw `body` for a few frames (so layout settles) and save the render.
fn render<'a>(path: &str, size: [f32; 2], body: impl FnMut(&mut egui::Ui) + 'a) {
    render_with(path, size, Palette::dracula_dark(), body);
}

/// Like [`render`], with a chosen palette.
fn render_with<'a>(
    path: &str,
    size: [f32; 2],
    palette: Palette,
    mut body: impl FnMut(&mut egui::Ui) + 'a,
) {
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut harness = harness_with(size, palette, move |ui| body(ui));
    // Fixed steps, not `run()`: an animated surface (the loading spinner)
    // requests a repaint every frame and `run()` never settles.
    harness.run_steps(4);
    save(harness, path);
}

/// A batch state with rows that exercise every status icon and two chain
/// steps, so the tables render populated.
fn sample_batch() -> BatchState {
    use crate::app::batch::{FileStatus, OutputFormat};
    use crate::app::image_op::ImageOp;
    let mut batch = BatchState {
        files: vec![
            std::path::PathBuf::from("textures/really_long_texture_name_a.png"),
            std::path::PathBuf::from("b.jpg"),
            std::path::PathBuf::from("c.dds"),
        ],
        format: OutputFormat::Jpeg,
        operations: vec![ImageOp::Grayscale, ImageOp::RotateRight],
        statuses: vec![
            Some(FileStatus::Success),
            Some(FileStatus::Skipped("exists".to_owned())),
            None,
        ],
        ..BatchState::default()
    };
    batch.recipe_text = crate::app::image_op::recipe_text(&batch.operations);
    batch
}

#[test]
fn render_batch_convert() {
    let mut batch = sample_batch();
    // The window's default inner size.
    render("batch_convert_default.png", [640.0, 560.0], |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
    render("batch_convert_small.png", [420.0, 300.0], |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
    // A large size: the layout must look intentional at that size too.
    render("batch_convert_large.png", [873.0, 825.0], |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
}

#[test]
fn render_preferences() {
    // The window's default inner size (the width the forms are designed for).
    for (name, page) in [("general", 0usize), ("view", 1), ("shortcuts", 3)] {
        let mut app = PhotonApp::new();
        app.settings_open = true;
        app.preferences_page = page;
        render(&format!("preferences_{name}.png"), [660.0, 430.0], |ui| {
            crate::ui::settings_window::render_check_preferences_body(&mut app, ui);
        });
    }
    // Large font: spacing must survive the user's font-size setting.
    {
        let mut app = PhotonApp::new();
        app.settings_open = true;
        app.preferences_page = 0;
        let font_size = 26.0;
        render_with(
            "preferences_large_font.png",
            [660.0, 430.0],
            Palette::dracula_dark(),
            move |ui| {
                crate::app::PhotonApp::apply_theme(
                    &ui.ctx().clone(),
                    &Palette::dracula_dark(),
                    font_size,
                );
                crate::ui::settings_window::render_check_preferences_body(&mut app, ui);
            },
        );
    }
    // Large font, Shortcuts: the three-column rows must hold too.
    {
        let mut app = PhotonApp::new();
        app.settings_open = true;
        app.preferences_page = 3;
        let font_size = 24.0;
        render_with(
            "preferences_shortcuts_large_font.png",
            [660.0, 430.0],
            Palette::dracula_dark(),
            move |ui| {
                crate::app::PhotonApp::apply_theme(
                    &ui.ctx().clone(),
                    &Palette::dracula_dark(),
                    font_size,
                );
                crate::ui::settings_window::render_check_preferences_body(&mut app, ui);
            },
        );
    }
    // Cramped size, to catch clipping: General and the widest form (View).
    for (name, page) in [
        ("preferences_small.png", 0usize),
        ("preferences_small_view.png", 1),
    ] {
        let mut app = PhotonApp::new();
        app.settings_open = true;
        app.preferences_page = page;
        render(name, [470.0, 340.0], |ui| {
            crate::ui::settings_window::render_check_preferences_body(&mut app, ui);
        });
    }
    // Wide: the form block centres on its content column instead of filling
    // the pane.
    let mut app = PhotonApp::new();
    app.settings_open = true;
    app.preferences_page = 1;
    render("preferences_wide.png", [760.0, 430.0], |ui| {
        crate::ui::settings_window::render_check_preferences_body(&mut app, ui);
    });
}

/// The bottom info bar with a real-looking image row; the mouse mode sits at
/// the far right, clear of the readouts.
#[test]
fn render_info_bar() {
    let mut app = PhotonApp::new();
    app.images = vec![std::path::PathBuf::from(
        "vacation/very_long_photo_name_dsc_0001.jpg",
    )];
    app.image_dimensions = Some((3840, 2160));
    app.current_color_space = Some(crate::image_loader::ColorSpace::Srgb);
    app.mode = crate::app::MouseMode::Select;
    render("info_bar.png", [900.0, 40.0], |ui| {
        egui::Panel::bottom("info").show(ui, |ui| app.ui_info_bar(ui));
    });

    // Animated image: the transport replaces the layer selector.
    let mut anim = PhotonApp::new();
    anim.images = vec![std::path::PathBuf::from("clips/loading_spinner.gif")];
    anim.image_dimensions = Some((256, 256));
    anim.current_color_space = Some(crate::image_loader::ColorSpace::Srgb);
    anim.displayed_image = Some(std::sync::Arc::new(crate::render::RenderImage {
        width: 256,
        height: 256,
        is_cubemap: false,
        color_space: crate::image_loader::ColorSpace::Srgb,
        hdr: false,
        has_profile: false,
        icc_lut: None,
        frames: (0..48)
            .map(|_| {
                std::sync::Arc::new(crate::render::RenderFrame {
                    layers: vec![crate::render::Layer { tiles: Vec::new() }],
                    delay: Some(std::time::Duration::from_millis(50)),
                })
            })
            .collect(),
        animation: Some(crate::image_loader::AnimationInfo {
            loop_count: crate::image_loader::LoopCount::Infinite,
            truncated: false,
            incomplete: false,
            streaming: false,
            total_frames: Some(48),
        }),
        window_start: 0,
    }));
    anim.current_frame = 11;
    anim.animation_total = Some(48);
    anim.animation_playing = true;
    render("info_bar_animation.png", [900.0, 40.0], |ui| {
        egui::Panel::bottom("info").show(ui, |ui| anim.ui_info_bar(ui));
    });

    // No image loaded: the zoom readout (which implies adjustability) and
    // its leading separator stay hidden with the other readouts.
    let mut empty = PhotonApp::new();
    empty.mode = crate::app::MouseMode::Browse;
    render("info_bar_empty.png", [900.0, 40.0], |ui| {
        egui::Panel::bottom("info").show(ui, |ui| empty.ui_info_bar(ui));
    });
}

// --- Main-window chrome -----------------------------------------------------
// The panels the app draws around the canvas, composed the same way `App::ui`
// composes them. The canvas itself needs the GPU render state, so the central
// panel stays empty.

fn main_window_app() -> PhotonApp {
    let mut app = PhotonApp::new();
    app.images = [
        "textures/albedo_ground_01.png",
        "textures/albedo_rock_02.png",
        "textures/normal_rock.dds",
        "textures/roughness.exr",
        "renders/beauty_pass_final_v3.png",
        "reference/hdr/probe_01.hdr",
        "reference/hdr/probe_02.exr",
        "notes/screenshot.png",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .collect();
    app.current_index = 4;
    app.sidebar_open = true;
    app.image_dimensions = Some((3840, 2160));
    app.current_color_space = Some(crate::image_loader::ColorSpace::Srgb);
    app.mode = crate::app::MouseMode::Select;
    app
}

fn main_window_body(app: &mut PhotonApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    egui::Panel::top("menubar").show(ui, |ui| app.ui_menu_bar(ui, &ctx));
    egui::Panel::top("toolbar").show(ui, |ui| app.ui_toolbar(ui, &ctx));
    egui::Panel::bottom("info").show(ui, |ui| app.ui_info_bar(ui));
    egui::Panel::left("sidebar")
        .resizable(true)
        .min_size(200.0)
        .show(ui, |ui| app.ui_sidebar(ui));
    // Data-driven visibility, same gate as the real App::ui: no space
    // reserved while the displayed image has no sub-images.
    if app.texture_sidebar_visible() {
        egui::Panel::right(crate::ui::texture_sidebar::PANEL_ID)
            .resizable(true)
            .min_size(200.0)
            .show(ui, |ui| app.ui_texture_sidebar(ui));
    }
    egui::CentralPanel::default().show(ui, |_| {});
}

#[test]
fn render_main_window() {
    for (name, size) in [
        ("main_window.png", [960.0, 560.0]),
        ("main_window_narrow.png", [620.0, 420.0]),
    ] {
        let mut app = main_window_app();
        render(name, size, move |ui| main_window_body(&mut app, ui));
    }
}

/// Like [`render`], with enough steps for the toolbar's one-button-per-frame
/// overflow collapse to settle at the target width.
fn render_collapsed(path: &str, size: [f32; 2], mut body: impl FnMut(&mut egui::Ui)) {
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut harness = harness(size, body);
    harness.run_steps(32);
    save(harness, path);
}

/// The shrunken window: the toolbar hides its overflow buttons down to the
/// collapsed essential row, and at the vertical minimum only the menu bar,
/// toolbar and info bar remain (canvas height collapses to zero).
#[test]
fn render_main_window_collapsed() {
    // Mid-collapse, sidebar closed so the toolbar owns the width.
    let mut app = main_window_app();
    app.sidebar_open = false;
    render_collapsed("main_window_medium_narrow.png", [420.0, 360.0], |ui| {
        main_window_body(&mut app, ui)
    });
    // At (or just above) the derived minimum width — the fully collapsed
    // toolbar row plus margins — and the chrome-only height. The exact
    // minimum is measured per frame from the slot table; this width must
    // always fit it.
    let mut app = main_window_app();
    app.sidebar_open = false;
    render_collapsed("main_window_min.png", [252.0, 110.0], |ui| {
        main_window_body(&mut app, ui)
    });
}

/// The empty state: no folder opened, so the overlay owns the canvas.
#[test]
fn render_main_window_empty() {
    let mut app = PhotonApp::new();
    app.sidebar_open = true;
    render("main_window_empty.png", [960.0, 560.0], move |ui| {
        main_window_body(&mut app, ui);
        app.ui_status_overlay(ui.ctx(), crate::app::StatusOverlay::NoImages);
    });
}

/// Every top-level menu opened, so labels, shortcuts, separators and enabled
/// states are readable in one pass.
#[test]
fn render_menus() {
    use egui_kittest::kittest::Queryable as _;
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for title in ["File", "Edit", "Image", "View"] {
        let mut app = main_window_app();
        let mut harness = harness([960.0, 560.0], move |ui| main_window_body(&mut app, ui));
        harness.run();
        harness.get_by_label(title).click();
        harness.run();
        harness.run();
        save(harness, &format!("menu_{}.png", title.to_lowercase()));
    }
}

#[test]
fn render_overlays() {
    for (name, state) in [
        (
            "overlay_loading.png",
            crate::app::StatusOverlay::Loading("Loading Directory…".to_owned()),
        ),
        (
            "overlay_error.png",
            crate::app::StatusOverlay::Error("failed to decode image data".to_owned()),
        ),
        (
            "overlay_unsupported.png",
            crate::app::StatusOverlay::UnsupportedFormat(
                "file.tiff: unsupported pixel layout".to_owned(),
            ),
        ),
        (
            "overlay_directory_gone.png",
            crate::app::StatusOverlay::DirectoryGone("renders".to_owned()),
        ),
    ] {
        let mut app = PhotonApp::new();
        let state = state.clone();
        render(name, [960.0, 560.0], move |ui| {
            egui::CentralPanel::default().show(ui, |_| {});
            app.ui_status_overlay(ui.ctx(), state.clone());
        });
    }
}

/// The startup empty state carries no Open folder button — the affordance
/// belongs to the emptied-folder overlay only (FolderEmpty). The plain
/// startup state is captured by `render_main_window_empty`; this checks the
/// emptied-folder variant's button is present and hit-testable (located only
/// — clicking would open the real rfd picker).
#[test]
fn render_empty_state_open_folder_button() {
    use egui_kittest::kittest::Queryable as _;
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = PhotonApp::new();
    let mut harness = harness([960.0, 560.0], move |ui| {
        egui::CentralPanel::default().show(ui, |_| {});
        app.ui_status_overlay(ui.ctx(), crate::app::StatusOverlay::FolderEmpty);
    });
    harness.run_steps(4);
    let rect = harness.get_by_label("Open folder…").rect();
    assert!(rect.width() > 0.0, "the Open folder button is on screen");
    save(harness, "overlay_empty_open_folder.png");
}

/// The startup no-folder state must NOT offer the Open folder… button.
#[test]
fn render_startup_empty_state_has_no_open_folder_button() {
    use egui_kittest::kittest::Queryable as _;
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = PhotonApp::new();
    let mut harness = harness([960.0, 560.0], move |ui| {
        egui::CentralPanel::default().show(ui, |_| {});
        app.ui_status_overlay(ui.ctx(), crate::app::StatusOverlay::NoImages);
    });
    harness.run_steps(4);
    assert!(
        harness.query_by_label("Open folder…").is_none(),
        "the startup empty state has no Open folder button"
    );
    save(harness, "overlay_startup_no_button.png");
}

// ==== Mouse preferences page (Roadmap §10) ====
// The gesture mapping page sits between View and Shortcuts; render it at the
// default window size and the cramped minimum to check the combos and the
// reset button do not clip.
#[test]
fn render_preferences_mouse() {
    for (name, size) in [
        ("preferences_mouse.png", [660.0, 430.0]),
        ("preferences_mouse_small.png", [470.0, 340.0]),
    ] {
        let mut app = PhotonApp::new();
        app.settings_open = true;
        app.preferences_page = 2;
        render(name, size, |ui| {
            crate::ui::settings_window::render_check_preferences_body(&mut app, ui);
        });
    }
}
// ==== end Mouse preferences page ====
// --- Batch overwrite dialog + rename preview ---
// The interactive overwrite prompt and the Rename section with its
// preview/status columns.

fn rename_state() -> BatchState {
    use crate::app::batch::{RenameData, RenameImage, RenameProbeState, RenameStatus};
    use std::time::SystemTime;
    let files = vec![
        std::path::PathBuf::from("textures/really_long_texture_name_a.png"),
        std::path::PathBuf::from("textures/b.jpg"),
        std::path::PathBuf::from("c.dds"),
    ];
    let mut probes = std::collections::HashMap::new();
    for (index, (stem, ext, width, height)) in [
        ("really_long_texture_name_a", "png", 2048, 2048),
        ("b", "jpg", 1920, 1080),
        ("c", "dds", 512, 512),
    ]
    .into_iter()
    .enumerate()
    {
        probes.insert(
            files[index].clone(),
            RenameProbeState::Ready(RenameData {
                stem: stem.to_string(),
                ext: ext.to_string(),
                size: 1_500_000 + index as u64 * 250_000,
                modified: Some(
                    SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000),
                ),
                image: Some(RenameImage {
                    width,
                    height,
                    bpp: Some(32),
                }),
            }),
        );
    }
    BatchState {
        files,
        rename_mask: "{name}_{width}x{height}".to_string(),
        rename_search: "really_long_".to_string(),
        rename_replace: String::new(),
        rename_probes: probes,
        rename_status: vec![
            Some(RenameStatus::Renamed),
            Some(RenameStatus::Unchanged),
            Some(RenameStatus::Failed("target already exists".to_string())),
        ],
        ..BatchState::default()
    }
}

#[test]
fn render_batch_rename_preview() {
    let mut batch = rename_state();
    render("batch_rename_default.png", [640.0, 560.0], |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
    render("batch_rename_small.png", [420.0, 380.0], |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
}

#[test]
fn render_batch_overwrite_dialog() {
    let mut batch = BatchState {
        files: vec![
            std::path::PathBuf::from("textures/really_long_texture_name_a.png"),
            std::path::PathBuf::from("textures/really_long_texture_name_b.png"),
        ],
        overwrite: crate::app::batch::OverwritePolicy::Ask,
        running: true,
        progress: (1, 2),
        ..BatchState::default()
    };
    let (reply, _answer) = std::sync::mpsc::channel();
    batch.conflict = Some(crate::app::PendingConflict {
        target: std::path::PathBuf::from("output/really_long_texture_name_a.png"),
        reply,
    });
    render("batch_overwrite_dialog.png", [640.0, 560.0], |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
    let (reply, _answer) = std::sync::mpsc::channel();
    batch.conflict = Some(crate::app::PendingConflict {
        target: std::path::PathBuf::from("output/really_long_texture_name_a.png"),
        reply,
    });
    render("batch_overwrite_dialog_small.png", [420.0, 300.0], |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
}
#[test]
fn render_batch_add_step_dialog() {
    use egui_kittest::kittest::Queryable as _;
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut batch = sample_batch();
    batch.pending_op = crate::ui::batch_window::resize_choice_index();
    batch.resize_width = 1024;
    let mut harness = harness([640.0, 560.0], move |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
    harness.run_steps(4);
    harness.get_by_label("Add step\u{2026}").click();
    harness.run_steps(4);
    save(harness, "batch_add_step_dialog.png");
}

/// The percentage columns stay user-draggable: drag the Filename|New-name
/// divider and check the New name column moved and the table stayed inside
/// the small window.
#[test]
fn drag_batch_file_column_divider() {
    use egui_kittest::kittest::Queryable as _;
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut batch = rename_state();
    let mut harness = harness([420.0, 300.0], move |ui| {
        crate::ui::batch_window::render_check_body(ui, &mut batch, &[]);
    });
    harness.run_steps(4);
    let before = harness.get_by_label("New name").rect().left();

    // The divider is invisible at rest (hide_column_dividers); find it by the
    // resize cursor the table sets while it is hovered.
    let mut divider = None;
    for x in 60..180 {
        harness.hover_at(egui::pos2(x as f32, 20.0));
        harness.run_steps(1);
        if harness.output().platform_output.cursor_icon == egui::CursorIcon::ResizeColumn {
            divider = Some(x as f32);
            break;
        }
    }
    let divider = divider.expect("Filename|New-name divider is hit-testable");

    harness.drag_at(egui::pos2(divider, 20.0));
    harness.run_steps(1);
    harness.hover_at(egui::pos2(divider + 40.0, 20.0));
    harness.run_steps(2);
    harness.drop_at(egui::pos2(divider + 40.0, 20.0));
    harness.run_steps(2);

    let after = harness.get_by_label("New name").rect().left();
    assert!(
        after >= before + 20.0,
        "divider drag widened the Filename column: New name x {before} -> {after}"
    );
    let close = crate::app::icons::text("ChromeClose");
    for node in harness.get_all_by_label(&close) {
        assert!(
            node.rect().right() <= 420.0,
            "rightmost column stayed inside the window: {}",
            node.rect().right()
        );
    }
    save(harness, "batch_file_columns_dragged.png");
}

// ==== Texture inspection sidebar ====
// The card panel in its three populated families plus the empty state. Ready
// thumbnails are injected through the same TextureHandle path the worker's
// results take; the other cards show the unloaded placeholder.

/// A fake animation image: 4 frames, one layer each (no GPU resources).
fn fake_animation(total: usize) -> std::sync::Arc<crate::render::RenderImage> {
    std::sync::Arc::new(crate::render::RenderImage {
        width: 256,
        height: 256,
        is_cubemap: false,
        color_space: crate::image_loader::ColorSpace::Srgb,
        hdr: false,
        has_profile: false,
        icc_lut: None,
        frames: (0..total)
            .map(|_| {
                std::sync::Arc::new(crate::render::RenderFrame {
                    layers: vec![crate::render::Layer { tiles: Vec::new() }],
                    delay: Some(std::time::Duration::from_millis(50)),
                })
            })
            .collect(),
        animation: Some(crate::image_loader::AnimationInfo {
            loop_count: crate::image_loader::LoopCount::Infinite,
            truncated: false,
            incomplete: false,
            streaming: false,
            total_frames: Some(total),
        }),
        window_start: 0,
    })
}

/// A fake layered still: one frame with `layers` layers (cubemap faces).
fn fake_layers(layers: usize) -> std::sync::Arc<crate::render::RenderImage> {
    std::sync::Arc::new(crate::render::RenderImage {
        width: 512,
        height: 512,
        is_cubemap: layers == 6,
        color_space: crate::image_loader::ColorSpace::Srgb,
        hdr: false,
        has_profile: false,
        icc_lut: None,
        frames: vec![std::sync::Arc::new(crate::render::RenderFrame {
            layers: (0..layers)
                .map(|_| crate::render::Layer { tiles: Vec::new() })
                .collect(),
            delay: None,
        })],
        animation: None,
        window_start: 0,
    })
}

/// A small checker thumbnail, as the worker's results would arrive.
fn ready_thumb(
    ui: &mut egui::Ui,
    app: &mut PhotonApp,
    path: &std::path::Path,
    kind: crate::app::texture_sidebar::SubImageKind,
    index: usize,
    color: egui::Color32,
) {
    let size = 64;
    let mut pixels = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let alt = (x / 8 + y / 8) % 2 == 0;
            let [r, g, b, a] = if alt { color.to_array() } else { [40, 40, 40, 255] };
            pixels.extend([r, g, b, a]);
        }
    }
    let handle = ui.ctx().load_texture(
        "subimage_thumbnail",
        egui::ColorImage::from_rgba_unmultiplied([size, size], &pixels),
        egui::TextureOptions::LINEAR,
    );
    let key = crate::app::texture_sidebar::ThumbKey {
        path: path.to_path_buf(),
        kind,
        index,
        layer: if kind == crate::app::texture_sidebar::SubImageKind::Mip {
            app.current_layer
        } else {
            0
        },
    };
    app.thumb_cache
        .put(key, crate::app::texture_sidebar::ThumbState::Ready(handle));
}

#[test]
fn render_texture_sidebar() {
    use crate::app::texture_sidebar::{SubImageKind, SubimageInfo, ThumbState};

    // Animation frames: first card loaded, the rest unloaded.
    let mut app = PhotonApp::new();
    let path = std::path::PathBuf::from("clips/loading_spinner.gif");
    app.images = vec![path.clone()];
    app.target_path = Some(path.clone());
    app.displayed_image = Some(fake_animation(4));
    app.animation_total = Some(4);
    app.current_frame = 2;
    app.texture_sidebar_open = true;
    render("texture_sidebar_frames.png", [280.0, 560.0], |ui| {
        ready_thumb(ui, &mut app, &path, SubImageKind::Frame, 0, egui::Color32::RED);
        ready_thumb(ui, &mut app, &path, SubImageKind::Frame, 1, egui::Color32::GREEN);
        egui::Panel::right(crate::ui::texture_sidebar::PANEL_ID)
            .resizable(false)
            .show(ui, |ui| app.ui_texture_sidebar(ui));
    });

    // Cubemap faces + mip levels on one DDS: both card families.
    let mut app = PhotonApp::new();
    let path = std::path::PathBuf::from("textures/albedo_cube.dds");
    app.images = vec![path.clone()];
    app.target_path = Some(path.clone());
    app.displayed_image = Some(fake_layers(6));
    app.current_layer = 1;
    app.subimage_info = Some((
        path.clone(),
        SubimageInfo {
            mips: Some(5),
            pages: Vec::new(),
        },
    ));
    app.texture_sidebar_open = true;
    render("texture_sidebar_faces_mips.png", [280.0, 720.0], |ui| {
        ready_thumb(ui, &mut app, &path, SubImageKind::Layer, 0, egui::Color32::BLUE);
        ready_thumb(ui, &mut app, &path, SubImageKind::Mip, 0, egui::Color32::GRAY);
        egui::Panel::right(crate::ui::texture_sidebar::PANEL_ID)
            .resizable(false)
            .show(ui, |ui| app.ui_texture_sidebar(ui));
    });

    // ICO pages: the decoder's "best" entry starts selected.
    let mut app = PhotonApp::new();
    let path = std::path::PathBuf::from("icons/app.ico");
    app.images = vec![path.clone()];
    app.target_path = Some(path.clone());
    app.displayed_image = Some(fake_layers(1));
    app.subimage_info = Some((
        path.clone(),
        SubimageInfo {
            mips: None,
            pages: vec![
                crate::ico::IcoEntry {
                    width: 16,
                    height: 16,
                    bpp: 32,
                    length: 1,
                    offset: 1,
                },
                crate::ico::IcoEntry {
                    width: 32,
                    height: 32,
                    bpp: 32,
                    length: 1,
                    offset: 1,
                },
                crate::ico::IcoEntry {
                    width: 256,
                    height: 256,
                    bpp: 32,
                    length: 1,
                    offset: 1,
                },
            ],
        },
    ));
    app.texture_sidebar_open = true;
    render("texture_sidebar_pages.png", [280.0, 500.0], |ui| {
        ready_thumb(ui, &mut app, &path, SubImageKind::Page, 2, egui::Color32::YELLOW);
        egui::Panel::right(crate::ui::texture_sidebar::PANEL_ID)
            .resizable(false)
            .show(ui, |ui| app.ui_texture_sidebar(ui));
    });

    // Narrow panel and the empty states.
    let mut app = PhotonApp::new();
    app.images = vec![std::path::PathBuf::from("photo.png")];
    app.target_path = Some(std::path::PathBuf::from("photo.png"));
    app.displayed_image = Some(fake_layers(1));
    app.texture_sidebar_open = true;
    render("texture_sidebar_narrow.png", [220.0, 400.0], |ui| {
        egui::Panel::right(crate::ui::texture_sidebar::PANEL_ID)
            .resizable(false)
            .show(ui, |ui| app.ui_texture_sidebar(ui));
    });
    let mut app = PhotonApp::new();
    app.texture_sidebar_open = true;
    render("texture_sidebar_empty.png", [280.0, 400.0], |ui| {
        egui::Panel::right(crate::ui::texture_sidebar::PANEL_ID)
            .resizable(false)
            .show(ui, |ui| app.ui_texture_sidebar(ui));
    });
}
// ==== end Texture inspection sidebar ====

/// The texture-sidebar toolbar toggle beside the file-list toggle: enabled
/// with a sub-imaged image (panel shown), disabled for a still single image
/// (panel collapsed despite the open flag — enable-not-hide).
#[test]
fn render_texture_sidebar_toggle_and_hidden_panel() {
    use egui_kittest::kittest::Queryable as _;
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    // Sub-imaged image: the toggle is enabled and the panel shows.
    let mut app = main_window_app();
    app.displayed_image = Some(fake_animation(4));
    app.animation_total = Some(4);
    app.texture_sidebar_open = true;
    assert!(app.texture_sidebar_visible(), "sub-imaged image shows the panel");
    let mut h = harness([960.0, 560.0], move |ui| main_window_body(&mut app, ui));
    h.run_steps(4);
    assert!(
        h.query_by_label(&crate::app::icons::text("FileLayers")).is_some(),
        "the texture-sidebar toggle is on the toolbar"
    );
    save(h, "texture_sidebar_toggle_enabled.png");

    // Still single image: the toggle stays on the toolbar (disabled), the
    // panel reserves no space.
    let mut app = main_window_app();
    app.displayed_image = Some(fake_layers(1));
    app.texture_sidebar_open = true;
    assert!(
        !app.texture_sidebar_visible(),
        "a still single image collapses the panel"
    );
    let mut h = harness([960.0, 560.0], move |ui| main_window_body(&mut app, ui));
    h.run_steps(4);
    assert!(
        h.query_by_label(&crate::app::icons::text("FileLayers")).is_some(),
        "the toggle is disabled, not hidden"
    );
    save(h, "texture_sidebar_toggle_disabled.png");
}


// --- Image Information window ----------------------------------------------
// The window body is a ctx-level `egui::Window`, so the harness closure draws
// it. State is filled directly; the background probe is not involved.

/// A little-endian TIFF block with two long ASCII values: a URL-style Make and
/// an unbroken ImageDescription.
fn long_exif_block() -> Vec<u8> {
    let values = [
        (
            0x010fu16,
            "https://cdn.example.com/renders/2026/10/18/final_delivery_v7.png",
        ),
        (
            0x010eu16,
            "UNBROKEN_EXIF_VALUE_WITHOUT_SPACES_THAT_MUST_WRAP_IN_THE_WINDOW",
        ),
    ];
    let mut block = Vec::new();
    block.extend_from_slice(b"II\x2a\x00");
    block.extend_from_slice(&8u32.to_le_bytes());
    block.extend_from_slice(&(values.len() as u16).to_le_bytes());
    // ASCII payloads start after the IFD and its next-IFD pointer.
    let mut data_offset = 8 + 2 + values.len() as u32 * 12 + 4;
    for (tag, value) in values {
        // The ASCII count includes the NUL; the payload is padded to a
        // 2-byte boundary without counting the pad.
        let count = value.len() as u32 + 1;
        block.extend_from_slice(&tag.to_le_bytes());
        block.extend_from_slice(&2u16.to_le_bytes());
        block.extend_from_slice(&count.to_le_bytes());
        block.extend_from_slice(&data_offset.to_le_bytes());
        data_offset += (count + 1) & !1;
    }
    block.extend_from_slice(&0u32.to_le_bytes());
    for (_, value) in values {
        block.extend_from_slice(value.as_bytes());
        block.push(0);
        if value.len() % 2 == 0 {
            block.push(0);
        }
    }
    block
}

fn sample_info_app() -> PhotonApp {
    use crate::app::image_info::{ImageInfo, Resolution, ResolutionUnit};
    use std::time::{Duration, SystemTime};

    let path = std::path::PathBuf::from(
        "/home/photographer/archive/2026/international_texture_library/render_outputs/final_delivery_textures/very_long_unbroken_image_file_name_for_layout_check_without_spaces.png",
    );
    let info = ImageInfo {
        format: "Png".to_owned(),
        width: 3840,
        height: 2160,
        colour_depth: "RGBA, 8-bit/channel".to_owned(),
        bits_per_pixel: 32,
        alpha: true,
        metadata: crate::app::metadata::MetadataBlocks {
            exif: Some(long_exif_block()),
            icc: Some(vec![0; 3132]),
            ..Default::default()
        },
        resolution: Some(Resolution { x: 3780, y: 3780, unit: ResolutionUnit::Meter }),
        file_size: 24_576_000,
        modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000)),
        dds_compression: None,
        hdr_transfer: None,
        hdr_peak_nits: None,
    };
    let mut app = PhotonApp::new();
    app.info_open = true;
    app.target_path = Some(path.clone());
    app.image_info = Some((path, Ok(info)));
    app.current_color_space = Some(crate::image_loader::ColorSpace::Srgb);
    app
}

/// Draw the window, expand the Exif header (its values are under test), then
/// save the settled frame.
fn render_info(path: &str, size: [f32; 2], mut app: PhotonApp) {
    use egui_kittest::kittest::Queryable as _;
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut harness = harness(size, move |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            crate::ui::info_window::render_check_info_body(&mut app, ui);
        });
    });
    harness.run_steps(4);
    // The accesskit click expands the header without moving the simulated
    // pointer, which the renderer would draw into the snapshot.
    harness.get_by_label("Exif tags (2)").click_accesskit();
    harness.run_steps(20);
    save(harness, path);
}

#[test]
fn render_info_window() {
    // Default width: long values wrap inside 420 px.
    render_info("info_window_default.png", [560.0, 980.0], sample_info_app());
    // Narrow: the window shrinks to the screen and the values reflow. The
    // screen leaves room for the window frame, whose margins are outside the
    // width egui constrains.
    render_info("info_window_narrow.png", [336.0, 940.0], sample_info_app());
}

/// Contact sheet of every icon the chrome uses, with the name under each
/// glyph. A change here is judged by reading this image.
#[test]
fn render_icon_sheet() {
    let mut harness = harness_with([720.0, 980.0], Palette::dracula_dark(), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for name in [
                "OpenFile",
                "Save",
                "Copy",
                "Paste",
                "Switch",
                "Cut",
                "OpenPane",
                "ChevronRight",
                "FullScreen",
                "Zoom",
                "AlphaOpaque",
                "Mouse",
                "Info",
                "Settings",
                "Play",
                "Pause",
                "ErrorMark",
                "QuestionMark",
                "MinusMark",
                "ChromeClose",
                "CheckMark",
                "Sort",
                "FileImage",
                "FilePhoto",
                "FileLayers",
                "FileHdr",
                "FileGeneric",
            ] {
                let g = crate::app::icons::glyph(name);
                let glyph_text = g.map(|c| c.to_string()).unwrap_or_else(|| "—".to_owned());
                let code = g.map(|c| format!("U+{:04X}", c as u32)).unwrap_or_default();
                ui.allocate_ui(egui::vec2(66.0, 52.0), |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new(glyph_text).size(20.0));
                        ui.label(egui::RichText::new(name).size(8.5));
                        ui.label(egui::RichText::new(code).size(8.0).weak());
                    });
                });
            }
        });
    });
    harness.run_steps(3);
    save(harness, "icon_sheet.png");
}

// ==== Theme palettes ====
// All ten colour variants at the main window size, in the one standard
// chrome. Preferences → General shows the two theme combos.
#[test]
fn render_theme_variants() {
    for (name, palette) in [
        ("dracula_dark.png", Palette::dracula_dark()),
        ("alucard_light.png", Palette::alucard_light()),
        ("solarized_light.png", Palette::solarized_light()),
        ("solarized_dark.png", Palette::solarized_dark()),
        ("nord_light.png", Palette::nord_light()),
        ("nord_dark.png", Palette::nord_dark()),
        ("system_light.png", Palette::system_light()),
        ("system_dark.png", Palette::system_dark()),
        (
            "fluent_light.png",
            Palette::light_with(crate::app::PaletteFamily::Fluent, None),
        ),
        (
            "fluent_dark.png",
            Palette::dark_with(crate::app::PaletteFamily::Fluent, None),
        ),
    ] {
        let mut app = main_window_app();
        render_with(name, [960.0, 560.0], palette, move |ui| {
            main_window_body(&mut app, ui);
        });
    }
}

/// The File menu in every variant: keycaps must read against each menu fill.
#[test]
fn render_theme_menus() {
    use egui_kittest::kittest::Queryable as _;
    let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let variants = [
        ("dracula_dark", Palette::dracula_dark()),
        ("alucard_light", Palette::alucard_light()),
        ("solarized_light", Palette::solarized_light()),
        ("solarized_dark", Palette::solarized_dark()),
        ("nord_light", Palette::nord_light()),
        ("nord_dark", Palette::nord_dark()),
        ("system_light", Palette::system_light()),
        ("system_dark", Palette::system_dark()),
        (
            "fluent_light",
            Palette::light_with(crate::app::PaletteFamily::Fluent, None),
        ),
        (
            "fluent_dark",
            Palette::dark_with(crate::app::PaletteFamily::Fluent, None),
        ),
    ];
    for (name, palette) in variants {
        let mut app = main_window_app();
        let mut harness = harness_with([960.0, 560.0], palette, move |ui| {
            main_window_body(&mut app, ui);
        });
        harness.run();
        harness.get_by_label("File").click();
        harness.run();
        harness.run();
        save(harness, &format!("menu_file_{name}.png"));
    }
}

#[test]
fn render_theme_preferences_general() {
    let mut app = PhotonApp::new();
    app.settings_open = true;
    app.preferences_page = 0;
    render_with(
        "theme_preferences_general.png",
        [660.0, 430.0],
        Palette::dracula_dark(),
        move |ui| {
            crate::ui::settings_window::render_check_preferences_body(&mut app, ui);
        },
    );
}
// ==== end Theme palettes ====
