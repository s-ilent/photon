// Windows release builds use the GUI subsystem so opening an image from
// Explorer (or a shortcut) never flashes a console window. Terminal launches
// reattach to the parent console below, so `--help`, argument errors and
// `RUST_LOG` output still reach the terminal. Debug builds keep the console
// subsystem, which keeps `cargo run` and `cargo test` output intact; test
// builds opt out of the attribute too so `cargo test --release` stays readable.
#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]

mod app;
mod commands;
mod dir_walker;
mod ico;
mod image_loader;
mod input;
mod render;
mod ui;
use crate::app::PhotonApp;
use eframe::egui;
use eframe::egui_wgpu::WgpuConfiguration;
use std::sync::Arc;

/// Console plumbing for the GUI-subsystem Windows release build.
///
/// Attaching matters in both directions: without it a terminal launch has no
/// stdout at all, and an unconditional attach would break `photon --help > f`
/// by writing to the console instead of the redirected file. So the module
/// leaves already-valid standard handles alone (cargo, pipes, `>` redirection)
/// and only attaches when the process was started with none.
#[cfg(all(windows, not(debug_assertions)))]
mod win_console {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    type Handle = *mut c_void;

    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    const OPEN_EXISTING: u32 = 3;

    #[link(name = "kernel32")]
    #[allow(non_snake_case)]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const c_void,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn GetStdHandle(which: u32) -> Handle;
        fn SetStdHandle(which: u32, handle: Handle) -> i32;
    }

    fn is_valid(handle: Handle) -> bool {
        !handle.is_null() && handle as isize != -1
    }

    fn open_console(name: &str) -> Handle {
        let wide: Vec<u16> = OsStr::new(name).encode_wide().chain(Some(0)).collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call.
        unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        }
    }

    /// Reattach this GUI process to the console that started it, if any.
    /// Silently does nothing when there is no parent console (Explorer,
    /// shortcuts, drag-and-drop) or when the parent already supplied handles.
    pub fn attach_parent_console() {
        // SAFETY: plain Win32 calls; every failure is tolerated and checked.
        unsafe {
            if is_valid(GetStdHandle(STD_OUTPUT_HANDLE)) || is_valid(GetStdHandle(STD_ERROR_HANDLE))
            {
                return;
            }
            if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
                return;
            }
            // Rust looks the standard handles up on each write, so binding them
            // to the freshly attached console is enough. CONOUT$ is shared by
            // stdout and stderr, matching a console app's defaults.
            let out = open_console("CONOUT$");
            if is_valid(out) {
                SetStdHandle(STD_OUTPUT_HANDLE, out);
                SetStdHandle(STD_ERROR_HANDLE, out);
            }
            let input = open_console("CONIN$");
            if is_valid(input) {
                SetStdHandle(STD_INPUT_HANDLE, input);
            }
        }
    }
}

impl eframe::App for app::PhotonApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Owned Context (an Arc internally): panel closures below get `&mut ui`
        // via Panel::show, so a borrow of `ui` must not be held across them.
        let ctx = ui.ctx().clone();
        // One-shot first-frame startup: apply the theme and load the font.
        static STARTUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if STARTUP.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.apply_current_theme(&ctx);
            app::PhotonApp::load_fonts(&ctx);
        }
        // Follow the OS theme when selected; re-applies on unknown -> known
        // and on every later change.
        self.sync_system_theme(&ctx);

        #[cfg(windows)]
        self.apply_mica_backdrop(_frame, app::theme::palette(&ctx).dark);

        // The window rules (Preferences → View → Window) own placement and
        // sizing; nothing centres the window unconditionally any more.
        #[cfg(windows)]
        if self.window_hwnd.is_none() {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = _frame.window_handle()
                && let RawWindowHandle::Win32(handle) = handle.as_raw()
            {
                self.window_hwnd = Some(handle.hwnd.get() as *mut std::ffi::c_void);
            }
        }

        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed,
                    modifiers,
                    ..
                } = event
                    && *pressed
                {
                    log::debug!("Key Pressed {:?} (Modifiers: {:?})", key, modifiers);
                }
            }
        });

        // Shortcut / Interaction Handling: scan the command registry's key
        // bindings, then dispatch each through the single command spine. The
        // input is left alone while the Settings rebinding UI is capturing a
        // key, and while a text field owns the keyboard: typing in the recipe
        // field must not navigate, and its Ctrl+C/V go to the TextEdit (which
        // consumes the rewritten Copy/Paste events itself).
        // A clipboard image pasted with Ctrl+V arrives as its own event
        // (egui-winit emits it when the clipboard has no text). Consume it
        // before dispatch so it cannot be mistaken for a text paste.
        let pasted_image = input::take_pasted_image(&ctx);
        if self.binding_capture.is_none() && !ctx.egui_wants_keyboard_input() {
            if let Some(image) = pasted_image {
                self.paste_color_image(&image, &ctx);
            }
            for command in input::take_commands(&ctx, &self.bindings) {
                self.run_command(command, &ctx);
            }
        }

        // Drag-and-drop: open a dropped folder, or a dropped file together
        // with its parent folder (same as the Open dialog).
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(file) = dropped.first() {
            self.open_path(file.path().to_path_buf());
        }

        self.show_info_viewport(&ctx);

        self.check_load_complete(&ctx);
        self.check_texture_sidebar(&ctx);
        self.check_dir_load_complete();
        self.sync_dir_watch();
        self.check_dir_watch();
        // Advance the displayed animation and schedule the next frame deadline.
        self.tick_animation(&ctx);
        // The display's SDR white level and headroom can change while HDR is
        // active; the painter refreshes them on paint, so keep one paint per
        // second while the linear surface is in use.
        if self
            .render_state
            .as_ref()
            .is_some_and(|state| state.linear_framebuffer)
        {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        self.check_save_status(&ctx);
        self.check_image_info();
        self.check_cli_launch(&ctx);

        self.save_config_if_changed();

        #[cfg(windows)]
        let hdr_active = self
            .render_state
            .as_ref()
            .is_some_and(|state| state.linear_framebuffer);
        #[cfg(windows)]
        let mica_active = self.mica_backdrop == Some(true) && !hdr_active;
        #[cfg(not(windows))]
        let mica_active = false;
        let chrome_frame = |style: &egui::Style| {
            let frame = egui::Frame::side_top_panel(style);
            if mica_active {
                frame.fill(egui::Color32::TRANSPARENT)
            } else {
                frame
            }
        };

        if cfg!(windows) {
            let palette = app::theme::palette(&ctx);
            let titlebar_fill = if mica_active {
                egui::Color32::TRANSPARENT
            } else {
                palette.bg
            };
            egui::Panel::top("titlebar")
                .exact_size(ui::metrics::TITLEBAR_HEIGHT)
                .frame(egui::Frame::new().fill(titlebar_fill).inner_margin(
                    egui::Margin::symmetric(ui::metrics::TITLEBAR_SIDE_PAD as i8, 0),
                ))
                .show(ui, |ui| ui::titlebar::show(self, ui, &ctx));
        } else {
            egui::Panel::top("menubar").show(ui, |ui| self.ui_menu_bar(ui, &ctx));
        }

        egui::Panel::top("toolbar")
            .frame(chrome_frame(ui.style()))
            .show(ui, |ui| self.ui_toolbar(ui, &ctx));

        egui::Panel::bottom("info")
            .frame(chrome_frame(ui.style()))
            .show(ui, |ui| self.ui_info_bar(ui));

        if self.sidebar_open {
            let panel = match self.settings.sidebar_side {
                app::Side::Right => egui::Panel::right(ui::sidebar::PANEL_ID),
                app::Side::Left => egui::Panel::left(ui::sidebar::PANEL_ID),
            };
            // The saved width seeds the panel on the first frame; egui keeps
            // the live size in panel memory afterwards.
            let width =
                ui::sidebar::clamp_width(self.settings.sidebar_width, ctx.content_rect().width());
            let shown = panel
                .resizable(true)
                .min_size(ui::sidebar::MIN_WIDTH)
                .default_size(width)
                .frame(chrome_frame(ui.style()))
                .show(ui, |ui| self.ui_sidebar(ui));
            // Commit on drag end only, so a resize does not rewrite config.ron
            // every frame.
            let resize_done = ctx
                .read_response(egui::Id::unique(ui::sidebar::PANEL_ID).with("__resize"))
                .is_some_and(|response| response.drag_stopped());
            if resize_done {
                self.settings.sidebar_width = ui::sidebar::clamp_width(
                    shown.response.rect.width(),
                    ctx.content_rect().width(),
                );
            }
        }

        // Data-driven visibility: the panel reserves no space while the
        // displayed image has no sub-images, and reappears (open flag set)
        // when one loads.
        if self.texture_sidebar_visible() {
            let panel = match self.settings.texture_sidebar_side {
                app::Side::Right => egui::Panel::right(ui::texture_sidebar::PANEL_ID),
                app::Side::Left => egui::Panel::left(ui::texture_sidebar::PANEL_ID),
            };
            // Same persistence pattern as the file sidebar: the saved width
            // seeds the panel, a drag is committed on drag end only.
            let width = ui::sidebar::clamp_width(
                self.settings.texture_sidebar_width,
                ctx.content_rect().width(),
            );
            let shown = panel
                .resizable(true)
                .min_size(ui::sidebar::MIN_WIDTH)
                .default_size(width)
                .show(ui, |ui| self.ui_texture_sidebar(ui));
            let resize_done = ctx
                .read_response(egui::Id::unique(ui::texture_sidebar::PANEL_ID).with("__resize"))
                .is_some_and(|response| response.drag_stopped());
            if resize_done {
                self.settings.texture_sidebar_width = ui::sidebar::clamp_width(
                    shown.response.rect.width(),
                    ctx.content_rect().width(),
                );
            }
        }

        // Mica is the window's base material; the canvas and image/checkerboard paint over it.
        let central_frame = egui::Frame::central_panel(ui.style());
        let central_frame = if mica_active {
            central_frame.fill(egui::Color32::TRANSPARENT)
        } else {
            central_frame
        };
        let central = egui::CentralPanel::default()
            .frame(central_frame)
            .show(ui, |ui| {
                if self.is_loading_dir {
                    self.ui_status_overlay(
                        &ctx,
                        app::StatusOverlay::Loading("Loading Directory…".to_string()),
                    );
                } else {
                    self.draw_image_workspace(ui);
                }
            });

        // Non-canvas chrome (menu bar, toolbar, info bar, sidebars) in points:
        // viewport minus the canvas rect. The canvas fills the central panel's
        // content area, so its frame margin counts as chrome. Measured here —
        // not in the canvas path — so it is fresh in every state, image or
        // overlay. Feeds `update_min_window` (toolbar width + chrome height).
        let central_margin = egui::Frame::central_panel(ui.style()).inner_margin.sum();
        let viewport = ctx.viewport_rect().size();
        self.chrome = egui::vec2(
            (viewport.x - (central.response.rect.width() - central_margin.x)).max(0.0),
            (viewport.y - (central.response.rect.height() - central_margin.y)).max(0.0),
        );
        self.update_min_window(&ctx);
        // Remember the window rectangle for the Remember modes, and notice a
        // deliberate drag so a position rule does not undo it.
        self.track_window_geometry(&ctx);

        // Tool windows are native OS child windows (viewports), rendered
        // after the panels so their state edits land as complete passes.
        // The batch engine shares the saver's metadata setting.
        self.batch.save_options.preserve_metadata = self.settings.preserve_metadata;
        let batch_pos = self.child_viewport_pos(&ctx, egui::vec2(640.0, 560.0));
        ui::batch_window::show(&ctx, &mut self.batch, &self.images, batch_pos);
        self.show_settings_viewport(&ctx);
        if cfg!(windows) {
            ui::titlebar::handle_resize(&ctx);
        }
    }

    #[cfg(windows)]
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.mica_backdrop == Some(true) {
            [0.0; 4]
        } else {
            visuals.window_fill().to_normalized_gamma_f32()
        }
    }

    #[cfg(not(windows))]
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
    }
}

/// Window and taskbar icon, from the same artwork embedded in the Windows
/// executable by `build.rs`. The 256px derivative is enough for the window
/// class at any DPI while keeping the retained buffer small.
fn app_icon() -> egui::IconData {
    const ICON_PNG: &[u8] = include_bytes!("../assets/icon-256.png");
    let image = image::load_from_memory(ICON_PNG)
        .expect("assets/icon-256.png is a valid PNG")
        .into_rgba8();
    let (width, height) = image.dimensions();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

/// The process's taskbar identity. Without one, Windows files the window under
/// the executable path, so a pinned shortcut, a moved build or a second install
/// shows up as a different app; naming one identity keeps the window, its icon
/// and any future shortcut in the same taskbar entry.
#[cfg(windows)]
fn set_app_user_model_id() {
    const APP_ID: &str = "Silent.Photon";

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
    }

    // Windows caps the ID at 128 characters; it is ASCII, so this is also its
    // UTF-16 length.
    debug_assert!(APP_ID.len() <= 128);
    let wide: Vec<u16> = APP_ID.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call. A failure only
    // costs the grouping, so it is logged rather than fatal.
    let hr = unsafe { SetCurrentProcessExplicitAppUserModelID(wide.as_ptr()) };
    if hr < 0 {
        log::warn!("SetCurrentProcessExplicitAppUserModelID failed: {hr:#010x}");
    } else {
        log::debug!("taskbar identity: {APP_ID}");
    }
}

fn main() -> eframe::Result<()> {
    // Before logging: a GUI-subsystem process starts with no stdout/stderr.
    #[cfg(all(windows, not(debug_assertions)))]
    win_console::attach_parent_console();

    // Log to the terminal. Default: photon at info (loader timings, load
    // failures), everything else at warn — dependency crates like zbus/wgpu
    // are chatty at info. RUST_LOG overrides the whole filter.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("photon=info,warn"))
        .init();

    #[cfg(debug_assertions)]
    log::warn!("Running in DEBUG mode. Image decoding will be slow!");
    #[cfg(not(debug_assertions))]
    log::info!("Running in RELEASE mode.");

    // Taskbar identity, before any window exists.
    #[cfg(windows)]
    set_app_user_model_id();

    // Command line (Roadmap §10): parse before the GUI opens so a bad
    // invocation exits with a message instead of an empty window.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let launch = match app::cli::parse_args(&args) {
        Ok(app::cli::Parsed::Help) => {
            println!("{}", app::cli::usage());
            return Ok(());
        }
        Ok(app::cli::Parsed::Launch(l)) => l,
        Err(e) => {
            eprintln!("photon: {e} (try --help)");
            std::process::exit(2);
        }
    };

    // The surface format is chosen when the window is created, before the app
    // exists, so the HDR preference has to be read here. `load_config()` runs
    // again inside the app and remains the live copy.
    let startup_settings = app::config::load_settings();

    eframe::run_native(
        "Photon",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1024.0, 768.0])
                // Placeholder until the first frame measures the real minimum
                // (collapsed toolbar width x chrome height) and pushes it via
                // ViewportCommand::MinInnerSize.
                .with_min_inner_size([240.0, 120.0])
                .with_resizable(true)
                .with_decorations(!cfg!(windows))
                .with_transparent(cfg!(windows))
                .with_icon(app_icon()),
            wgpu_options: WgpuConfiguration {
                surface: egui_wgpu::SurfaceConfig {
                    present_mode: wgpu::PresentMode::Mailbox,
                    // 0.34 left the queued-frame count to wgpu's default.
                    desired_maximum_frame_latency: None,
                    hdr: match startup_settings.hdr_mode {
                        app::HdrMode::Auto => None,
                        app::HdrMode::On => Some(true),
                        app::HdrMode::Off => Some(false),
                    },
                },
                // Raise the texture-size ceiling where the adapter supports
                // it (most desktop GPUs do 16384; the worker's oversized
                // guard reads the live limit, so it adapts automatically).
                wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(egui_wgpu::WgpuSetupCreateNew {
                    device_descriptor: Arc::new(|adapter| wgpu::DeviceDescriptor {
                        // Block-compressed (BC1–BC7) DDS upload needs this; request
                        // it only where the adapter supports it (the loader falls
                        // back to a CPU decode otherwise).
                        required_features: adapter.features()
                            & wgpu::Features::TEXTURE_COMPRESSION_BC,
                        required_limits: wgpu::Limits {
                            max_texture_dimension_2d: 16384
                                .min(adapter.limits().max_texture_dimension_2d),
                            ..wgpu::Limits::default()
                        },
                        ..Default::default()
                    }),
                    ..egui_wgpu::WgpuSetupCreateNew::without_display_handle()
                }),
                ..Default::default()
            },
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut app = PhotonApp::new();

            if let Some(wgpu_state) = cc.wgpu_render_state.as_ref() {
                app.device = Some(wgpu_state.device.clone());
                app.queue = Some(Arc::new(wgpu_state.queue.clone()));
                app.render_state = Some(Arc::new(wgpu_state.clone()));

                // Image canvas pipeline: built against the surface's format
                // and shared with callbacks (and, via the layouts, the
                // loader worker).
                let renderer_state = Arc::new(render::ImageRendererState::new(
                    &wgpu_state.device,
                    wgpu_state.target_format,
                ));
                render::ImageRendererState::insert_into(
                    &mut wgpu_state.renderer.write().callback_resources,
                    renderer_state.clone(),
                );
                app.image_renderer = Some(renderer_state);
            }

            app.load_config();
            app.bindings = commands::effective_bindings(&app.settings.shortcut_overrides);
            app.init_worker();
            app.init_texture_sidebar_worker();
            // System dark/light on Linux arrives via the XDG settings portal
            // (winit reports nothing there); a no-op elsewhere.
            app.portal_theme_rx = app::system_theme::spawn_portal_watcher();

            // Apply the command-line launch. One path opens with its folder,
            // several file paths form a playlist in argument order; ops and
            // --save are consumed per frame once the first image displays
            // (cli::check_cli_launch).
            let app::cli::CliLaunch {
                paths,
                ops,
                save_to,
                open_settings,
            } = launch;
            if paths.len() > 1 {
                app.load_playlist(paths);
            } else if let Some(p) = paths.into_iter().next() {
                app.target_path = Some(p.clone());
                app.load_directory(&p);
            }
            if open_settings {
                app.settings_open = true;
            }
            app.cli_ops = (!ops.is_empty()).then_some(ops);
            app.cli_save_to = save_to;
            Ok(Box::new(app))
        }),
    )
}
