use crate::app::PhotonApp;
use crate::app::theme;
use crate::commands::MenuGroup;
use crate::ui::metrics;
use eframe::egui;
use fluent_egui::winui::{FluentIcon, icon_font_id};

/// Windows frame follows Fluent's leading-title/trailing-actions layout while
/// keeping native caption actions and the existing command menu.
pub(crate) fn show(app: &mut PhotonApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    let icon_pixels = (metrics::TITLEBAR_ICON_SIZE * ctx.pixels_per_point())
        .round()
        .max(1.0) as u32;
    if app
        .titlebar_icon
        .as_ref()
        .is_none_or(|(pixels, _)| *pixels != icon_pixels)
    {
        const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
        let image = image::load_from_memory(ICON_PNG)
            .expect("assets/icon.png is a valid PNG")
            .into_rgba8();
        let image = image::imageops::resize(
            &image,
            icon_pixels,
            icon_pixels,
            image::imageops::FilterType::Lanczos3,
        );
        let size = [icon_pixels as usize; 2];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        app.titlebar_icon = Some((
            icon_pixels,
            ctx.load_texture(
                "photon-titlebar-icon",
                color_image,
                egui::TextureOptions::LINEAR,
            ),
        ));
    }

    let palette = theme::palette(ctx);
    let menu_width = menu_bar_width(ui);
    let brand_width = metrics::TITLEBAR_ICON_LEFT_INSET
        + metrics::TITLEBAR_ICON_SIZE
        + metrics::TITLEBAR_ICON_TITLE_GAP
        + metrics::TITLEBAR_TITLE_WIDTH
        + metrics::TITLEBAR_BRAND_MENU_GAP;
    let left_width = brand_width + menu_width;
    let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));

    // Fluent's TitleBar gives actions a trailing region. Keep that region
    // reserved before laying out egui's MenuBar, which fills its allocated UI.
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        window_control(ui, ctx, WindowControl::Close, maximized);
        window_control(ui, ctx, WindowControl::Maximize, maximized);
        window_control(ui, ctx, WindowControl::Minimize, maximized);

        // The center strip is the only drag target; menus and controls stay interactive.
        let drag_width = (ui.available_width() - left_width).max(0.0);
        let (_, drag) = ui.allocate_exact_size(
            egui::vec2(drag_width, metrics::CONTROL_HEIGHT),
            egui::Sense::click_and_drag(),
        );
        let drag = drag.on_hover_cursor(egui::CursorIcon::Move);
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }

        ui.allocate_ui_with_layout(
            egui::vec2(menu_width, metrics::CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |menu_ui| {
                menu_ui.spacing_mut().item_spacing.x = metrics::ITEM_GAP;
                app.ui_menu_bar(menu_ui, ctx);
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(brand_width, metrics::CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |brand_ui| {
                brand_ui.spacing_mut().item_spacing.x = 0.0;
                brand_ui.add_space(metrics::TITLEBAR_ICON_LEFT_INSET);
                if let Some((_, icon)) = app.titlebar_icon.as_ref() {
                    let size = egui::vec2(metrics::TITLEBAR_ICON_SIZE, metrics::TITLEBAR_ICON_SIZE);
                    let (rect, _) = brand_ui.allocate_exact_size(size, egui::Sense::hover());
                    brand_ui.painter().image(
                        icon.id(),
                        rect,
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
                brand_ui.add_space(metrics::TITLEBAR_ICON_TITLE_GAP);
                brand_ui.label(egui::RichText::new("Photon").strong().color(palette.fg));
                brand_ui.add_space(metrics::TITLEBAR_BRAND_MENU_GAP);
            },
        );
    });
}

fn menu_bar_width(ui: &egui::Ui) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let color = ui.visuals().text_color();
    let labels_width = MenuGroup::ALL
        .iter()
        .map(|group| {
            ui.painter()
                .layout_no_wrap(group.title().to_owned(), font.clone(), color)
                .size()
                .x
        })
        .sum::<f32>();
    let menu_count = MenuGroup::ALL.len() as f32;
    labels_width
        + menu_count * 2.0 * metrics::TITLEBAR_MENU_BUTTON_PAD_X
        + (menu_count - 1.0) * metrics::ITEM_GAP
}

#[derive(Clone, Copy)]
enum WindowControl {
    Minimize,
    Maximize,
    Close,
}

fn window_control(ui: &mut egui::Ui, ctx: &egui::Context, control: WindowControl, maximized: bool) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(metrics::WINDOW_CONTROL_WIDTH, metrics::CONTROL_HEIGHT),
        egui::Sense::click(),
    );
    let palette = theme::palette(ctx);
    let close = matches!(control, WindowControl::Close);
    let hover_fill = if close {
        palette.error
    } else {
        palette.surface_hover
    };
    if response.hovered() {
        ui.painter().rect_filled(rect, 0, hover_fill);
    }

    let color = if close && response.hovered() {
        egui::Color32::WHITE
    } else {
        palette.fg
    };
    let stroke = egui::Stroke::new(metrics::WINDOW_CONTROL_STROKE, color);
    let center = rect.center();
    match control {
        WindowControl::Minimize => {
            let half_width = metrics::WINDOW_CONTROL_MINIMIZE_HALF_WIDTH;
            let y = metrics::WINDOW_CONTROL_MINIMIZE_Y;
            ui.painter().line_segment(
                [
                    center + egui::vec2(-half_width, y),
                    center + egui::vec2(half_width, y),
                ],
                stroke,
            );
        }
        WindowControl::Maximize if maximized => {
            let size = egui::vec2(
                metrics::WINDOW_CONTROL_RESTORE_SIZE,
                metrics::WINDOW_CONTROL_RESTORE_SIZE,
            );
            let back_offset = metrics::WINDOW_CONTROL_RESTORE_BACK_OFFSET;
            let front_offset = metrics::WINDOW_CONTROL_RESTORE_FRONT_OFFSET;
            let back =
                egui::Rect::from_center_size(center - egui::vec2(back_offset, back_offset), size);
            let front =
                egui::Rect::from_center_size(center + egui::vec2(front_offset, front_offset), size);
            ui.painter()
                .rect_stroke(back, 0, stroke, egui::StrokeKind::Inside);
            ui.painter()
                .rect_stroke(front, 0, stroke, egui::StrokeKind::Inside);
        }
        WindowControl::Maximize => {
            let size = egui::vec2(
                metrics::WINDOW_CONTROL_ICON_SIZE,
                metrics::WINDOW_CONTROL_ICON_SIZE,
            );
            let square = egui::Rect::from_center_size(center, size);
            ui.painter()
                .rect_stroke(square, 0, stroke, egui::StrokeKind::Inside);
        }
        WindowControl::Close => {
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                FluentIcon::Close.glyph(),
                icon_font_id(metrics::WINDOW_CONTROL_CLOSE_FONT_SIZE),
                color,
            );
        }
    }

    let tooltip = match control {
        WindowControl::Minimize => "Minimize",
        WindowControl::Maximize if maximized => "Restore",
        WindowControl::Maximize => "Maximize",
        WindowControl::Close => "Close",
    };
    if response.clicked() {
        match control {
            WindowControl::Minimize => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true))
            }
            WindowControl::Maximize => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            WindowControl::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }
    response.on_hover_text(tooltip);
}

/// Start native border resizing from the six-point edge strip around the
/// borderless window. The titlebar's controls sit inset from these hit zones.
pub(crate) fn handle_resize(ctx: &egui::Context) {
    let (pressed, pointer) = ctx.input(|input| {
        (
            input.pointer.button_pressed(egui::PointerButton::Primary),
            input.pointer.interact_pos(),
        )
    });
    let Some(pointer) = pointer else {
        return;
    };
    let rect = ctx.viewport_rect();
    if !rect.contains(pointer) {
        return;
    }

    let north = pointer.y < rect.top() + metrics::WINDOW_RESIZE_EDGE;
    let south = pointer.y > rect.bottom() - metrics::WINDOW_RESIZE_EDGE;
    let west = pointer.x < rect.left() + metrics::WINDOW_RESIZE_EDGE;
    let east = pointer.x > rect.right() - metrics::WINDOW_RESIZE_EDGE;
    let direction = match (north, south, west, east) {
        (true, false, true, false) => Some(egui::ResizeDirection::NorthWest),
        (true, false, false, true) => Some(egui::ResizeDirection::NorthEast),
        (false, true, true, false) => Some(egui::ResizeDirection::SouthWest),
        (false, true, false, true) => Some(egui::ResizeDirection::SouthEast),
        (true, false, _, _) => Some(egui::ResizeDirection::North),
        (false, true, _, _) => Some(egui::ResizeDirection::South),
        (_, _, true, false) => Some(egui::ResizeDirection::West),
        (_, _, false, true) => Some(egui::ResizeDirection::East),
        _ => None,
    };
    let Some(direction) = direction else {
        return;
    };

    let cursor = match direction {
        egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => {
            egui::CursorIcon::ResizeNwSe
        }
        egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => {
            egui::CursorIcon::ResizeNeSw
        }
        egui::ResizeDirection::West | egui::ResizeDirection::East => {
            egui::CursorIcon::ResizeHorizontal
        }
        egui::ResizeDirection::North | egui::ResizeDirection::South => {
            egui::CursorIcon::ResizeVertical
        }
    };
    ctx.set_cursor_icon(cursor);
    if pressed {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
    }
}
