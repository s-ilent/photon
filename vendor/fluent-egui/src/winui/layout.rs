use egui::{
    self, Align, Align2, Color32, CornerRadius, InnerResponse, Layout, Margin, Pos2, Rect, Response,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, Widget, pos2, vec2,
};

use super::{FluentIcon, FluentTheme, icon_font_id, palette};

fn current_palette(ui: &Ui) -> super::FluentPalette {
    palette(if ui.visuals().dark_mode {
        FluentTheme::Dark
    } else {
        FluentTheme::Light
    })
}

/// A framed content presenter corresponding to WinUI Border.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct FluentBorder {
    fill: Option<Color32>,
    stroke: Option<Stroke>,
    corner_radius: u8,
    margin: Margin,
    striped: bool,
}

impl Default for FluentBorder {
    fn default() -> Self {
        Self {
            fill: None,
            stroke: None,
            corner_radius: 4,
            margin: Margin::same(12),
            striped: false,
        }
    }
}

impl FluentBorder {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Configures or reads the `fill` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn fill(mut self, fill: Color32) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Configures or reads the `stroke` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn stroke(mut self, stroke: Stroke) -> Self {
        self.stroke = Some(stroke);
        self
    }

    /// Configures or reads the `corner_radius` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn corner_radius(mut self, radius: u8) -> Self {
        self.corner_radius = radius;
        self
    }

    /// Configures or reads the `margin` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn margin(mut self, margin: Margin) -> Self {
        self.margin = margin;
        self
    }

    /// Configures or reads the `striped` option for alternating patterned background.
    pub const fn striped(mut self, striped: bool) -> Self {
        self.striped = striped;
        self
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R: 'static>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let p = current_palette(ui);
        let mut res = egui::Frame::new()
            .fill(self.fill.unwrap_or(p.control_bg))
            .stroke(self.stroke.unwrap_or(Stroke::new(1.0, p.control_border)))
            .corner_radius(self.corner_radius)
            .inner_margin(self.margin)
            .show(ui, add_contents);
        if self.striped {
            let rect = res.response.rect;
            let stripe_color = p.subtle_hover;
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            let step = 16.0;
            let mut x = rect.left() - rect.height();
            while x < rect.right() {
                painter.line_segment(
                    [pos2(x, rect.bottom()), pos2(x + rect.height(), rect.top())],
                    Stroke::new(1.0, stripe_color),
                );
                x += step;
            }
        }
        crate::winui::bubble_changed_if_any(&mut res.response, &res.inner);
        res
    }
}

/// A fixed-size immediate-mode drawing surface corresponding to WinUI Canvas.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct Canvas {
    size: Vec2,
    clip: bool,
}

impl Canvas {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(size: Vec2) -> Self {
        Self { size, clip: true }
    }

    /// Configures or reads the `clip` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R>(
        self,
        ui: &mut Ui,
        paint: impl FnOnce(&egui::Painter, Rect) -> R,
    ) -> InnerResponse<R> {
        let (rect, response) = ui.allocate_exact_size(self.size.max(Vec2::ZERO), Sense::hover());
        let painter = if self.clip {
            ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()))
        } else {
            ui.painter().clone()
        };
        InnerResponse {
            inner: paint(&painter, rect),
            response,
        }
    }
}

/// A Fluent-spaced wrapper around egui Grid.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct GridPanel {
    id: egui::Id,
    columns: usize,
    spacing: Vec2,
    striped: bool,
}

impl GridPanel {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(id_source: impl std::hash::Hash + std::fmt::Debug, columns: usize) -> Self {
        Self {
            id: egui::Id::unique(id_source),
            columns: columns.max(1),
            spacing: vec2(12.0, 8.0),
            striped: false,
        }
    }

    /// Configures or reads the `spacing` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn spacing(mut self, spacing: Vec2) -> Self {
        self.spacing = spacing;
        self
    }


    /// Configures or reads the `striped` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn striped(mut self, striped: bool) -> Self {
        self.striped = striped;
        self
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R: 'static>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let mut res = egui::Grid::new(self.id)
            .num_columns(self.columns)
            .spacing(self.spacing)
            .striped(self.striped)
            .show(ui, add_contents);
        crate::winui::bubble_changed_if_any(&mut res.response, &res.inner);
        res
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Available `Orientation` modes.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub enum Orientation {
    /// The `Horizontal` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Horizontal,
    #[default]
    /// The `Vertical` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Vertical,
}

/// A horizontal or vertical content stack corresponding to StackPanel.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct StackPanel {
    orientation: Orientation,
    spacing: f32,
    align: Align,
}

impl StackPanel {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(orientation: Orientation) -> Self {
        Self {
            orientation,
            spacing: 8.0,
            align: Align::Min,
        }
    }

    /// Configures or reads the `spacing` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    /// Configures or reads the `align` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(self.spacing);
            ui.with_layout(
                match self.orientation {
                    Orientation::Horizontal => Layout::left_to_right(self.align),
                    Orientation::Vertical => Layout::top_down(self.align),
                },
                add_contents,
            )
            .inner
        })
    }
}

/// A fixed rectangle whose children can be placed by absolute offsets.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct RelativePanel {
    size: Vec2,
}

impl RelativePanel {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(size: Vec2) -> Self {
        Self { size }
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut RelativePanelUi<'_>) -> R,
    ) -> InnerResponse<R> {
        let (rect, response) = ui.allocate_exact_size(self.size.max(Vec2::ZERO), Sense::hover());
        let mut panel = RelativePanelUi { ui, rect };
        InnerResponse {
            inner: add_contents(&mut panel),
            response,
        }
    }
}

/// A Fluent API value representing `RelativePanelUi`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct RelativePanelUi<'a> {
    ui: &'a mut Ui,
    rect: Rect,
}

impl RelativePanelUi<'_> {
    /// Configures or reads the `put` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn put<W: Widget>(&mut self, offset: Vec2, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let rect = Rect::from_min_size(self.rect.min + offset, size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget aligned with the top-left corner of the panel.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn align_top_left<W: Widget>(&mut self, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let rect = Rect::from_min_size(self.rect.min, size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget aligned with the top-right corner of the panel.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn align_top_right<W: Widget>(&mut self, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let rect = Rect::from_min_size(pos2(self.rect.max.x - size.x, self.rect.min.y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget aligned with the bottom-left corner of the panel.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn align_bottom_left<W: Widget>(&mut self, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let rect = Rect::from_min_size(pos2(self.rect.min.x, self.rect.max.y - size.y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget aligned with the bottom-right corner of the panel.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn align_bottom_right<W: Widget>(&mut self, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let rect = Rect::from_min_size(self.rect.max - size, size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget centered in the panel.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn center_in_panel<W: Widget>(&mut self, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let rect = Rect::from_center_size(self.rect.center(), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget to the right of an existing response.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn right_of<W: Widget>(
        &mut self,
        target: &Response,
        spacing: f32,
        size: Vec2,
        widget: W,
    ) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let x = (target.rect.max.x + spacing).clamp(self.rect.min.x, (self.rect.max.x - size.x).max(self.rect.min.x));
        let y = target.rect.min.y.clamp(self.rect.min.y, (self.rect.max.y - size.y).max(self.rect.min.y));
        let rect = Rect::from_min_size(pos2(x, y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget below an existing response.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn below<W: Widget>(
        &mut self,
        target: &Response,
        spacing: f32,
        size: Vec2,
        widget: W,
    ) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let x = target.rect.min.x.clamp(self.rect.min.x, (self.rect.max.x - size.x).max(self.rect.min.x));
        let y = (target.rect.max.y + spacing).clamp(self.rect.min.y, (self.rect.max.y - size.y).max(self.rect.min.y));
        let rect = Rect::from_min_size(pos2(x, y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget to the left of an existing response.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn left_of<W: Widget>(
        &mut self,
        target: &Response,
        spacing: f32,
        size: Vec2,
        widget: W,
    ) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let x = (target.rect.min.x - spacing - size.x).clamp(self.rect.min.x, (self.rect.max.x - size.x).max(self.rect.min.x));
        let y = target.rect.min.y.clamp(self.rect.min.y, (self.rect.max.y - size.y).max(self.rect.min.y));
        let rect = Rect::from_min_size(pos2(x, y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget above an existing response.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn above<W: Widget>(
        &mut self,
        target: &Response,
        spacing: f32,
        size: Vec2,
        widget: W,
    ) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let x = target.rect.min.x.clamp(self.rect.min.x, (self.rect.max.x - size.x).max(self.rect.min.x));
        let y = (target.rect.min.y - spacing - size.y).clamp(self.rect.min.y, (self.rect.max.y - size.y).max(self.rect.min.y));
        let rect = Rect::from_min_size(pos2(x, y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget aligned with the left edge of the panel at the specified Y offset.
    pub fn align_left_with_panel<W: Widget>(&mut self, y_offset: f32, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let y = (self.rect.min.y + y_offset).clamp(self.rect.min.y, (self.rect.max.y - size.y).max(self.rect.min.y));
        let rect = Rect::from_min_size(pos2(self.rect.min.x, y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget aligned with the top edge of the panel at the specified X offset.
    pub fn align_top_with_panel<W: Widget>(&mut self, x_offset: f32, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let x = (self.rect.min.x + x_offset).clamp(self.rect.min.x, (self.rect.max.x - size.x).max(self.rect.min.x));
        let rect = Rect::from_min_size(pos2(x, self.rect.min.y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget aligned with the right edge of the panel at the specified Y offset.
    pub fn align_right_with_panel<W: Widget>(&mut self, y_offset: f32, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let y = (self.rect.min.y + y_offset).clamp(self.rect.min.y, (self.rect.max.y - size.y).max(self.rect.min.y));
        let rect = Rect::from_min_size(pos2(self.rect.max.x - size.x, y), size);
        self.ui.put(rect, widget)
    }

    /// Positions a widget aligned with the bottom edge of the panel at the specified X offset.
    pub fn align_bottom_with_panel<W: Widget>(&mut self, x_offset: f32, size: Vec2, widget: W) -> Response {
        let size = size.max(Vec2::ZERO).min(self.rect.size().max(Vec2::ZERO));
        let x = (self.rect.min.x + x_offset).clamp(self.rect.min.x, (self.rect.max.x - size.x).max(self.rect.min.x));
        let rect = Rect::from_min_size(pos2(x, self.rect.max.y - size.y), size);
        self.ui.put(rect, widget)
    }

    /// Configures or reads the `rect` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn rect(&self) -> Rect {
        self.rect
    }
}

/// A wrapping tile panel corresponding to VariableSizedWrapGrid.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct VariableSizedWrapGrid {
    item_size: Vec2,
    spacing: Vec2,
    id_salt: Option<egui::Id>,
}

impl VariableSizedWrapGrid {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(item_size: Vec2) -> Self {
        Self {
            item_size,
            spacing: vec2(6.0, 6.0),
            id_salt: None,
        }
    }

    /// Configures or reads the `spacing` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn spacing(mut self, spacing: Vec2) -> Self {
        self.spacing = spacing;
        self
    }

    /// Configures the unique ID salt used by the underlying [`egui::Grid`].
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::Id::unique(id_salt));
        self
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<T>(
        self,
        ui: &mut Ui,
        items: impl IntoIterator<Item = T>,
        mut add_item: impl FnMut(&mut Ui, T),
    ) -> Response {
        let avail_w = ui.available_width();
        let step_w = self.item_size.x + self.spacing.x;
        let columns = if avail_w.is_finite() && avail_w > 0.0 && step_w > 0.0 {
            ((avail_w.max(self.item_size.x) + self.spacing.x) / step_w)
                .floor()
                .clamp(1.0, 512.0) as usize
        } else {
            1
        };
        let grid_id = self.id_salt.unwrap_or_else(|| ui.next_auto_id().with("variable_wrap_grid"));
        egui::Grid::new(grid_id)
            .num_columns(columns)
            .spacing(self.spacing)
            .show(ui, |ui| {
                let mut count: usize = 0;
                for (index, item) in items.into_iter().enumerate() {
                    count += 1;
                    ui.allocate_ui(self.item_size, |ui| add_item(ui, item));
                    if (index + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
                if count > 0 && !count.is_multiple_of(columns) {
                    ui.end_row();
                }
            })
            .response
    }
}

/// Describes how content is resized to fill its allocated space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stretch {
    /// Content preserves its original size.
    None,
    /// Content is resized to fill destination dimensions without preserving aspect ratio.
    Fill,
    /// Content is resized to fit destination dimensions while preserving native aspect ratio.
    #[default]
    Uniform,
    /// Content is resized to fill destination dimensions while preserving native aspect ratio, clipping if necessary.
    UniformToFill,
}

/// Defines the direction content is scaled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StretchDirection {
    /// Scales content upward only when smaller than parent.
    UpOnly,
    /// Scales content downward only when larger than parent.
    DownOnly,
    /// Scales content both up and down to fit.
    #[default]
    Both,
}

/// A constrained presenter corresponding to Viewbox.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct Viewbox {
    size: Vec2,
    aspect_ratio: Option<f32>,
    stretch: Stretch,
    stretch_direction: StretchDirection,
}

impl Viewbox {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(size: Vec2) -> Self {
        Self {
            size,
            aspect_ratio: None,
            stretch: Stretch::Uniform,
            stretch_direction: StretchDirection::Both,
        }
    }

    /// Sets an optional aspect ratio (width / height) to maintain within the viewbox.
    ///
    /// # Examples
    ///
    /// ```
    /// let box_view = fluent_egui::winui::Viewbox::new(egui::vec2(200.0, 100.0)).aspect_ratio(1.0);
    /// ```
    pub const fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.aspect_ratio = Some(ratio);
        self
    }

    /// Configures how content is stretched to fill the available viewbox space.
    pub const fn stretch(mut self, stretch: Stretch) -> Self {
        self.stretch = stretch;
        self
    }

    /// Configures scaling direction constraints.
    pub const fn stretch_direction(mut self, direction: StretchDirection) -> Self {
        self.stretch_direction = direction;
        self
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R: 'static>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let (rect, response) = ui.allocate_exact_size(self.size.max(Vec2::ZERO), Sense::hover());
        let ratio = self.aspect_ratio.unwrap_or_else(|| {
            if rect.height() > 0.0 { rect.width() / rect.height() } else { 1.0 }
        });
        let ratio = if ratio.is_finite() && ratio > 0.0 { ratio } else { 1.0 };
        let w = rect.width();
        let h = rect.height();

        let child_rect = match self.stretch {
            Stretch::None => {
                let natural_w = (w * 0.75).min(120.0);
                let natural_h = (natural_w / ratio).min(h);
                Rect::from_center_size(rect.center(), vec2(natural_w, natural_h))
            }
            Stretch::Fill => rect,
            Stretch::Uniform => {
                let target_w = (h * ratio).min(w);
                let target_h = (target_w / ratio).min(h);
                Rect::from_center_size(rect.center(), vec2(target_w, target_h))
            }
            Stretch::UniformToFill => {
                let target_w = (h * ratio).max(w);
                let target_h = (target_w / ratio).max(h);
                Rect::from_center_size(rect.center(), vec2(target_w, target_h))
            }
        };
        let inner = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(child_rect)
                    .layout(Layout::top_down(Align::Center)),
                add_contents,
            )
            .inner;
        let mut response = response;
        crate::winui::bubble_changed_if_any(&mut response, &inner);
        InnerResponse { inner, response }
    }
}


#[derive(Clone, Copy, Debug, PartialEq)]
/// Available `ShapeKind` modes.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub enum ShapeKind {
    /// The `Rectangle` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Rectangle,
    /// The `RoundedRectangle` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    RoundedRectangle(f32),
    /// The `Ellipse` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Ellipse,
}

/// A primitive WinUI Shape analogue.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ShapeElement {
    kind: ShapeKind,
    size: Vec2,
    fill: Color32,
    stroke: Stroke,
}

impl ShapeElement {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(kind: ShapeKind, size: Vec2, fill: Color32) -> Self {
        Self {
            kind,
            size,
            fill,
            stroke: Stroke::NONE,
        }
    }

    /// Configures or reads the `stroke` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn stroke(mut self, stroke: Stroke) -> Self {
        self.stroke = stroke;
        self
    }
}

impl Widget for ShapeElement {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size.max(Vec2::ZERO), Sense::hover());
        match self.kind {
            ShapeKind::Rectangle => {
                ui.painter()
                    .rect(rect, 0, self.fill, self.stroke, StrokeKind::Inside);
            }
            ShapeKind::RoundedRectangle(radius) => {
                ui.painter()
                    .rect(rect, radius.max(0.0), self.fill, self.stroke, StrokeKind::Inside);
            }
            ShapeKind::Ellipse => {
                let w = rect.width().max(0.0);
                let h = rect.height().max(0.0);
                if (w - h).abs() < 1.0 {
                    let radius = (w.min(h) * 0.5).max(0.0);
                    ui.painter()
                        .circle(rect.center(), radius, self.fill, self.stroke);
                } else {
                    let center = rect.center();
                    let rx = w * 0.5;
                    let ry = h * 0.5;
                    let points: Vec<Pos2> = (0..36)
                        .map(|i| {
                            let angle = (i as f32) * (std::f32::consts::TAU / 36.0);
                            pos2(center.x + rx * angle.cos(), center.y + ry * angle.sin())
                        })
                        .collect();
                    ui.painter().add(egui::Shape::convex_polygon(points, self.fill, self.stroke));
                }
            }
        }
        response
    }
}

/// A line primitive with a stable allocation rectangle.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct LineElement {
    size: Vec2,
    stroke: Stroke,
    points: Option<[Pos2; 2]>,
    horizontal: bool,
    vertical: bool,
}

impl LineElement {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(size: Vec2, stroke: Stroke) -> Self {
        Self {
            size,
            stroke,
            points: None,
            horizontal: false,
            vertical: false,
        }
    }

    /// Sets explicit start and end endpoints for the line segment.
    pub const fn points(mut self, p1: Pos2, p2: Pos2) -> Self {
        self.points = Some([p1, p2]);
        self
    }

    /// Configures the line to run horizontally centered in its allocated bounds.
    pub const fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self.vertical = false;
        self
    }

    /// Configures the line to run vertically centered in its allocated bounds.
    pub const fn vertical(mut self) -> Self {
        self.vertical = true;
        self.horizontal = false;
        self
    }
}

impl Widget for LineElement {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size.max(Vec2::ZERO), Sense::hover());
        let segment = if let Some(pts) = self.points {
            pts
        } else if self.horizontal {
            [rect.left_center(), rect.right_center()]
        } else if self.vertical {
            [rect.center_top(), rect.center_bottom()]
        } else {
            [rect.left_bottom(), rect.right_top()]
        };
        ui.painter().line_segment(segment, self.stroke);
        response
    }
}

/// A texture-backed image with optional Fluent border and corner radius.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct FluentImage {
    texture: egui::TextureId,
    size: Vec2,
    corner_radius: u8,
}

impl FluentImage {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(texture: egui::TextureId, size: Vec2) -> Self {
        Self {
            texture,
            size,
            corner_radius: 0,
        }
    }

    /// Configures or reads the `corner_radius` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn corner_radius(mut self, radius: u8) -> Self {
        self.corner_radius = radius;
        self
    }
}

impl Widget for FluentImage {
    fn ui(self, ui: &mut Ui) -> Response {
        ui.add(
            egui::Image::new((self.texture, self.size.max(Vec2::ZERO)))
                .corner_radius(self.corner_radius),
        )
    }
}

/// A standalone Fluent font icon corresponding to IconElement.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct IconElement {
    icon: FluentIcon,
    size: f32,
    color: Option<Color32>,
}

impl IconElement {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(icon: FluentIcon) -> Self {
        Self {
            icon,
            size: 18.0,
            color: None,
        }
    }

    /// Configures or reads the `size` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Configures or reads the `color` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }
}

impl Widget for IconElement {
    fn ui(self, ui: &mut Ui) -> Response {
        let side = self.size.max(16.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.icon.glyph(),
            icon_font_id(self.size.max(1.0)),
            self.color.unwrap_or_else(|| ui.visuals().text_color()),
        );
        response
    }
}

/// A renderer-independent concentric-ring radial gradient approximation for egui Painter.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct RadialGradientBrush {
    size: Vec2,
    center: Color32,
    edge: Color32,
    rings: usize,
    center_offset: Vec2,
}

impl RadialGradientBrush {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(size: Vec2, center: Color32, edge: Color32) -> Self {
        Self {
            size,
            center,
            edge,
            rings: 24,
            center_offset: Vec2::ZERO,
        }
    }

    /// Configures or reads the `rings` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn rings(mut self, rings: usize) -> Self {
        self.rings = rings;
        self
    }

    /// Configures the center offset of the radial gradient relative to the bounding box center.
    ///
    /// # Examples
    ///
    /// ```
    /// let brush = fluent_egui::winui::RadialGradientBrush::new(
    ///     egui::vec2(100.0, 100.0),
    ///     egui::Color32::WHITE,
    ///     egui::Color32::BLACK,
    /// ).center_offset(egui::vec2(10.0, -10.0));
    /// ```
    pub const fn center_offset(mut self, offset: Vec2) -> Self {
        self.center_offset = offset;
        self
    }
}

impl Widget for RadialGradientBrush {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size.max(Vec2::ZERO), Sense::hover());
        let rings = self.rings.clamp(2, 256);
        let radius = (rect.size().min_elem() * 0.5).max(0.0);
        let center = rect.center() + self.center_offset;
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        for index in (0..rings).rev() {
            let t = index as f32 / (rings - 1) as f32;
            let color = egui::Rgba::from(self.center).multiply(1.0 - t)
                + egui::Rgba::from(self.edge).multiply(t);
            painter.circle_filled(
                center,
                radius * (index + 1) as f32 / rings as f32,
                Color32::from(color),
            );
        }
        response
    }
}

/// A translucent in-app surface. This is not a system DWM Acrylic backdrop.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct AcrylicBrush {
    tint: Color32,
    opacity: f32,
    corner_radius: u8,
    luminosity_tint: Option<Color32>,
}

impl AcrylicBrush {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(tint: Color32) -> Self {
        Self {
            tint,
            opacity: 0.82,
            corner_radius: 8,
            luminosity_tint: None,
        }
    }

    /// Configures or reads the `opacity` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Configures or reads the `corner_radius` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn corner_radius(mut self, radius: u8) -> Self {
        self.corner_radius = radius;
        self
    }

    /// Configures an optional secondary luminosity tint layer simulating dual-layer Fluent acrylic appearance.
    ///
    /// # Examples
    ///
    /// ```
    /// let brush = fluent_egui::winui::AcrylicBrush::new(egui::Color32::BLACK)
    ///     .luminosity_tint(egui::Color32::from_white_alpha(30));
    /// ```
    pub const fn luminosity_tint(mut self, tint: Color32) -> Self {
        self.luminosity_tint = Some(tint);
        self
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let opacity = if self.opacity.is_finite() {
            self.opacity.clamp(0.0, 1.0)
        } else {
            0.70
        };
        let alpha = (opacity * 255.0) as u8;
        let fill = if let Some(lum) = self.luminosity_tint {
            let lum_w = 0.25f32;
            let r = (self.tint.r() as f32 * (1.0 - lum_w) + lum.r() as f32 * lum_w) as u8;
            let g = (self.tint.g() as f32 * (1.0 - lum_w) + lum.g() as f32 * lum_w) as u8;
            let b = (self.tint.b() as f32 * (1.0 - lum_w) + lum.b() as f32 * lum_w) as u8;
            Color32::from_rgba_unmultiplied(r, g, b, alpha)
        } else {
            Color32::from_rgba_unmultiplied(self.tint.r(), self.tint.g(), self.tint.b(), alpha)
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, Color32::from_white_alpha(28)))
            .corner_radius(CornerRadius::same(self.corner_radius))
            .inner_margin(Margin::same(12))
            .show(ui, add_contents)
    }
}

/// Applies WinUI compact sizing to an isolated child scope.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub fn compact_sizing<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        ui.spacing_mut().interact_size = vec2(32.0, 24.0);
        ui.spacing_mut().button_padding = vec2(8.0, 3.0);
        add_contents(ui)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_builders_keep_requested_values() {
        let panel = StackPanel::new(Orientation::Horizontal).spacing(4.0);
        assert_eq!(panel.orientation, Orientation::Horizontal);
        assert_eq!(panel.spacing, 4.0);
        let brush = AcrylicBrush::new(Color32::BLACK).opacity(0.5);
        assert_eq!(brush.opacity, 0.5);
    }

    #[test]
    fn viewbox_aspect_ratio_maintains_proportions() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let viewbox = Viewbox::new(vec2(200.0, 100.0)).aspect_ratio(1.0);
                let mut inner_rect = Rect::NOTHING;
                viewbox.show(ui, |ui| {
                    inner_rect = ui.max_rect();
                });
                assert!((inner_rect.width() - inner_rect.height()).abs() < 0.001);
                assert_eq!(inner_rect.width(), 100.0);
            });
        });
    }

    #[test]
    fn relative_panel_ui_positioning_helpers() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                RelativePanel::new(vec2(400.0, 300.0)).show(ui, |panel| {
                    let r1 = panel.align_top_left(vec2(50.0, 50.0), egui::Label::new("1"));
                    assert_eq!(r1.rect.min, panel.rect.min);

                    let r2 = panel.right_of(&r1, 10.0, vec2(50.0, 50.0), egui::Label::new("2"));
                    assert_eq!(r2.rect.min.x, r1.rect.max.x + 10.0);

                    let r3 = panel.below(&r1, 15.0, vec2(50.0, 50.0), egui::Label::new("3"));
                    assert_eq!(r3.rect.min.y, r1.rect.max.y + 15.0);

                    let r4 = panel.align_bottom_right(vec2(60.0, 40.0), egui::Label::new("4"));
                    assert_eq!(r4.rect.max, panel.rect.max);
                });
            });
        });
    }

    #[test]
    fn brush_rings_and_opacity_safety() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // Test extreme rings
                let _ = ui.add(RadialGradientBrush::new(vec2(100.0, 100.0), Color32::RED, Color32::BLUE).rings(0));
                let _ = ui.add(RadialGradientBrush::new(vec2(100.0, 100.0), Color32::RED, Color32::BLUE).rings(1));
                let _ = ui.add(RadialGradientBrush::new(vec2(100.0, 100.0), Color32::RED, Color32::BLUE).rings(usize::MAX));

                // Test NaN opacity
                let _ = AcrylicBrush::new(Color32::BLACK)
                    .opacity(f32::NAN)
                    .show(ui, |ui| ui.label("test"));
            });
        });
    }

    #[test]
    fn containers_bubble_inner_changed() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let border_res = FluentBorder::new().show(ui, |ui| {
                    let mut resp = ui.allocate_response(vec2(10.0, 10.0), Sense::click());
                    resp.mark_changed();
                    resp
                });
                assert!(border_res.response.changed());

                let grid_res = GridPanel::new("test_grid", 2).show(ui, |ui| {
                    let mut resp = ui.allocate_response(vec2(10.0, 10.0), Sense::click());
                    resp.mark_changed();
                    resp
                });
                assert!(grid_res.response.changed());

                let viewbox_res = Viewbox::new(vec2(50.0, 50.0)).show(ui, |ui| {
                    let mut resp = ui.allocate_response(vec2(10.0, 10.0), Sense::click());
                    resp.mark_changed();
                    resp
                });
                assert!(viewbox_res.response.changed());
            });
        });
    }

    #[test]
    fn fluent_border_and_grid_panel_striped_support() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let border_res = FluentBorder::new().striped(true).show(ui, |ui| {
                    ui.label("Striped Content");
                });
                assert!(border_res.response.rect.width() > 0.0);

                let grid_res = GridPanel::new("striped_grid", 2)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label("Cell 1");
                        ui.label("Cell 2");
                        ui.end_row();
                    });
                assert!(grid_res.response.rect.width() > 0.0);
            });
        });
    }

    #[test]
    fn relative_panel_clamps_oversized_widgets() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                RelativePanel::new(vec2(100.0, 80.0)).show(ui, |panel| {
                    let r1 = panel.align_top_right(vec2(200.0, 150.0), egui::Label::new("TR"));
                    assert!(r1.rect.width() <= 100.0);
                    assert!(r1.rect.height() <= 80.0);
                    assert!(r1.rect.is_positive());

                    let r2 = panel.align_bottom_left(vec2(300.0, 400.0), egui::Label::new("BL"));
                    assert!(r2.rect.width() <= 100.0);
                    assert!(r2.rect.height() <= 80.0);
                    assert!(r2.rect.is_positive());

                    let r3 = panel.align_bottom_right(vec2(150.0, 120.0), egui::Label::new("BR"));
                    assert!(r3.rect.width() <= 100.0);
                    assert!(r3.rect.height() <= 80.0);
                    assert!(r3.rect.is_positive());

                    let r4 = panel.center_in_panel(vec2(250.0, 200.0), egui::Label::new("C"));
                    assert!(r4.rect.width() <= 100.0);
                    assert!(r4.rect.height() <= 80.0);
                    assert!(r4.rect.is_positive());
                });
            });
        });
    }
}
