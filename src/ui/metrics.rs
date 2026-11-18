//! The one metrics vocabulary for Photon's chrome. Every control size,
//! padding, radius and column width is named here; call sites never write a
//! pixel number inline. The Fluent widget set is the reference: its controls
//! are `CONTROL_HEIGHT` tall, and egui's own `interact_size` is pinned to the
//! same value in `theme::apply_style`, so egui-native controls (sliders, drag
//! values, menus, combo boxes) and Fluent controls line up in one row.

/// The height of every interactive control (Fluent's control size). egui's
/// `interact_size.y` is pinned to this, so nothing in a form row is shorter
/// than anything else.
pub(crate) const CONTROL_HEIGHT: f32 = 32.0;

/// Integrated Windows titlebar row and its interactive dimensions.
pub(crate) const TITLEBAR_HEIGHT: f32 = 44.0;
pub(crate) const TITLEBAR_SIDE_PAD: f32 = 6.0;
pub(crate) const WINDOW_RESIZE_EDGE: f32 = 6.0;
pub(crate) const TITLEBAR_ICON_SIZE: f32 = 20.0;
pub(crate) const TITLEBAR_ICON_LEFT_INSET: f32 = 4.0;
pub(crate) const TITLEBAR_ICON_TITLE_GAP: f32 = 12.0;
pub(crate) const TITLEBAR_TITLE_WIDTH: f32 = 64.0;
pub(crate) const TITLEBAR_BRAND_MENU_GAP: f32 = 24.0;
pub(crate) const TITLEBAR_MENU_BUTTON_PAD_X: f32 = 2.0;
pub(crate) const WINDOW_CONTROL_WIDTH: f32 = 44.0;
pub(crate) const WINDOW_CONTROL_STROKE: f32 = 1.2;
pub(crate) const WINDOW_CONTROL_ICON_SIZE: f32 = 12.0;
pub(crate) const WINDOW_CONTROL_CLOSE_FONT_SIZE: f32 = 16.0;
pub(crate) const WINDOW_CONTROL_MINIMIZE_HALF_WIDTH: f32 = 6.0;
pub(crate) const WINDOW_CONTROL_MINIMIZE_Y: f32 = 4.0;
pub(crate) const WINDOW_CONTROL_RESTORE_SIZE: f32 = 10.0;
pub(crate) const WINDOW_CONTROL_RESTORE_BACK_OFFSET: f32 = 3.0;
pub(crate) const WINDOW_CONTROL_RESTORE_FRONT_OFFSET: f32 = 1.0;

/// Footer zoom controls adapt to the app width; narrow windows keep the preset menu.
pub(crate) const ZOOM_SLIDER_WIDTH: f32 = 112.0;
pub(crate) const ZOOM_SLIDER_BREAKPOINT: f32 = 900.0;
pub(crate) const ZOOM_MENU_WIDTH: f32 = 104.0;

/// Button padding: Fluent's controls are wide and short; egui's 0.34 default
/// (4, 1) reads cramped beside them.
pub(crate) const BUTTON_PAD_X: f32 = 10.0;
pub(crate) const BUTTON_PAD_Y: f32 = 4.0;

/// Gap between related controls on one line, and the label→field gap of a
/// Grid form.
pub(crate) const ITEM_GAP: f32 = 8.0;
pub(crate) const FORM_SPACING: f32 = 12.0;
/// Gap between form rows inside a card.
pub(crate) const ROW_GAP: f32 = 6.0;
/// Gap between stacked cards.
pub(crate) const SECTION_GAP: f32 = 10.0;

/// Corner radii: small controls and the larger cards/windows.
pub(crate) const WIDGET_RADIUS: u8 = 2;
pub(crate) const CARD_RADIUS: u8 = 6;

/// Settings card padding, and the hairline between rows inside one.
pub(crate) const CARD_MARGIN: f32 = 12.0;
pub(crate) const HAIRLINE: f32 = 1.0;

/// Form column widths: the fixed control column of a settings row and its
/// wider variant (combos with long values); the Batch Convert forms' label
/// column and the Image Information rows' have their own.
pub(crate) const CONTROL_COLUMN: f32 = 180.0;
pub(crate) const BATCH_LABEL_WIDTH: f32 = 120.0;
pub(crate) const INFO_LABEL_WIDTH: f32 = 104.0;
pub(crate) const CONTROL_COLUMN_WIDE: f32 = 220.0;

/// The token-drawn checkbox: box side, gap to the caption, and the tick size.
pub(crate) const CHECKBOX_SIDE: f32 = 20.0;
pub(crate) const CHECKBOX_GAP: f32 = 8.0;
pub(crate) const CHECKBOX_TICK: f32 = 14.0;

/// Icon buttons draw their glyph at the body font size (`ICON_GLYPH_SCALE`
/// scales it) inside a square cell of `CONTROL_HEIGHT`.
pub(crate) const ICON_GLYPH_SCALE: f32 = 1.0;

/// The centre-screen overlay: icon size and headline size.
pub(crate) const OVERLAY_ICON: f32 = 32.0;
pub(crate) const OVERLAY_LABEL: f32 = 18.0;
/// The token-drawn "?" badge's diameter.
pub(crate) const BADGE_SIDE: f32 = 36.0;
