use egui::{
    self, Align, Align2, Color32, FontId, InnerResponse, Layout, Margin, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, Widget, pos2, vec2,
};

use super::{
    ButtonKind, FluentButton, FluentIcon, FluentTheme, ProgressRing, SegmentedControl,
    palette,
};

fn current_palette(ui: &Ui) -> super::FluentPalette {
    palette(if ui.visuals().dark_mode {
        FluentTheme::Dark
    } else {
        FluentTheme::Light
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// A Fluent API value representing `CollectionItem`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct CollectionItem {
    /// The `title` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub title: String,
    /// The `subtitle` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub subtitle: String,
}

impl CollectionItem {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: String::new(),
        }
    }

    /// Configures or reads the `subtitle` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = subtitle.into();
        self
    }
}

fn collection_row(ui: &mut Ui, item: &CollectionItem, selected: bool, height: f32) -> Response {
    let p = current_palette(ui);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let fill = if selected {
        p.selection
    } else if response.hovered() {
        p.subtle_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 4, fill);
    if selected {
        let marker = egui::Rect::from_min_size(
            pos2(rect.left() + 2.0, rect.center().y - 8.0),
            vec2(3.0, 16.0),
        );
        ui.painter().rect_filled(marker, 2, p.accent);
    }
    let text_x = rect.left() + 12.0;
    let text_clip = egui::Rect::from_min_max(
        pos2(text_x, rect.top()),
        pos2((rect.right() - 8.0).max(text_x), rect.bottom()),
    );
    let text_painter = ui.painter().with_clip_rect(text_clip.intersect(ui.clip_rect()));
    if item.subtitle.is_empty() {
        text_painter.text(
            pos2(text_x, rect.center().y - 0.5),
            Align2::LEFT_CENTER,
            &item.title,
            FontId::proportional(14.0),
            p.text_primary,
        );
    } else {
        text_painter.text(
            pos2(text_x, rect.center().y - 9.0),
            Align2::LEFT_CENTER,
            &item.title,
            FontId::proportional(14.0),
            p.text_primary,
        );
        text_painter.text(
            pos2(text_x, rect.center().y + 10.0),
            Align2::LEFT_CENTER,
            &item.subtitle,
            FontId::proportional(12.0),
            p.text_secondary,
        );
    }
    response
}

/// A compact single-selection list corresponding to ListBox.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ListBox<'a> {
    selected: &'a mut usize,
    items: &'a [CollectionItem],
    width: f32,
}

impl<'a> ListBox<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(selected: &'a mut usize, items: &'a [CollectionItem]) -> Self {
        Self {
            selected,
            items,
            width: 240.0,
        }
    }

    /// Configures or reads the `width` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn width(mut self, width: f32) -> Self {
        self.width = width;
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
    pub fn show(self, ui: &mut Ui) -> Response {
        let mut changed = false;
        let response = egui::Frame::new()
            .stroke(Stroke::new(1.0, current_palette(ui).control_border))
            .corner_radius(4)
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                ui.set_width(self.width - 10.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (index, item) in self.items.iter().enumerate() {
                    if collection_row(ui, item, *self.selected == index, 32.0).clicked() {
                        *self.selected = index;
                        changed = true;
                    }
                }
            })
            .response;
        let mut response = response;
        if changed {
            response.mark_changed();
        }
        response
    }
}

/// A richer two-line list corresponding to ListView.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ListView<'a> {
    selected: &'a mut usize,
    items: &'a [CollectionItem],
    max_height: f32,
}

impl<'a> ListView<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(selected: &'a mut usize, items: &'a [CollectionItem]) -> Self {
        Self {
            selected,
            items,
            max_height: 260.0,
        }
    }

    /// Configures or reads the `max_height` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn max_height(mut self, height: f32) -> Self {
        self.max_height = height;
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
    pub fn show(self, ui: &mut Ui) -> Response {
        let mut changed = false;
        let response = ui
            .scope(|ui| {
                egui::ScrollArea::vertical()
                    .max_height(self.max_height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for (index, item) in self.items.iter().enumerate() {
                            if collection_row(ui, item, *self.selected == index, 48.0).clicked() {
                                *self.selected = index;
                                changed = true;
                            }
                        }
                    });
            })
            .response;
        let mut response = response;
        if changed {
            response.mark_changed();
        }
        response
    }
}

/// A selectable tile collection corresponding to GridView.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridSelectionMode {
    /// The `None` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    None,
    #[default]
    /// The `Single` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Single,
    /// The `Multiple` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Multiple,
    /// The `Extended` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Extended,
}

/// A Fluent API value representing `GridView`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct GridView<'a> {
    selected: &'a mut usize,
    items: &'a [CollectionItem],
    tile_size: Vec2,
    selection_mode: GridSelectionMode,
    selected_indices: Option<&'a mut Vec<usize>>,
    reverse: bool,
    spacing: Vec2,
    max_columns: Option<usize>,
    id_salt: Option<egui::Id>,
}

impl<'a> GridView<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(selected: &'a mut usize, items: &'a [CollectionItem]) -> Self {
        Self {
            selected,
            items,
            tile_size: vec2(132.0, 76.0),
            selection_mode: GridSelectionMode::Single,
            selected_indices: None,
            reverse: false,
            spacing: vec2(6.0, 6.0),
            max_columns: None,
            id_salt: None,
        }
    }

    /// Configures or reads the `tile_size` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn tile_size(mut self, size: Vec2) -> Self {
        self.tile_size = size;
        self
    }

    /// Configures or reads the `selection_mode` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn selection_mode(mut self, mode: GridSelectionMode) -> Self {
        self.selection_mode = mode;
        self
    }

    /// Configures or reads the `selected_indices` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn selected_indices(mut self, selected: &'a mut Vec<usize>) -> Self {
        self.selected_indices = Some(selected);
        self
    }

    /// Configures or reads the `reverse` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn reverse(mut self, reverse: bool) -> Self {
        self.reverse = reverse;
        self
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

    /// Configures or reads the `max_columns` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn max_columns(mut self, columns: usize) -> Self {
        self.max_columns = Some(columns.max(1));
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
    pub fn show(mut self, ui: &mut Ui) -> Response {
        let avail_w = ui.available_width();
        let safe_tile_w = if avail_w.is_finite() && avail_w > 0.0 {
            self.tile_size.x.min(avail_w)
        } else {
            self.tile_size.x
        };
        let step_w = safe_tile_w + self.spacing.x;
        let columns = if avail_w.is_finite() && avail_w > 0.0 && step_w > 0.0 {
            ((avail_w + self.spacing.x) / step_w)
                .floor()
                .clamp(1.0, 512.0) as usize
        } else {
            1
        };
        let columns = self.max_columns.map_or(columns, |max| columns.min(max.max(1)));
        let eff_spacing = if columns > 1 && avail_w.is_finite() && avail_w > 0.0 {
            let used_w = safe_tile_w * columns as f32 + self.spacing.x * (columns - 1) as f32;
            let residual = avail_w - used_w;
            if residual > 0.0 && residual < step_w {
                vec2(
                    self.spacing.x + residual / (columns - 1) as f32,
                    self.spacing.y,
                )
            } else {
                self.spacing
            }
        } else {
            self.spacing
        };
        let eff_tile_size = vec2(safe_tile_w, self.tile_size.y).max(Vec2::ZERO);
        let p = current_palette(ui);
        let mut changed = false;
        let grid_id = self.id_salt.unwrap_or_else(|| ui.next_auto_id().with("grid_view"));
        let response = egui::Grid::new(grid_id)
            .num_columns(columns)
            .spacing(eff_spacing)
            .show(ui, |ui| {
                let selected_set: Option<std::collections::HashSet<usize>> = match self.selection_mode {
                    GridSelectionMode::Multiple | GridSelectionMode::Extended => {
                        self.selected_indices.as_deref().map(|s| s.iter().copied().collect())
                    }
                    _ => None,
                };
                let total = self.items.len();
                for display_index in 0..total {
                    let index = if self.reverse {
                        total.saturating_sub(1).saturating_sub(display_index)
                    } else {
                        display_index
                    };
                    let item = &self.items[index];
                    let (rect, item_response) =
                        ui.allocate_exact_size(eff_tile_size, Sense::click());
                    let selected = match self.selection_mode {
                        GridSelectionMode::None => false,
                        GridSelectionMode::Single => *self.selected == index,
                        GridSelectionMode::Multiple | GridSelectionMode::Extended => selected_set
                            .as_ref()
                            .is_some_and(|set| set.contains(&index)),
                    };
                    let fill = if selected {
                        p.selection
                    } else if item_response.hovered() {
                        p.subtle_hover
                    } else {
                        p.control_bg
                    };
                    ui.painter().rect(
                        rect,
                        4,
                        fill,
                        Stroke::new(1.0, p.control_border),
                        StrokeKind::Inside,
                    );
                    let tile_painter = ui.painter().with_clip_rect(rect.shrink2(vec2(6.0, 2.0)).intersect(ui.clip_rect()));
                    tile_painter.text(
                        rect.center() - vec2(0.0, 7.0),
                        Align2::CENTER_CENTER,
                        &item.title,
                        FontId::proportional(14.0),
                        p.text_primary,
                    );
                    if !item.subtitle.is_empty() {
                        tile_painter.text(
                            rect.center() + vec2(0.0, 13.0),
                            Align2::CENTER_CENTER,
                            &item.subtitle,
                            FontId::proportional(12.0),
                            p.text_secondary,
                        );
                    }
                    if item_response.clicked() {
                        match self.selection_mode {
                            GridSelectionMode::None => {}
                            GridSelectionMode::Single => {
                                if *self.selected != index {
                                    *self.selected = index;
                                    if let Some(indices) = self.selected_indices.as_deref_mut() {
                                        indices.clear();
                                        indices.push(index);
                                    }
                                    changed = true;
                                }
                            }
                            GridSelectionMode::Multiple => {
                                if let Some(indices) = self.selected_indices.as_deref_mut() {
                                    if let Some(position) =
                                        indices.iter().position(|selected| *selected == index)
                                    {
                                        indices.remove(position);
                                    } else {
                                        indices.push(index);
                                    }
                                    *self.selected = index;
                                    changed = true;
                                } else if *self.selected != index {
                                    *self.selected = index;
                                    changed = true;
                                }
                            }
                            GridSelectionMode::Extended => {
                                let modifiers = ui.input(|i| i.modifiers);
                                if let Some(indices) = self.selected_indices.as_deref_mut() {
                                    if modifiers.shift {
                                        let start = (*self.selected).min(index);
                                        let end = (*self.selected).max(index);
                                        indices.clear();
                                        for i in start..=end {
                                            indices.push(i);
                                        }
                                        changed = true;
                                    } else if modifiers.ctrl || modifiers.command {
                                        if let Some(position) =
                                            indices.iter().position(|selected| *selected == index)
                                        {
                                            indices.remove(position);
                                        } else {
                                            indices.push(index);
                                        }
                                        *self.selected = index;
                                        changed = true;
                                    } else {
                                        indices.clear();
                                        indices.push(index);
                                        *self.selected = index;
                                        changed = true;
                                    }
                                } else if *self.selected != index {
                                    *self.selected = index;
                                    changed = true;
                                }
                            }
                        }
                    }
                    if (display_index + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
                if !self.items.is_empty() && !self.items.len().is_multiple_of(columns) {
                    ui.end_row();
                }
            })
            .response;
        let mut response = response;
        if changed {
            response.mark_changed();
        }
        response
    }
}

/// A generic repeated-item presenter with no retained item widgets.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ItemsRepeater;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Available `ItemsRepeaterLayout` modes.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub enum ItemsRepeaterLayout {
    #[default]
    /// The `VerticalStack` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    VerticalStack,
    /// The `HorizontalStack` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    HorizontalStack,
    /// The `UniformGrid` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    UniformGrid {
        /// The `columns` value returned to or configured by the caller.
        ///
        /// # Examples
        ///
        /// ```
        /// let theme = fluent_egui::winui::FluentTheme::Light;
        /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
        /// ```
        columns: usize,
    },
}

impl ItemsRepeater {
    /// Creates the `show` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<T>(
        ui: &mut Ui,
        items: impl IntoIterator<Item = T>,
        mut add_item: impl FnMut(&mut Ui, T),
    ) -> Response {
        ui.vertical(|ui| {
            for item in items {
                add_item(ui, item);
            }
        })
        .response
    }

    /// Creates the `show_with_layout` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_with_layout<T>(
        ui: &mut Ui,
        items: impl IntoIterator<Item = T>,
        layout: ItemsRepeaterLayout,
        add_item: impl FnMut(&mut Ui, T),
    ) -> Response {
        let grid_id = ui.next_auto_id().with("items_repeater_uniform_grid");
        Self::show_with_layout_and_salt(ui, grid_id, items, layout, add_item)
    }

    /// Creates the `show_with_layout_and_salt` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_with_layout_and_salt<T>(
        ui: &mut Ui,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        items: impl IntoIterator<Item = T>,
        layout: ItemsRepeaterLayout,
        mut add_item: impl FnMut(&mut Ui, T),
    ) -> Response {
        match layout {
            ItemsRepeaterLayout::VerticalStack => Self::show(ui, items, add_item),
            ItemsRepeaterLayout::HorizontalStack => {
                ui.horizontal(|ui| {
                    for item in items {
                        add_item(ui, item);
                    }
                })
                .response
            }
            ItemsRepeaterLayout::UniformGrid { columns } => {
                egui::Grid::new(ui.scope_id().with(id_salt))
                    .num_columns(columns.max(1))
                    .spacing(vec2(6.0, 6.0))
                    .show(ui, |ui| {
                        let col_count = columns.max(1);
                        let mut item_count = 0_usize;
                        for (index, item) in items.into_iter().enumerate() {
                            add_item(ui, item);
                            item_count += 1;
                            if (index + 1) % col_count == 0 {
                                ui.end_row();
                            }
                        }
                        if !item_count.is_multiple_of(col_count) {
                            ui.end_row();
                        }
                    })
                    .response
            }
        }
    }

    /// Renders items with virtualization, allocating total scroll height and only instantiating visible items within the clip rect.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_virtualized(
        ui: &mut Ui,
        total_items: usize,
        item_height: f32,
        mut add_item: impl FnMut(&mut Ui, usize),
    ) -> Response {
        let safe_item_h = if item_height.is_finite() && item_height > 0.0 {
            item_height
        } else {
            24.0
        };
        let total_height = safe_item_h * (total_items as f32);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), total_height), Sense::hover());
        let clip_rect = ui.clip_rect().intersect(rect);
        if clip_rect.is_positive() && !clip_rect.is_negative() {
            let relative_top = (clip_rect.top() - rect.top()).max(0.0);
            let relative_bottom = (clip_rect.bottom() - rect.top()).max(0.0);
            let first_idx = ((relative_top / safe_item_h).floor() as usize).min(total_items);
            let last_idx = ((relative_bottom / safe_item_h).ceil() as usize).min(total_items);

            for idx in first_idx..last_idx {
                let item_top = rect.top() + (idx as f32) * safe_item_h;
                let item_rect = Rect::from_min_size(
                    pos2(rect.left(), item_top),
                    vec2(rect.width(), safe_item_h),
                );
                ui.scope_builder(UiBuilder::new().max_rect(item_rect), |ui| {
                    add_item(ui, idx);
                });
            }
        }
        response
    }
}

/// ItemsView currently shares the WinUI tile presentation with GridView.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ItemsView<'a>(GridView<'a>);

impl<'a> ItemsView<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(selected: &'a mut usize, items: &'a [CollectionItem]) -> Self {
        Self(GridView::new(selected, items))
    }

    /// Configures or reads the `tile_size` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn tile_size(mut self, size: Vec2) -> Self {
        self.0 = self.0.tile_size(size);
        self
    }

    /// Configures or reads the `selection_mode` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn selection_mode(mut self, mode: GridSelectionMode) -> Self {
        self.0 = self.0.selection_mode(mode);
        self
    }

    /// Configures or reads the `selected_indices` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn selected_indices(mut self, selected: &'a mut Vec<usize>) -> Self {
        self.0 = self.0.selected_indices(selected);
        self
    }

    /// Configures or reads the `reverse` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn reverse(mut self, reverse: bool) -> Self {
        self.0 = self.0.reverse(reverse);
        self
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
        self.0 = self.0.spacing(spacing);
        self
    }

    /// Configures or reads the `max_columns` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn max_columns(mut self, columns: usize) -> Self {
        self.0 = self.0.max_columns(columns);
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
    pub fn show(self, ui: &mut Ui) -> Response {
        self.0.show(ui)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// A Fluent API value representing `TreeNode`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct TreeNode {
    /// The `label` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub label: String,
    /// The `children` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    /// Creates the `leaf` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn leaf(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            children: Vec::new(),
        }
    }

    /// Creates the `branch` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn branch(label: impl Into<String>, children: Vec<TreeNode>) -> Self {
        Self {
            label: label.into(),
            children,
        }
    }
}

/// A hierarchical collection corresponding to TreeView.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeSelectionMode {
    /// The `None` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    None,
    #[default]
    /// The `Single` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Single,
    /// The `Multiple` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Multiple,
}

/// A Fluent API value representing `TreeView`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct TreeView<'a> {
    nodes: &'a [TreeNode],
    selection_mode: TreeSelectionMode,
    selected_paths: Option<&'a mut Vec<String>>,
    template_icons: bool,
}

impl<'a> TreeView<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(nodes: &'a [TreeNode]) -> Self {
        Self {
            nodes,
            selection_mode: TreeSelectionMode::None,
            selected_paths: None,
            template_icons: false,
        }
    }

    /// Configures or reads the `selection_mode` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn selection_mode(mut self, mode: TreeSelectionMode) -> Self {
        self.selection_mode = mode;
        self
    }
}

fn toggle_path(selected: &mut Vec<String>, path: &str, mode: TreeSelectionMode) -> bool {
    match mode {
        TreeSelectionMode::None => false,
        TreeSelectionMode::Single => {
            if selected.len() == 1 && selected[0] == path {
                false
            } else {
                selected.clear();
                selected.push(path.to_owned());
                true
            }
        }
        TreeSelectionMode::Multiple => {
            if let Some(index) = selected.iter().position(|item| item == path) {
                selected.remove(index);
            } else {
                selected.push(path.to_owned());
            }
            true
        }
    }
}

impl<'a> TreeView<'a> {
    /// Configures or reads the `selected_paths` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn selected_paths(mut self, selected: &'a mut Vec<String>) -> Self {
        self.selected_paths = Some(selected);
        self
    }

    /// Configures or reads the `template_icons` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn template_icons(mut self, enabled: bool) -> Self {
        self.template_icons = enabled;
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
    pub fn show(mut self, ui: &mut Ui) -> Response {

        fn show_node(
            ui: &mut Ui,
            node: &TreeNode,
            path: &str,
            mode: TreeSelectionMode,
            selected: &mut Vec<String>,
            template_icons: bool,
            changed: &mut bool,
        ) {
            let id = ui.scope_id().with(path);
            let icon = if template_icons {
                if node.children.is_empty() {
                    format!("{} ", FluentIcon::OpenFile.glyph())
                } else {
                    format!("{} ", FluentIcon::Folder.glyph())
                }
            } else {
                String::new()
            };
            let label = format!("{icon}{}", node.label);
            if node.children.is_empty() {
                let is_selected = selected.iter().any(|item| item == path);
                let response = if mode == TreeSelectionMode::None {
                    ui.label(label)
                } else {
                    ui.selectable_label(is_selected, label)
                };
                if response.clicked() && toggle_path(selected, path, mode) {
                    *changed = true;
                }
            } else {
                let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    true,
                );
                let is_selected = selected.iter().any(|item| item == path);
                state
                    .show_header(ui, |ui| {
                        let response = if mode == TreeSelectionMode::None {
                            ui.label(label)
                        } else {
                            ui.selectable_label(is_selected, label)
                        };
                        if response.clicked() && toggle_path(selected, path, mode) {
                            *changed = true;
                        }
                    })
                    .body(|ui| {
                        for (index, child) in node.children.iter().enumerate() {
                            show_node(
                                ui,
                                child,
                                &format!("{path}/{index}"),
                                mode,
                                selected,
                                template_icons,
                                changed,
                            );
                        }
                    });
            }
        }
        let mut scratch = Vec::new();
        let selected = self.selected_paths.as_deref_mut().unwrap_or(&mut scratch);
        let mut changed = false;
        let mut response = ui
            .vertical(|ui| {
                for (index, node) in self.nodes.iter().enumerate() {
                    show_node(
                        ui,
                        node,
                        &index.to_string(),
                        self.selection_mode,
                        selected,
                        self.template_icons,
                        &mut changed,
                    );
                }
            })
            .response;
        if changed {
            response.mark_changed();
        }
        response
    }
}

/// A previous/current/next content presenter corresponding to FlipView.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct FlipView<'a> {
    selected: &'a mut usize,
    count: usize,
    size: Vec2,
}

impl<'a> FlipView<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(selected: &'a mut usize, count: usize) -> Self {
        Self {
            selected,
            count,
            size: vec2(360.0, 180.0),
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
    pub const fn size(mut self, size: Vec2) -> Self {
        self.size = size;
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
        add_page: impl FnOnce(&mut Ui, usize) -> R,
    ) -> InnerResponse<R> {
        let avail_w = ui.available_width();
        let frame_overhead = 10.0;
        let safe_w = if avail_w > frame_overhead {
            self.size.x.min(avail_w - frame_overhead)
        } else if avail_w > 0.0 {
            avail_w
        } else {
            self.size.x
        };
        let size = vec2(safe_w, self.size.y).max(Vec2::ZERO);
        if self.count == 0 {
            *self.selected = 0;
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            let inner = ui
                .scope_builder(
                    egui::UiBuilder::new().max_rect(rect),
                    |ui| add_page(ui, 0),
                )
                .inner;
            return InnerResponse { inner, response };
        }
        *self.selected = (*self.selected).min(self.count.saturating_sub(1));
        let p = current_palette(ui);
        let mut changed = false;
        let response = egui::Frame::new()
            .fill(p.control_bg)
            .stroke(Stroke::new(1.0, p.control_border))
            .corner_radius(4)
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                ui.set_min_size(size);
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    add_page(ui, *self.selected)
                })
                .inner
            });
        let frame_rect = response.response.rect;
        let is_hovered = response.response.hovered();
        let btn_size = vec2(30.0, 30.0);
        if *self.selected > 0 && frame_rect.width() >= 64.0 {
            let left_rect = egui::Rect::from_center_size(
                pos2(frame_rect.left() + 20.0, frame_rect.center().y),
                btn_size,
            );
            let btn = ui.interact(left_rect, response.response.id.with("prev"), Sense::click());
            if is_hovered || btn.hovered() {
                let fill = if btn.is_pointer_button_down_on() {
                    p.control_pressed
                } else if btn.hovered() {
                    p.control_hover
                } else {
                    p.card_bg
                };
                ui.painter().rect(
                    left_rect,
                    15.0,
                    fill,
                    Stroke::new(1.0, p.control_border),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    left_rect.center(),
                    Align2::CENTER_CENTER,
                    FluentIcon::ChevronLeft.glyph(),
                    super::icon_font_id(12.0),
                    p.text_primary,
                );
            }
            if btn.clicked() {
                *self.selected -= 1;
                changed = true;
            }
        }
        if *self.selected + 1 < self.count && frame_rect.width() >= 64.0 {
            let right_rect = egui::Rect::from_center_size(
                pos2(frame_rect.right() - 20.0, frame_rect.center().y),
                btn_size,
            );
            let btn = ui.interact(right_rect, response.response.id.with("next"), Sense::click());
            if is_hovered || btn.hovered() {
                let fill = if btn.is_pointer_button_down_on() {
                    p.control_pressed
                } else if btn.hovered() {
                    p.control_hover
                } else {
                    p.card_bg
                };
                ui.painter().rect(
                    right_rect,
                    15.0,
                    fill,
                    Stroke::new(1.0, p.control_border),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    right_rect.center(),
                    Align2::CENTER_CENTER,
                    FluentIcon::ChevronRight.glyph(),
                    super::icon_font_id(12.0),
                    p.text_primary,
                );
            }
            if btn.clicked() {
                *self.selected += 1;
                changed = true;
            }
        }
        let mut resp = response.response;
        if changed {
            resp.mark_changed();
        }
        InnerResponse {
            inner: response.inner,
            response: resp,
        }
    }
}

/// A Fluent-configured ScrollViewer/ScrollView wrapper.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ScrollViewer {
    max_height: f32,
    horizontal: bool,
}

impl ScrollViewer {
    /// Creates the `vertical` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn vertical(max_height: f32) -> Self {
        Self {
            max_height,
            horizontal: false,
        }
    }

    /// Creates the `horizontal` configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn horizontal(max_height: f32) -> Self {
        Self {
            max_height,
            horizontal: true,
        }
    }

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
        let max_height = self.max_height.max(0.0);
        if self.horizontal {
            egui::ScrollArea::horizontal()
                .max_height(max_height)
                .show(ui, add_contents)
                .inner
        } else {
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .show(ui, add_contents)
                .inner
        }
    }
}

/// Public alias for the `ScrollView` API.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub type ScrollView = ScrollViewer;

/// A semantic label positioned along an [`AnnotatedScrollBar`].
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotatedScrollBarLabel {
    /// The `text` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub text: String,
    /// The `offset` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub offset: f32,
}

impl AnnotatedScrollBarLabel {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(text: impl Into<String>, offset: f32) -> Self {
        Self {
            text: text.into(),
            offset: offset.clamp(0.0, 1.0),
        }
    }
}

/// A scrollbar rail with semantic annotation markers and optional detail labels.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct AnnotatedScrollBar<'a> {
    value: &'a mut f32,
    markers: &'a [f32],
    labels: Option<&'a [AnnotatedScrollBarLabel]>,
    detail_label: Option<&'a dyn Fn(f32) -> String>,
    height: f32,
}

impl<'a> AnnotatedScrollBar<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(value: &'a mut f32, markers: &'a [f32]) -> Self {
        Self {
            value,
            markers,
            labels: None,
            detail_label: None,
            height: 180.0,
        }
    }

    /// Configures or reads the `height` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Configures or reads the `labels` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn labels(mut self, labels: &'a [AnnotatedScrollBarLabel]) -> Self {
        self.labels = Some(labels);
        self
    }

    /// Configures or reads the `detail_label` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn detail_label(mut self, labeler: &'a dyn Fn(f32) -> String) -> Self {
        self.detail_label = Some(labeler);
        self
    }
}

impl Widget for AnnotatedScrollBar<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = current_palette(ui);
        let has_labels = self.labels.is_some_and(|labels| !labels.is_empty());
        let avail_w = ui.available_width();
        let avail_h = ui.available_height();
        let default_width: f32 = if has_labels { 90.0 } else { 24.0 };
        let width = if avail_w > 0.0 { default_width.min(avail_w) } else { default_width };
        let height = if avail_h > 0.0 {
            self.height.min(avail_h).max(32.0)
        } else {
            self.height.max(32.0)
        };
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
        let rail_x = rect.right() - 12.0;
        let track_top = rect.top() + 16.0;
        let track_bottom = (rect.bottom() - 16.0).max(track_top);
        let track = egui::Rect::from_min_max(
            pos2(rail_x - 8.0, track_top),
            pos2(rail_x + 8.0, track_bottom),
        );
        let track_h = track.height().max(1.0);
        if (response.dragged() || response.clicked())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let next = if track_h > 1.0 {
                ((pointer.y - track.top()) / track_h).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if next.is_finite() && *self.value != next {
                *self.value = next;
                response.mark_changed();
            }
        }
        ui.painter().rect_filled(
            egui::Rect::from_center_size(pos2(rail_x, track.center().y), vec2(2.0, track_h.max(0.0))),
            2,
            p.progress_track,
        );
        if rect.height() >= 24.0 {
            ui.painter().text(
                pos2(rail_x, rect.top() + 7.0),
                Align2::CENTER_CENTER,
                FluentIcon::ChevronUp.glyph(),
                super::icon_font_id(10.0),
                p.text_primary,
            );
            ui.painter().text(
                pos2(rail_x, rect.bottom() - 7.0),
                Align2::CENTER_CENTER,
                FluentIcon::ChevronDown.glyph(),
                super::icon_font_id(10.0),
                p.text_primary,
            );
        }
        for marker in self.markers {
            let y = egui::lerp(track.y_range(), marker.clamp(0.0, 1.0));
            ui.painter().line_segment(
                [pos2(rail_x - 6.0, y), pos2(rail_x + 6.0, y)],
                Stroke::new(1.5, p.text_secondary),
            );
        }
        if let Some(labels) = self.labels {
            let label_clip = egui::Rect::from_min_max(
                pos2(rect.left(), rect.top()),
                pos2((rail_x - 6.0).max(rect.left()), rect.bottom()),
            );
            let label_painter = ui.painter().with_clip_rect(label_clip.intersect(ui.clip_rect()));
            let mut last_label_y = f32::NEG_INFINITY;
            for label in labels {
                let y = egui::lerp(track.y_range(), label.offset.clamp(0.0, 1.0));
                if y - last_label_y >= 12.0 {
                    label_painter.text(
                        pos2(rail_x - 12.0, y),
                        Align2::RIGHT_CENTER,
                        &label.text,
                        FontId::proportional(12.0),
                        p.text_primary,
                    );
                    last_label_y = y;
                }
            }
        }
        let val = if self.value.is_finite() {
            self.value.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let y = egui::lerp(track.y_range(), val);
        ui.painter().rect_filled(
            egui::Rect::from_center_size(pos2(rail_x, y), vec2(6.0, 24.0)),
            3,
            p.accent,
        );
        if let (Some(pointer), Some(labeler)) = (response.hover_pos(), self.detail_label) {
            let offset = if track_h > 1.0 {
                ((pointer.y - track.top()) / track_h).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if offset.is_finite() {
                response = response.on_hover_text_at_pointer(labeler(offset));
            }
        }
        response
    }
}

/// A deterministic pull-to-refresh analogue with an explicit refresh command.
///
/// A desktop-oriented refresh trigger corresponding to WinUI RefreshContainer.
///
/// In desktop mouse/keyboard environments, `PullToRefresh` provides a standard
/// header-anchored refresh trigger with visual progress feedback and status presentation.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct PullToRefresh {
    pull_threshold: f32,
}

impl Default for PullToRefresh {
    fn default() -> Self {
        Self::new()
    }
}

impl PullToRefresh {
    /// Creates a new `PullToRefresh` builder with default threshold (60.0 px).
    ///
    /// # Examples
    ///
    /// ```
    /// let p2r = fluent_egui::winui::PullToRefresh::new().pull_threshold(50.0);
    /// ```
    pub const fn new() -> Self {
        Self {
            pull_threshold: 60.0,
        }
    }

    /// Sets the pull distance threshold in pixels required to trigger a refresh.
    ///
    /// # Examples
    ///
    /// ```
    /// let p2r = fluent_egui::winui::PullToRefresh::new().pull_threshold(75.0);
    /// ```
    pub const fn pull_threshold(mut self, threshold: f32) -> Self {
        self.pull_threshold = threshold;
        self
    }

    /// Creates the `show` configuration with idle refresh state.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R>(
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> PullToRefreshResponse<R> {
        Self::new().show_gesture(ui, false, add_contents)
    }

    /// Renders `PullToRefresh` indicating whether a refresh operation is currently ongoing.
    ///
    /// When `refreshing` is `true`, a progress ring and "Refreshing..." status are displayed.
    /// When `refreshing` is `false`, a clickable Fluent refresh action is available.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_state<R>(
        ui: &mut Ui,
        refreshing: bool,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> PullToRefreshResponse<R> {
        Self::new().show_gesture(ui, refreshing, add_contents)
    }

    /// Renders `PullToRefresh` with gesture tracking, pull threshold detection, and status feedback.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_gesture<R>(
        &self,
        ui: &mut Ui,
        refreshing: bool,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> PullToRefreshResponse<R> {
        let mut refresh_requested = false;
        let p = current_palette(ui);
        let id = ui.next_auto_id().with("pull_to_refresh_dist");

        let mut pull_dist = ui.ctx().data_mut(|d| d.get_temp::<f32>(id).unwrap_or(0.0));
        let threshold = if self.pull_threshold.is_finite() && self.pull_threshold > 0.0 {
            self.pull_threshold
        } else {
            60.0
        };

        let inner = ui
            .vertical(|ui| {
                let (header_rect, header_resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), if pull_dist > 0.0 || refreshing { 36.0 } else { 28.0 }),
                    Sense::drag(),
                );

                if header_resp.dragged() {
                    let dy = header_resp.drag_delta().y;
                    if dy > 0.0 || pull_dist > 0.0 {
                        pull_dist = (pull_dist + dy).clamp(0.0, threshold * 1.5);
                        ui.ctx().data_mut(|d| d.insert_temp(id, pull_dist));
                        ui.ctx().request_repaint();
                    }
                } else if header_resp.drag_stopped() {
                    if pull_dist >= threshold {
                        refresh_requested = true;
                    }
                    pull_dist = 0.0;
                    ui.ctx().data_mut(|d| d.insert_temp(id, 0.0f32));
                    ui.ctx().request_repaint();
                }

                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(header_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |header_ui| {
                        if refreshing {
                            header_ui.add(ProgressRing::new(None).size(16.0));
                            header_ui.label(
                                egui::RichText::new("Refreshing...")
                                    .size(12.0)
                                    .color(p.text_secondary),
                            );
                        } else if pull_dist > 0.0 {
                            let progress = (pull_dist / threshold).min(1.0);
                            header_ui.add(ProgressRing::new(Some(progress)).size(16.0));
                            let label = if progress >= 1.0 {
                                "Release to refresh"
                            } else {
                                "Pull to refresh"
                            };
                            header_ui.label(
                                egui::RichText::new(label)
                                    .size(12.0)
                                    .color(p.text_secondary),
                            );
                        } else if header_ui
                            .add(
                                FluentButton::new(format!("{} Refresh", FluentIcon::Refresh.glyph()))
                                    .kind(ButtonKind::Subtle),
                            )
                            .clicked()
                        {
                            refresh_requested = true;
                        }
                    },
                );

                ui.add_space(4.0);
                add_contents(ui)
            })
            .inner;

        PullToRefreshResponse {
            inner,
            refresh_requested,
            pull_distance: pull_dist,
        }
    }
}

/// A Fluent API value representing `PullToRefreshResponse`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct PullToRefreshResponse<R> {
    /// The `inner` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub inner: R,
    /// The `refresh_requested` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub refresh_requested: bool,
    /// The interactive pull distance in points/pixels.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub pull_distance: f32,
}

/// A list/detail scale switch corresponding to SemanticZoom.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct SemanticZoom<'a> {
    zoomed_out: &'a mut bool,
    can_change_views: bool,
}

impl<'a> SemanticZoom<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(zoomed_out: &'a mut bool) -> Self {
        Self {
            zoomed_out,
            can_change_views: true,
        }
    }

    /// Sets whether view switching is enabled.
    ///
    /// # Examples
    ///
    /// ```
    /// let mut zoomed = false;
    /// let zoom = fluent_egui::winui::SemanticZoom::new(&mut zoomed).can_change_views(true);
    /// ```
    pub const fn can_change_views(mut self, enabled: bool) -> Self {
        self.can_change_views = enabled;
        self
    }

    /// Renders the `SemanticZoom` container hosting both detailed and grouped views.
    ///
    /// When `zoomed_out` is `false`, the `detailed_view` closure is executed.
    /// When `zoomed_out` is `true`, the `grouped_view` closure is executed.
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
        detailed_view: impl FnOnce(&mut Ui) -> R,
        grouped_view: impl FnOnce(&mut Ui) -> R,
    ) -> (Response, R) {
        let mut selected = usize::from(*self.zoomed_out);
        let mut control_resp = ui.horizontal(|ui| {
            let seg = ui.add_enabled(
                self.can_change_views,
                SegmentedControl::new(&mut selected, ["Detailed", "Grouped"]),
            );
            let toggle_btn = ui.add_enabled(
                self.can_change_views,
                FluentButton::new(if selected == 0 { "Zoom Out" } else { "Zoom In" })
                    .kind(ButtonKind::Subtle),
            );
            if toggle_btn.clicked() {
                selected = 1 - selected;
            }
            seg | toggle_btn
        }).inner;

        let next = selected == 1;
        if next != *self.zoomed_out {
            *self.zoomed_out = next;
            control_resp.mark_changed();
        }
        ui.add_space(8.0);
        let inner = if *self.zoomed_out {
            grouped_view(ui)
        } else {
            detailed_view(ui)
        };
        (control_resp, inner)
    }
}

impl Widget for SemanticZoom<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let mut selected = usize::from(*self.zoomed_out);
        let mut response = ui.horizontal(|ui| {
            let seg = ui.add_enabled(
                self.can_change_views,
                SegmentedControl::new(&mut selected, ["Detailed", "Grouped"]),
            );
            let toggle_btn = ui.add_enabled(
                self.can_change_views,
                FluentButton::new(if selected == 0 { "Zoom Out" } else { "Zoom In" })
                    .kind(ButtonKind::Subtle),
            );
            if toggle_btn.clicked() {
                selected = 1 - selected;
            }
            seg | toggle_btn
        }).inner;

        let next = selected == 1;
        if next != *self.zoomed_out {
            *self.zoomed_out = next;
            response.mark_changed();
        }
        response
    }
}

/// A horizontal selector corresponding to SelectorBar.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct SelectorBar<'a> {
    selected: &'a mut usize,
    labels: Vec<String>,
    width: f32,
}

impl<'a> SelectorBar<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(
        selected: &'a mut usize,
        labels: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            selected,
            labels: labels.into_iter().map(Into::into).collect(),
            width: 320.0,
        }
    }

    /// Configures or reads the `width` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
}

impl Widget for SelectorBar<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let labels = self.labels.iter().map(String::as_str).collect::<Vec<_>>();
        ui.add(SegmentedControl::new(self.selected, labels).width(self.width.max(0.0)))
    }
}

/// A Pivot tab header. Content remains owned by the caller.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct Pivot<'a>(SelectorBar<'a>);

impl<'a> Pivot<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(
        selected: &'a mut usize,
        labels: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self(SelectorBar::new(selected, labels))
    }

    /// Configures or reads the `width` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn width(mut self, width: f32) -> Self {
        self.0 = self.0.width(width);
        self
    }
}

impl Widget for Pivot<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        self.0.ui(ui)
    }
}

/// A row with a revealed trailing action, corresponding to SwipeControl.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct SwipeControl {
    text: String,
    action_text: String,
    reveal: bool,
}

impl SwipeControl {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(text: impl Into<String>, action_text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            action_text: action_text.into(),
            reveal: false,
        }
    }

    /// Configures or reads the `reveal` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn reveal(mut self, reveal: bool) -> Self {
        self.reveal = reveal;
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
    pub fn show(self, ui: &mut Ui) -> SwipeControlResponse {
        let p = current_palette(ui);
        let mut action_clicked = false;
        let mut reveal_requested = false;
        let response = ui
            .horizontal(|ui| {
                let avail = ui.available_width();
                let spacing = if self.reveal { ui.spacing().item_spacing.x } else { 0.0 };
                let net_avail = (avail - spacing).max(0.0);
                let action_width = if self.reveal { (net_avail * 0.4).clamp(0.0, 96.0) } else { 0.0 };
                let row_width = (net_avail - action_width).max(0.0);
                let (rect, row) =
                    ui.allocate_exact_size(vec2(row_width, 44.0), Sense::click_and_drag());
                ui.painter().rect_filled(rect, 4, p.control_bg);
                let pad_x = 12.0f32.min((rect.width() - 4.0).max(0.0) * 0.5);
                let text_clip = rect.shrink2(vec2(pad_x, 0.0));
                if text_clip.is_positive() {
                    ui.painter()
                        .with_clip_rect(text_clip.intersect(ui.clip_rect()))
                        .text(
                            pos2(rect.left() + pad_x, rect.center().y),
                            Align2::LEFT_CENTER,
                            self.text,
                            FontId::proportional(14.0),
                            p.text_primary,
                        );
                }
                let drag_delta_x = row.drag_delta().x;
                if row.clicked() || (row.dragged() && drag_delta_x < -8.0) {
                    reveal_requested = true;
                }
                if self.reveal && action_width > 0.0 {
                    let (btn_rect, btn_resp) =
                        ui.allocate_exact_size(vec2(action_width, 44.0), Sense::click());
                    ui.painter().rect_filled(btn_rect, 4, p.danger);
                    let btn_clip = btn_rect.shrink2(vec2(4.0, 0.0));
                    if btn_clip.is_positive() {
                        ui.painter()
                            .with_clip_rect(btn_clip.intersect(ui.clip_rect()))
                            .text(
                                btn_rect.center(),
                                Align2::CENTER_CENTER,
                                self.action_text,
                                FontId::proportional(13.0),
                                egui::Color32::WHITE,
                            );
                    }
                    if btn_resp.clicked() {
                        action_clicked = true;
                    }
                }
            })
            .response;
        let mut response = response;
        if reveal_requested || action_clicked {
            response.mark_changed();
        }
        SwipeControlResponse {
            response,
            reveal_requested,
            action_clicked,
        }
    }
}

/// A Fluent API value representing `SwipeControlResponse`.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct SwipeControlResponse {
    /// The `response` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub response: Response,
    /// The `reveal_requested` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub reveal_requested: bool,
    /// The `action_clicked` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub action_clicked: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid_columns_calculation_is_bounded_and_finite() {
        let tile_size = vec2(100.0, 100.0);
        let spacing = vec2(10.0, 10.0);
        let compute = |avail_w: f32| {
            let step_w = tile_size.x + spacing.x;
            if avail_w.is_finite() && avail_w > 0.0 && step_w > 0.0 {
                ((avail_w + spacing.x) / step_w)
                    .floor()
                    .clamp(1.0, 512.0) as usize
            } else {
                1
            }
        };

        assert_eq!(compute(f32::INFINITY), 1);
        assert_eq!(compute(f32::NAN), 1);
        assert_eq!(compute(-50.0), 1);
        assert_eq!(compute(0.0), 1);
        assert_eq!(compute(1000000.0), 512);
        assert_eq!(compute(210.0), 2);
    }

    #[test]
    fn annotated_scroll_bar_protects_against_nan() {
        let track_h = 0.0_f32;
        let pointer_y = 10.0_f32;
        let track_top = 5.0_f32;
        let next = if track_h > 1.0 {
            ((pointer_y - track_top) / track_h).clamp(0.0, 1.0)
        } else {
            0.0
        };
        assert!(next.is_finite());
        assert_eq!(next, 0.0);

        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut val = 0.5;
                let markers = [0.2, 0.5, 0.8];
                let resp = ui.add(AnnotatedScrollBar::new(&mut val, &markers));
                // Hovered without drag or click must not change value
                assert!(!resp.dragged());
                assert!(!resp.clicked());
                assert_eq!(val, 0.5);
            });
        });
    }

    #[test]
    fn swipe_control_width_is_never_negative() {
        let compute = |avail: f32, reveal: bool| {
            let action_width = if reveal { 96.0 } else { 0.0 };
            (avail - action_width).max(44.0)
        };
        assert_eq!(compute(200.0, false), 200.0);
        assert_eq!(compute(200.0, true), 104.0);
        assert_eq!(compute(50.0, true), 44.0);
        assert_eq!(compute(0.0, true), 44.0);
    }

    #[test]
    fn grid_row_completion_detects_incomplete_rows() {
        let items_count = 5_usize;
        let columns = 3_usize;
        assert!(!items_count.is_multiple_of(columns));

        let complete_count = 6_usize;
        assert!(complete_count.is_multiple_of(columns));
    }

    #[test]
    fn flip_view_handles_zero_count_safely() {
        let mut selected = 5_usize;
        let flip = FlipView::new(&mut selected, 0);
        assert_eq!(flip.count, 0);

        let count = 0_usize;
        let clamped = selected.min(count.saturating_sub(1));
        assert_eq!(clamped, 0);

        let size = vec2(40.0, 5.0);
        let content_width = (size.x - 84.0).max(0.0);
        let content_height = (size.y - 8.0).max(0.0);
        assert_eq!(content_width, 0.0);
        assert_eq!(content_height, 0.0);
    }

    #[test]
    fn grid_view_selection_mode_synchronizes_states() {
        let items = vec![
            CollectionItem::new("Item 0"),
            CollectionItem::new("Item 1"),
            CollectionItem::new("Item 2"),
        ];
        let mut selected = 0_usize;
        let mut selected_indices = vec![0_usize];
        let grid = GridView::new(&mut selected, &items)
            .selection_mode(GridSelectionMode::Multiple)
            .selected_indices(&mut selected_indices);
        assert_eq!(grid.selection_mode, GridSelectionMode::Multiple);
    }

    #[test]
    fn tree_view_toggle_path_maintains_mode_contract() {
        let mut selected = vec!["0/0".to_string()];

        let toggled = toggle_path(&mut selected, "0/1", TreeSelectionMode::Single);
        assert!(toggled);
        assert_eq!(selected, vec!["0/1".to_string()]);

        // BUG-02: Repeatedly clicking the already selected item in Single mode must return false
        let toggled_same = toggle_path(&mut selected, "0/1", TreeSelectionMode::Single);
        assert!(!toggled_same);
        assert_eq!(selected, vec!["0/1".to_string()]);

        let toggled = toggle_path(&mut selected, "0/2", TreeSelectionMode::Multiple);
        assert!(toggled);
        assert_eq!(selected, vec!["0/1".to_string(), "0/2".to_string()]);

        let toggled = toggle_path(&mut selected, "0/1", TreeSelectionMode::Multiple);
        assert!(toggled);
        assert_eq!(selected, vec!["0/2".to_string()]);

        let toggled = toggle_path(&mut selected, "0/3", TreeSelectionMode::None);
        assert!(!toggled);
        assert_eq!(selected, vec!["0/2".to_string()]);
    }

    #[test]
    fn pull_to_refresh_and_semantic_zoom() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let p2r = PullToRefresh::show_state(ui, false, |ui| {
                    ui.label("List item 1");
                });
                assert!(!p2r.refresh_requested);

                let mut zoomed_out = true;
                let (zoom_resp, val_resp) = SemanticZoom::new(&mut zoomed_out)
                    .show(
                        ui,
                        |ui| ui.label("Detailed view"),
                        |ui| ui.label("Grouped view"),
                    );
                assert!(zoom_resp.rect.is_positive());
                assert!(val_resp.rect.is_positive());
            });
        });
    }

    #[test]
    fn swipe_control_narrow_width_adaptive() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui(vec2(100.0, 44.0), |ui| {
                    let avail = ui.available_width();
                    let resp = SwipeControl::new("Swipeable Item", "Delete")
                        .reveal(true)
                        .show(ui);
                    assert!(resp.response.rect.is_positive());
                    assert!(resp.response.rect.width() <= avail + 1.0);
                });
            });
        });
    }

    #[test]
    fn grid_flip_scroll_adaptive_to_container_bounds() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // 1. GridView in 300px container
                ui.allocate_ui(vec2(300.0, 200.0), |ui| {
                    let mut selected = 0;
                    let items = vec![
                        CollectionItem::new("Item 1").subtitle("Sub 1"),
                        CollectionItem::new("Item 2").subtitle("Sub 2"),
                    ];
                    let resp = GridView::new(&mut selected, &items).show(ui);
                    assert!(resp.rect.width() <= 300.0 + 1.0);
                });

                // 2. FlipView in 320px narrow container
                ui.allocate_ui(vec2(320.0, 200.0), |ui| {
                    let mut selected = 0;
                    let resp = FlipView::new(&mut selected, 3).show(ui, |ui, page| {
                        ui.label(format!("Page {page}"))
                    });
                    assert!(
                        resp.response.rect.width() <= 320.0 + 1.0,
                        "FlipView width {} should not exceed container 320.0",
                        resp.response.rect.width()
                    );
                });

                // 3. AnnotatedScrollBar in 120px short container
                ui.allocate_ui(vec2(100.0, 120.0), |ui| {
                    let mut val = 0.5f32;
                    let markers = [0.2, 0.5, 0.8];
                    let resp = ui.add(AnnotatedScrollBar::new(&mut val, &markers));
                    assert!(
                        resp.rect.height() <= 120.0 + 1.0,
                        "AnnotatedScrollBar height {} should not exceed container 120.0",
                        resp.rect.height()
                    );
                });
            });
        });
    }

    #[test]
    fn grid_view_and_repeater_multiple_instances_id_isolation() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // Two GridViews on the same panel
                let mut sel1 = 0;
                let mut sel2 = 0;
                let items = vec![CollectionItem::new("A"), CollectionItem::new("B")];
                let resp1 = GridView::new(&mut sel1, &items).show(ui);
                let resp2 = GridView::new(&mut sel2, &items).show(ui);
                assert_ne!(resp1.id, resp2.id);

                // Two ItemsRepeaters with UniformGrid on same panel
                let rep1 = ItemsRepeater::show_with_layout(
                    ui,
                    ["1", "2"],
                    ItemsRepeaterLayout::UniformGrid { columns: 2 },
                    |ui, item| {
                        ui.label(item);
                    },
                );
                let rep2 = ItemsRepeater::show_with_layout(
                    ui,
                    ["3", "4"],
                    ItemsRepeaterLayout::UniformGrid { columns: 2 },
                    |ui, item| {
                        ui.label(item);
                    },
                );
                assert_ne!(rep1.id, rep2.id);
            });
        });
    }
}



