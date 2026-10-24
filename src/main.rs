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

impl eframe::App for app::PhotonApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Owned Context (an Arc internally): panel closures below get `&mut ui`
        // via Panel::show, so a borrow of `ui` must not be held across them.
        let ctx = ui.ctx().clone();
        // One-shot first-frame startup: apply the theme and load the font.
        static STARTUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if STARTUP.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.apply_current_theme(&ctx);
            app::PhotonApp::load_custom_font(&ctx);
        }
        // Follow the OS theme when selected; re-applies on unknown -> known
        // and on every later change.
        self.sync_system_theme(&ctx);

        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed,
                    modifiers,
                    ..
                } = event
                {
                    if *pressed {
                        log::debug!("Key Pressed {:?} (Modifiers: {:?})", key, modifiers);
                    }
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

        if self.info_open {
            self.ui_info_window(&ctx);
        }

        self.check_load_complete(&ctx);
        self.check_texture_sidebar(&ctx);
        self.check_dir_load_complete();
        self.check_dir_watch();
        // Advance the displayed animation and schedule the next frame deadline.
        self.tick_animation(&ctx);
        self.check_save_status(&ctx);
        self.check_image_info();
        self.check_cli_launch(&ctx);

        self.save_config_if_changed();

        egui::Panel::top("menubar").show(ui, |ui| self.ui_menu_bar(ui, &ctx));

        egui::Panel::top("toolbar").show(ui, |ui| self.ui_toolbar(ui, &ctx));

        egui::Panel::bottom("info").show(ui, |ui| self.ui_info_bar(ui));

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

        let central = egui::CentralPanel::default().show(ui, |ui| {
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

        // Tool windows are native OS child windows (viewports), rendered
        // after the panels so their state edits land as complete passes.
        // The batch engine shares the saver's metadata setting.
        self.batch.save_options.preserve_metadata = self.settings.preserve_metadata;
        ui::batch_window::show(&ctx, &mut self.batch, &self.images);
        self.show_settings_viewport(&ctx);
    }
}

fn main() -> eframe::Result<()> {
    // Log to the terminal. Default: photon at info (loader timings, load
    // failures), everything else at warn — dependency crates like zbus/wgpu
    // are chatty at info. RUST_LOG overrides the whole filter.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("photon=info,warn"))
        .init();

    #[cfg(debug_assertions)]
    log::warn!("Running in DEBUG mode. Image decoding will be slow!");
    #[cfg(not(debug_assertions))]
    log::info!("Running in RELEASE mode.");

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
                .with_decorations(true),
            wgpu_options: WgpuConfiguration {
                surface: egui_wgpu::SurfaceConfig {
                    present_mode: wgpu::PresentMode::Mailbox,
                    // 0.34 left the queued-frame count to wgpu's default.
                    desired_maximum_frame_latency: None,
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
