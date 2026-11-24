use crate::app;
use crate::commands::{Command, MenuGroup};
use eframe::egui;

/// One registry-backed toolbar button: icon only, purpose on hover; the
/// tooltip gets its shortcut hint from the binding table.
struct ToolButton {
    command: Command,
    icon: &'static str,
    tooltip: &'static str,
}

/// A toolbar slot: a button or a separator.
enum ToolSlot {
    Button(ToolButton),
    Separator,
}

/// Buttons hidden first when the toolbar runs out of width, in hide order.
/// The essentials (Open, Save, previous/next, mouse mode) are never hidden;
/// every command stays reachable through the menus, so hiding loses no
/// function.
///
/// This list covers the **left** cluster only. The right cluster is pinned:
/// hiding a right-hand button would move the boundary the left cluster is
/// measured against, which feeds straight back into the hide decision and
/// makes the row flicker between two states. Right-aligned buttons therefore
/// hide left-aligned ones, and never themselves.
pub(crate) const HIDE_ORDER: [Command; 9] = [
    Command::SaveSelectionAs,
    Command::OpenBatchConvert,
    Command::ZoomActualSize,
    Command::FitImage,
    Command::ToggleSidebar,
    Command::ToggleTextureSidebar,
    Command::ToggleAlphaOpaque,
    Command::Copy,
    Command::Paste,
];

/// Position of `command` in [`HIDE_ORDER`], or `None` when never hidden.
fn hide_rank(command: Command) -> Option<usize> {
    HIDE_ORDER.iter().position(|c| *c == command)
}

/// Whether `command` is hidden when `hidden_count` hide-order buttons are cut.
fn hidden_at(hidden_count: usize, command: Command) -> bool {
    hide_rank(command).is_some_and(|rank| rank < hidden_count)
}

/// Which left-cluster slots are drawn under `hidden_count`: buttons above the
/// hide-order cut are skipped, a separator survives only when visible buttons
/// exist on both sides of it, and consecutive surviving separators (their
/// between-group buttons all hidden) collapse to one.
fn left_slot_visibility(slots: &[ToolSlot], hidden_count: usize) -> Vec<bool> {
    let button_visible =
        |slot: &ToolSlot| matches!(slot, ToolSlot::Button(b) if !hidden_at(hidden_count, b.command));
    let mut visible: Vec<bool> = Vec::with_capacity(slots.len());
    for (i, slot) in slots.iter().enumerate() {
        let draw = match slot {
            ToolSlot::Button(_) => button_visible(slot),
            ToolSlot::Separator => {
                slots[..i].iter().any(&button_visible)
                    && slots[i + 1..].iter().any(&button_visible)
            }
        };
        visible.push(draw);
    }
    let mut after_separator = false;
    for (slot, draw) in slots.iter().zip(&mut visible) {
        match slot {
            ToolSlot::Separator => {
                // Consecutive surviving separators collapse to one: after a
                // drawn separator, further separators stay hidden until a
                // button draws.
                if after_separator {
                    *draw = false;
                } else {
                    after_separator = true;
                }
            }
            ToolSlot::Button(_) => {
                if *draw {
                    after_separator = false;
                }
            }
        }
    }
    visible
}

/// Right-hand buttons, in right-to-left display order.
const TOOLS_RIGHT: [ToolButton; 2] = [
    ToolButton {
        command: Command::ToggleSettings,
        icon: "Settings",
        tooltip: "Preferences",
    },
    ToolButton {
        command: Command::ImageInformation,
        icon: "Info",
        tooltip: "Image Information",
    },
];

/// Left-hand buttons, grouped by task and kept in display order.
const TOOLS_LEFT: [ToolSlot; 17] = [
    ToolSlot::Button(ToolButton {
        command: Command::Open,
        icon: "OpenFile",
        tooltip: "Open a file or folder",
    }),
    ToolSlot::Button(ToolButton {
        command: Command::SaveImageAs,
        icon: "Save",
        tooltip: "Save the image as a new file",
    }),
    ToolSlot::Separator,
    ToolSlot::Button(ToolButton {
        command: Command::Copy,
        icon: "Copy",
        tooltip: "Copy the image to the clipboard",
    }),
    ToolSlot::Button(ToolButton {
        command: Command::Paste,
        icon: "Paste",
        tooltip: "Paste an image from the clipboard",
    }),
    ToolSlot::Separator,
    ToolSlot::Button(ToolButton {
        command: Command::OpenBatchConvert,
        icon: "Switch",
        tooltip: "Batch convert files",
    }),
    ToolSlot::Button(ToolButton {
        command: Command::SaveSelectionAs,
        icon: "Cut",
        tooltip: "Save the selected region as a file",
    }),
    ToolSlot::Separator,
    ToolSlot::Button(ToolButton {
        command: Command::ToggleSidebar,
        icon: "OpenPane",
        tooltip: "Toggle the file list",
    }),
    ToolSlot::Button(ToolButton {
        command: Command::ToggleTextureSidebar,
        icon: "FileLayers",
        tooltip: "Toggle the texture sidebar",
    }),
    ToolSlot::Button(ToolButton {
        command: Command::PrevImage,
        icon: "ChevronLeft",
        tooltip: "Previous image",
    }),
    ToolSlot::Button(ToolButton {
        command: Command::NextImage,
        icon: "ChevronRight",
        tooltip: "Next image",
    }),
    ToolSlot::Separator,
    ToolSlot::Button(ToolButton {
        command: Command::FitImage,
        icon: "FullScreen",
        tooltip: "Fit to window",
    }),
    ToolSlot::Button(ToolButton {
        command: Command::ZoomActualSize,
        icon: "Zoom",
        tooltip: "Actual size",
    }),
    ToolSlot::Button(ToolButton {
        command: Command::ToggleAlphaOpaque,
        icon: "AlphaOpaque",
        tooltip: "Ignore transparency",
    }),
];

impl app::PhotonApp {
    /// One button: enable state from `command_enabled`, dispatch through
    /// `run_command`, tooltip with the binding-table shortcut hint.
    fn toolbar_button(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        button: &ToolButton,
    ) -> egui::Response {
        let tooltip = format!(
            "{}{}",
            button.tooltip,
            button.command.shortcut_hint(ctx, &self.bindings)
        );
        let enabled = self.command_enabled(button.command);
        let response = crate::ui::widgets::icon_button(ui, button.icon, enabled)
            .on_hover_text(&tooltip)
            .on_disabled_hover_text(tooltip);
        if enabled && response.clicked() {
            self.run_command(button.command, ctx);
        }
        response
    }

    /// Top menu bar (File / Edit / Image / View), driven by the command
    /// registry: the groups come from [`MenuGroup::ALL`], the items and their
    /// enable state from [`Command::all`], so a new command joins a menu just
    /// by declaring its [`MenuGroup`] (Roadmap §1).
    ///
    /// Hover switching: egui 0.34 opens a top-level menu as a memory-tracked
    /// popup and switches only on a click. Each title's popup id is collected
    /// here so a hover on another title can move the open menu, as a menu bar
    /// is expected to behave (see [`switch_open_menu_on_hover`]).
    pub(crate) fn ui_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut titles: Vec<(egui::Id, egui::Rect)> = Vec::new();
        egui::MenuBar::new().ui(ui, |ui| {
            for group in MenuGroup::ALL {
                let response = ui
                    .menu_button(group.title(), |ui| {
                        for &command in Command::all() {
                            if command.menu_group() != group {
                                continue;
                            }
                            if command.starts_menu_section() {
                                ui.separator();
                            }
                            let shortcut = command.shortcut_text(ctx, &self.bindings);
                            if crate::ui::widgets::menu_shortcut_item(
                                ui,
                                command.label(),
                                shortcut.as_deref(),
                                self.command_enabled(command),
                            )
                            .clicked()
                            {
                                ui.close();
                                self.run_command(command, ctx);
                            }
                        }
                        // Lock-zoom and the window-fit/zoom actions are runtime
                        // state, not registry commands, so they are appended to the
                        // View menu directly.
                        if group == MenuGroup::View {
                            ui.separator();
                            let locked = self.zoom_lock.is_locked();
                            if ui.selectable_label(locked, "Lock Zoom").clicked() {
                                ui.close();
                                self.set_zoom_lock(!locked);
                            }
                            ui.separator();
                            let has_image = self.image_dimensions.is_some();
                            if ui
                                .add_enabled(has_image, egui::Button::new("Fit Window to Image"))
                                .clicked()
                            {
                                ui.close();
                                self.pending_window_fit = true;
                            }
                            if ui
                                .add_enabled(has_image, egui::Button::new("Centre Window"))
                                .clicked()
                            {
                                ui.close();
                                self.center_window(ctx);
                            }
                            if ui
                                .add_enabled(has_image, egui::Button::new("Zoom to Desktop"))
                                .clicked()
                            {
                                ui.close();
                                self.zoom_to_desktop(ctx);
                            }
                        }
                    })
                    .response;
                titles.push((
                    egui::Popup::default_response_id(&response),
                    response.rect.expand2(ui.spacing().item_spacing / 2.0),
                ));
            }
        });
        switch_open_menu_on_hover(ctx, &titles);
    }

    pub(crate) fn ui_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Drain any finished background batch run every frame, regardless of
        // whether the Batch Convert window is currently open.
        self.check_batch_status(ctx);

        let spacing = ui.spacing().item_spacing.x;
        let hidden = self.toolbar_hidden;
        // Remember the real width of each drawn hide-order button so the
        // reveal check below can test a currently hidden one for fit.
        let remember_width = |app: &mut Self, command: Command, width: f32| {
            if let Some(rank) = hide_rank(command) {
                app.toolbar_hidden_widths[rank] = width;
            }
        };

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(crate::ui::metrics::WINDOW_RESIZE_EDGE);
            let mut open_w = 0.0;
            let mut save_w = 0.0;
            let mut prev_w = 0.0;
            let mut next_w = 0.0;
            for button in &TOOLS_RIGHT {
                if hidden_at(hidden, button.command) {
                    continue;
                }
                let response = self.toolbar_button(ui, ctx, button);
                remember_width(self, button.command, response.rect.width());
            }
            let sep_w = ui.separator().rect.width();
            // The mouse-mode control lives on the info bar, so the left cluster
            // stops at the right cluster itself.
            let boundary = ui.min_rect().left();

            let left_slots = left_slot_visibility(&TOOLS_LEFT, hidden);
            let left_edge = ui.max_rect().left();
            let mut content_right = left_edge;
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(crate::ui::metrics::WINDOW_RESIZE_EDGE);
                for (draw, slot) in left_slots.iter().zip(&TOOLS_LEFT) {
                    if !draw {
                        continue;
                    }
                    let response = match slot {
                        ToolSlot::Separator => ui.separator(),
                        ToolSlot::Button(button) => {
                            let response = self.toolbar_button(ui, ctx, button);
                            remember_width(self, button.command, response.rect.width());
                            match button.command {
                                Command::Open => open_w = response.rect.width(),
                                Command::SaveImageAs => save_w = response.rect.width(),
                                Command::PrevImage => prev_w = response.rect.width(),
                                Command::NextImage => next_w = response.rect.width(),
                                _ => {}
                            }
                            response
                        }
                    };
                    content_right = content_right.max(response.rect.right());
                }
            });

            // The left cluster must stop short of the right cluster. Overflow
            // hides one more button (next frame); enough slack to fit the last
            // hidden one — with hysteresis so the boundary cannot oscillate —
            // brings it back.
            //
            // The reveal only fires once that button's width has actually been
            // measured. A rank that has never been drawn has a remembered
            // width of 0, which would satisfy any slack test, reveal the
            // button, overflow again, and flicker forever.
            let overflow = content_right - (boundary - spacing);
            if overflow > 0.0 {
                self.toolbar_hidden = (self.toolbar_hidden + 1).min(HIDE_ORDER.len());
            } else if self.toolbar_hidden > 0 {
                let next_width = self.toolbar_hidden_widths[self.toolbar_hidden - 1];
                if next_width > 0.0 && -overflow > next_width + spacing + 2.0 {
                    self.toolbar_hidden -= 1;
                }
            }

            // The minimum window width is the fully collapsed row — the
            // essential buttons, the cluster separator and the two resize-edge
            // insets — measured from the slot table so a reorder cannot
            // desync it. The OS min size and the fit floor derive from it
            // (`update_min_window`).
            let collapsed_slots = left_slot_visibility(&TOOLS_LEFT, HIDE_ORDER.len());
            let essential_width = |command: Command| match command {
                Command::Open => open_w,
                Command::SaveImageAs => save_w,
                Command::PrevImage => prev_w,
                Command::NextImage => next_w,
                _ => 0.0,
            };
            let mut collapsed = sep_w + 2.0 * crate::ui::metrics::WINDOW_RESIZE_EDGE;
            let mut widgets = 1usize;
            for (draw, slot) in collapsed_slots.iter().zip(&TOOLS_LEFT) {
                if !*draw {
                    continue;
                }
                collapsed += match slot {
                    ToolSlot::Separator => sep_w,
                    ToolSlot::Button(button) => essential_width(button.command),
                };
                widgets += 1;
            }
            collapsed += spacing * (widgets - 1) as f32;
            let margin_x = left_edge - ui.ctx().viewport_rect().left();
            self.toolbar_min_width = collapsed + margin_x * 2.0 + 1.0;
        });
    }
}

/// Menu-bar hover switching: while one of the bar's menus is open, a pointer
/// over a different title closes it and opens that title's menu. Egui's own
/// switching lives in `SubMenu` and never runs for the bar's top-level popups.
fn switch_open_menu_on_hover(ctx: &egui::Context, titles: &[(egui::Id, egui::Rect)]) {
    let Some(open) = titles
        .iter()
        .find(|(id, _)| egui::Popup::is_id_open(ctx, *id))
    else {
        return;
    };
    let Some(pointer) = ctx.pointer_hover_pos() else {
        return;
    };
    if let Some((hovered, _)) = titles
        .iter()
        .find(|(id, rect)| *id != open.0 && rect.contains(pointer))
    {
        // One popup is open at a time, so opening the hovered menu closes the open one.
        egui::Popup::open_id(ctx, *hovered);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable as _;

    /// TOOLS_LEFT slot indices of the drawn widgets under `hidden_count`.
    fn drawn_slots(hidden_count: usize) -> Vec<usize> {
        left_slot_visibility(&TOOLS_LEFT, hidden_count)
            .into_iter()
            .enumerate()
            .filter(|(_, draw)| *draw)
            .map(|(i, _)| i)
            .collect()
    }

    #[test]
    fn full_width_shows_every_left_slot() {
        assert_eq!(drawn_slots(0), (0..TOOLS_LEFT.len()).collect::<Vec<_>>());
    }

    #[test]
    fn hide_order_positions_match_the_slot_tables() {
        // Every hide-order command must sit in the left table, so the cut
        // actually removes a drawn button.
        for command in HIDE_ORDER {
            let in_tools_left = TOOLS_LEFT.iter().any(|slot| {
                matches!(slot, ToolSlot::Button(b) if b.command == command)
            });
            assert!(
                in_tools_left,
                "{command:?} is in HIDE_ORDER but not in the left cluster"
            );
        }
        // The right cluster is pinned: hiding one of its buttons would move
        // the boundary the left cluster is measured against and make the row
        // flicker. Right-aligned buttons hide left-aligned ones, never
        // themselves.
        for button in &TOOLS_RIGHT {
            assert_eq!(
                hide_rank(button.command),
                None,
                "{:?} is right-aligned and must never be hidden",
                button.command
            );
        }
        // The essentials are never hidden.
        for essential in [
            Command::Open,
            Command::SaveImageAs,
            Command::PrevImage,
            Command::NextImage,
        ] {
            assert_eq!(hide_rank(essential), None, "{essential:?} is essential");
        }
    }

    #[test]
    fn save_sits_beside_open() {
        let commands: Vec<Option<Command>> = TOOLS_LEFT
            .iter()
            .map(|slot| match slot {
                ToolSlot::Button(b) => Some(b.command),
                ToolSlot::Separator => None,
            })
            .collect();
        let open = commands.iter().position(|c| *c == Some(Command::Open));
        let save = commands.iter().position(|c| *c == Some(Command::SaveImageAs));
        assert_eq!(open.map(|i| i + 1), save, "Save directly follows Open");
    }

    #[test]
    fn fully_collapsed_row_keeps_essentials_with_merged_separators() {
        // [Open][Save][sep][Prev][Next]: the one separator between the
        // file group and previous/next survives; every other separator is
        // orphaned or collapses with its group.
        assert_eq!(drawn_slots(HIDE_ORDER.len()), vec![0, 1, 2, 11, 12]);
    }

    #[test]
    fn partially_collapsed_row_drops_only_orphaned_separators() {
        // Everything hidden except Paste (rank 8): the row is
        // [Open][Save][sep][Paste][sep][Prev][Next] — Copy (slot 3) is hidden,
        // the clipboard group's separator survives between Save and Paste, the
        // sidebar toggles' pair collapses to one before Previous, the trailing
        // one goes.
        assert_eq!(drawn_slots(8), vec![0, 1, 2, 4, 5, 11, 12]);
    }

    /// The real toolbar in its top panel at a width that forces hiding.
    #[test]
    fn narrow_toolbar_hides_optionals_and_keeps_essentials() {
        use egui_kittest::kittest::Queryable as _;
        let mut app = app::PhotonApp::new();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(300.0, 60.0))
            .with_context_setup(app::PhotonApp::load_fonts)
            .with_accessibility_check(false)
            .build_ui(move |ui| {
                let ctx = ui.ctx().clone();
                egui::Panel::top("toolbar").show(ui, |ui| app.ui_toolbar(ui, &ctx));
            });
        // One button hides per frame; run until the collapse settles.
        harness.run_steps(32);
        for (icon, name) in [
            (app::icons::text("OpenFile"), "Open"),
            (app::icons::text("Save"), "Save"),
            (app::icons::text("ChevronLeft"), "Previous"),
            (app::icons::text("ChevronRight"), "Next"),
        ] {
            assert!(
                harness.query_by_label(&icon).is_some(),
                "{name} stays visible on a narrow toolbar"
            );
        }
        // At 300 pt the row collapses to `toolbar_hidden == 8`, which cuts the
        // first eight hide-order ranks: Paste (rank 8) is still drawn, so it
        // is not in this list.
        for (icon, name) in [
            (app::icons::text("FullScreen"), "Fit"),
            (app::icons::text("OpenPane"), "Sidebar toggle"),
            (app::icons::text("FileLayers"), "Texture sidebar toggle"),
            (app::icons::text("Switch"), "Batch convert"),
        ] {
            assert!(
                harness.query_by_label(&icon).is_none(),
                "{name} is hidden on a narrow toolbar"
            );
        }
    }

    /// The right cluster is pinned, so the hide count must reach a fixed point
    /// instead of flickering between two values. This is the regression test
    /// for the toolbar oscillation at the minimum window width.
    #[test]
    fn narrow_toolbar_settles_instead_of_oscillating() {
        use egui_kittest::kittest::Queryable as _;
        use std::cell::Cell;
        use std::rc::Rc;
        let mut app = app::PhotonApp::new();
        // The harness owns the app, so publish the hide count each frame.
        let hidden = Rc::new(Cell::new(0usize));
        let seen = Rc::clone(&hidden);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(300.0, 60.0))
            .with_context_setup(app::PhotonApp::load_fonts)
            .with_accessibility_check(false)
            .build_ui(move |ui| {
                let ctx = ui.ctx().clone();
                egui::Panel::top("toolbar").show(ui, |ui| app.ui_toolbar(ui, &ctx));
                seen.set(app.toolbar_hidden);
            });
        // Let the collapse settle, then require the state to be stable across
        // further frames: a flicker would show up as a changed hide count.
        harness.run_steps(32);
        let settled = hidden.get();
        harness.run_steps(16);
        assert_eq!(
            hidden.get(),
            settled,
            "the hide count must not oscillate once the row has collapsed"
        );
        // The pinned right cluster is always drawn.
        for (icon, name) in [
            (app::icons::text("Info"), "Image Information"),
            (app::icons::text("Settings"), "Preferences"),
        ] {
            assert!(
                harness.query_by_label(&icon).is_some(),
                "{name} is right-aligned and must stay visible"
            );
        }
    }

    /// Photon's real menu bar in the same top panel the app uses.
    fn menu_bar_harness() -> egui_kittest::Harness<'static> {
        let mut app = app::PhotonApp::new();
        egui_kittest::Harness::new_ui(move |ui| {
            let ctx = ui.ctx().clone();
            egui::Panel::top("menubar").show(ui, |ui| app.ui_menu_bar(ui, &ctx));
        })
    }

    /// Menubar behaviour: hovering a neighbouring title while a menu is open
    /// moves the open menu to the hovered title.
    #[test]
    fn hovering_a_neighbouring_title_switches_the_open_menu() {
        let mut harness = menu_bar_harness();
        harness.run();

        harness.get_by_label("View").click();
        harness.run();
        assert!(
            harness.query_by_label("Zoom to Desktop").is_some(),
            "the View menu opens on click"
        );

        // Two frames: the first sees the hover, the second shows the menu.
        harness.get_by_label("File").hover();
        harness.run();
        harness.run();
        assert!(
            harness.query_by_label("Zoom to Desktop").is_none(),
            "the View menu closes when File is hovered"
        );
        assert!(
            harness
                .query_by_label_contains("Image Information")
                .is_some(),
            "File's menu opens on hover"
        );
    }

    /// Hover alone must not open a menu when none is open.
    #[test]
    fn hovering_a_title_with_no_menu_open_opens_nothing() {
        let mut harness = menu_bar_harness();
        harness.run();

        harness.get_by_label("File").hover();
        harness.run();
        harness.run();
        assert!(harness.query_by_label_contains("Open…").is_none());
        assert!(harness.query_by_label("Zoom to Desktop").is_none());
    }
}