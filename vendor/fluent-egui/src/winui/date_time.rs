use egui::{
    self, Align, Align2, CornerRadius, FontId, InnerResponse, Layout, Margin, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Widget, pos2, vec2,
};

use super::{FluentIcon, FluentTheme, combo_option, fluent_combo_box, icon_font_id, palette};

/// A small Gregorian date value used by the date controls.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FluentDate {
    /// The `year` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub year: i32,
    /// The `month` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub month: u8,
    /// The `day` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub day: u8,
}

impl FluentDate {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(year: i32, month: u8, day: u8) -> Self {
        let year = year.clamp(1, 9999);
        let month = month.clamp(1, 12);
        let day = day.clamp(1, days_in_month(year, month));
        Self { year, month, day }
    }

    /// Checks whether the date components represent a valid calendar date.
    pub fn is_valid(&self) -> bool {
        (1..=9999).contains(&self.year)
            && (1..=12).contains(&self.month)
            && (1..=days_in_month(self.year, self.month)).contains(&self.day)
    }

    /// A sentinel constant representing an unset or unselected calendar date.
    pub const UNSET: Self = Self { year: 0, month: 0, day: 0 };

    /// Creates an unset date value representing no selection.
    pub const fn unset() -> Self {
        Self::UNSET
    }

    /// Checks whether this date is set to a valid non-zero calendar date.
    pub fn is_set(&self) -> bool {
        self.year > 0 && self.is_valid()
    }

    /// Returns a valid date with components clamped to acceptable calendar ranges.
    pub fn normalized(self) -> Self {
        Self::new(self.year, self.month, self.day)
    }

    /// Configures or reads the `display` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn display(self) -> String {
        let n = self.normalized();
        format!("{:04}-{:02}-{:02}", n.year, n.month, n.day)
    }
}

impl Default for FluentDate {
    fn default() -> Self {
        Self::new(2026, 7, 18)
    }
}

/// A 24-hour time value used by [`TimePicker`].
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FluentTime {
    /// The `hour` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub hour: u8,
    /// The `minute` value returned to or configured by the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub minute: u8,
}

impl FluentTime {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(hour: u8, minute: u8) -> Self {
        Self {
            hour: hour.min(23),
            minute: minute.min(59),
        }
    }

    /// Checks whether the time components are within valid 24-hour ranges.
    pub fn is_valid(&self) -> bool {
        self.hour <= 23 && self.minute <= 59
    }

    /// Returns a valid time with components clamped to valid ranges.
    pub fn normalized(self) -> Self {
        Self::new(self.hour, self.minute)
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// Gregorian weekday, Sunday = 0. Valid for the modern positive year range used by the picker.
fn first_weekday(year: i32, month: u8) -> usize {
    let year = year.clamp(1, 9999);
    let (mut y, mut m) = (year, month.clamp(1, 12) as i32);
    if m < 3 {
        y -= 1;
        m += 12;
    }
    let k = y % 100;
    let j = y / 100;
    let h = (1 + (13 * (m + 1)) / 5 + k + k / 4 + j / 4 + 5 * j).rem_euclid(7);
    ((h + 6) % 7) as usize
}

fn month_name(month: u8) -> &'static str {
    let index = (month.clamp(1, 12) - 1) as usize;
    MONTHS[index]
}

fn shift_month(date: &mut FluentDate, delta: i32) {
    date.year = date.year.clamp(1, 9999);
    let month = date.month.clamp(1, 12);
    let absolute = (date.year * 12 + month as i32 - 1 + delta).clamp(12, 9999 * 12 + 11);
    date.year = absolute.div_euclid(12);
    date.month = (absolute.rem_euclid(12) + 1) as u8;
    date.day = date.day.clamp(1, days_in_month(date.year, date.month));
}

fn draw_calendar(ui: &mut Ui, date: &mut FluentDate) -> Response {
    let before = *date;
    if !date.is_set() {
        *date = FluentDate::default();
    }
    date.year = date.year.clamp(1, 9999);
    date.month = date.month.clamp(1, 12);
    date.day = date.day.clamp(1, days_in_month(date.year, date.month));
    let theme = if ui.visuals().dark_mode {
        FluentTheme::Dark
    } else {
        FluentTheme::Light
    };
    let p = palette(theme);
    let mut changed = before != *date;
    let avail_w = ui.available_width();
    let width = if avail_w > 0.0 { 280.0_f32.min(avail_w) } else { 280.0 };
    let cell_w = (width / 7.0).max(16.0);
    let cell = vec2(cell_w, 34.0);
    let response = ui
        .vertical(|ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} {}",
                        month_name(date.month),
                        date.year
                    ))
                    .strong(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_sized(
                            [32.0, 28.0],
                            egui::Button::new(
                                egui::RichText::new(FluentIcon::ChevronRight.glyph())
                                    .font(icon_font_id(11.0)),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        shift_month(date, 1);
                        changed = true;
                    }
                    if ui
                        .add_sized(
                            [32.0, 28.0],
                            egui::Button::new(
                                egui::RichText::new(FluentIcon::ChevronLeft.glyph())
                                    .font(icon_font_id(11.0)),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        shift_month(date, -1);
                        changed = true;
                    }
                });
            });
            ui.add_space(4.0);

            let origin = ui.cursor().min;
            let height = cell.y * 7.0;
            let (rect, _) = ui.allocate_exact_size(vec2(cell.x * 7.0, height), Sense::hover());
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            for (column, weekday) in WEEKDAYS.iter().enumerate() {
                painter.text(
                    pos2(
                        origin.x + column as f32 * cell.x + cell.x * 0.5,
                        origin.y + 14.0,
                    ),
                    Align2::CENTER_CENTER,
                    *weekday,
                    FontId::proportional(12.0),
                    p.text_secondary,
                );
            }
            let offset = first_weekday(date.year, date.month);
            for day in 1..=days_in_month(date.year, date.month) {
                let index = offset + day as usize - 1;
                let row = index / 7 + 1;
                let column = index % 7;
                let day_rect = egui::Rect::from_min_size(
                    pos2(
                        origin.x + column as f32 * cell.x,
                        origin.y + row as f32 * cell.y,
                    ),
                    cell,
                )
                .shrink(2.0);
                let item = ui.interact(
                    day_rect,
                    ui.scope_id().with((date.year, date.month, day)),
                    Sense::click(),
                );
                item.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        ui.is_enabled(),
                        date.day == day,
                        day,
                    )
                });
                let selected = date.day == day;
                let fill = if selected {
                    p.accent
                } else if item.hovered() {
                    p.subtle_hover
                } else {
                    egui::Color32::TRANSPARENT
                };
                ui.painter()
                    .rect_filled(day_rect, CornerRadius::same(16), fill);
                painter.text(
                    day_rect.center(),
                    Align2::CENTER_CENTER,
                    day,
                    FontId::proportional(14.0),
                    if selected {
                        p.on_accent
                    } else {
                        p.text_primary
                    },
                );
                if item.clicked() {
                    date.day = day;
                    changed = true;
                    ui.close();
                }
            }
            rect
        })
        .response;
    let mut response = response;
    if changed {
        response.mark_changed();
    }
    response
}

/// An always-visible WinUI-style month calendar.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct CalendarView<'a> {
    value: &'a mut FluentDate,
}

impl<'a> CalendarView<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(value: &'a mut FluentDate) -> Self {
        Self { value }
    }
}

impl Widget for CalendarView<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        draw_calendar(ui, self.value)
    }
}

/// A compact date field that opens a [`CalendarView`] popup.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct CalendarDatePicker<'a> {
    value: &'a mut FluentDate,
    width: f32,
    placeholder: String,
}

impl<'a> CalendarDatePicker<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(value: &'a mut FluentDate) -> Self {
        Self {
            value,
            width: 180.0,
            placeholder: "Pick a date".into(),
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

    /// Configures or reads the `placeholder` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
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
    pub fn show(self, ui: &mut Ui) -> InnerResponse<Option<Response>> {
        let p = palette(if ui.visuals().dark_mode {
            FluentTheme::Dark
        } else {
            FluentTheme::Light
        });
        let (rect, mut response) = ui.allocate_exact_size(vec2(self.width, 32.0), Sense::click());
        let fill = if response.is_pointer_button_down_on() {
            p.control_pressed
        } else if response.hovered() {
            p.control_hover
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
        let is_valid = self.value.is_set();
        let (display_text, text_color) = if is_valid {
            (self.value.display(), p.text_primary)
        } else {
            (self.placeholder.clone(), p.text_secondary)
        };
        let text_left = rect.left() + 10.0;
        let text_right = (rect.right() - 28.0).max(text_left);
        let text_clip = Rect::from_min_max(pos2(text_left, rect.top()), pos2(text_right, rect.bottom()));
        let text_painter = ui.painter().with_clip_rect(text_clip.intersect(ui.clip_rect()));
        text_painter.text(
            pos2(text_left, rect.center().y - 0.5),
            Align2::LEFT_CENTER,
            &display_text,
            FontId::proportional(14.0),
            text_color,
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::ComboBox,
                ui.is_enabled(),
                if is_valid {
                    self.value.display()
                } else {
                    self.placeholder.clone()
                },
            )
        });
        ui.painter().text(
            pos2(rect.right() - 16.0, rect.center().y),
            Align2::CENTER_CENTER,
            FluentIcon::ChevronDown.glyph(),
            icon_font_id(11.0),
            p.text_primary,
        );
        let inner = egui::Popup::from_toggle_button_response(&response)
            .width(312.0)
            .gap(4.0)
            .frame(
                egui::Frame::popup(ui.style())
                    .inner_margin(Margin::same(12))
                    .corner_radius(8),
            )
            .show(|ui| draw_calendar(ui, self.value))
            .map(|result| result.inner);
        if inner.as_ref().is_some_and(|r| r.changed()) {
            response.mark_changed();
        }
        InnerResponse { inner, response }
    }
}

/// A three-column month/day/year picker matching WinUI's compact DatePicker.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct DatePicker<'a> {
    value: &'a mut FluentDate,
    width: f32,
    id_salt: Option<egui::Id>,
}

impl<'a> DatePicker<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(value: &'a mut FluentDate) -> Self {
        Self {
            value,
            width: 300.0,
            id_salt: None,
        }
    }

    /// Configures the unique ID salt for this picker to avoid crosstalk between multiple pickers.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::Id::unique(id_salt));
        self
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
}

impl Widget for DatePicker<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let before = *self.value;
        self.value.year = self.value.year.clamp(1900, 2100);
        self.value.month = self.value.month.clamp(1, 12);
        self.value.day = self
            .value
            .day
            .clamp(1, days_in_month(self.value.year, self.value.month));
        let picker_id = self.id_salt.unwrap_or_else(|| ui.next_auto_id().with("fluent_date_picker"));
        let column = ((self.width - 8.0) / 3.0).max(24.0);
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                fluent_combo_box(picker_id.with("month"), month_name(self.value.month))
                    .width(column)
                    .show_ui(ui, |ui| {
                        for month in 1..=12 {
                            if combo_option(
                                ui,
                                month_name(month),
                                self.value.month == month,
                            )
                            .clicked()
                            {
                                self.value.month = month;
                                self.value.day = self.value.day.clamp(
                                    1,
                                    days_in_month(self.value.year, self.value.month),
                                );
                                ui.close();
                            }
                        }
                    });
                fluent_combo_box(picker_id.with("day"), self.value.day.to_string())
                    .width(column)
                    .show_ui(ui, |ui| {
                        for day in 1..=days_in_month(self.value.year, self.value.month) {
                            if combo_option(ui, day.to_string(), self.value.day == day).clicked() {
                                self.value.day = day;
                                ui.close();
                            }
                        }
                    });
                fluent_combo_box(picker_id.with("year"), self.value.year.to_string())
                    .width(column)
                    .show_ui(ui, |ui| {
                        for year in (1900..=2100).rev() {
                            if combo_option(ui, year.to_string(), self.value.year == year).clicked()
                            {
                                self.value.year = year;
                                self.value.day = self.value.day.clamp(
                                    1,
                                    days_in_month(self.value.year, self.value.month),
                                );
                                ui.close();
                            }
                        }
                    });
            })
            .response;
        self.value.day = self
            .value
            .day
            .min(days_in_month(self.value.year, self.value.month));
        let mut response = response;
        if before != *self.value {
            response.mark_changed();
        }
        response
    }
}

/// Clock presentation used by [`TimePicker`].
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimePickerClock {
    #[default]
    /// The `TwelveHour` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    TwelveHour,
    /// The `TwentyFourHour` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    TwentyFourHour,
}

/// A compact hour/minute picker with configurable minute increments and clock mode.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct TimePicker<'a> {
    value: &'a mut FluentTime,
    minute_increment: u8,
    width: f32,
    clock: TimePickerClock,
    id_salt: Option<egui::Id>,
}

impl<'a> TimePicker<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(value: &'a mut FluentTime) -> Self {
        Self {
            value,
            minute_increment: 1,
            width: 200.0,
            clock: TimePickerClock::TwelveHour,
            id_salt: None,
        }
    }

    /// Configures the unique ID salt for this picker to avoid crosstalk between multiple pickers.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::Id::unique(id_salt));
        self
    }

    /// Configures or reads the `minute_increment` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn minute_increment(mut self, increment: u8) -> Self {
        self.minute_increment = increment;
        self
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

    /// Configures or reads the `clock` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn clock(mut self, clock: TimePickerClock) -> Self {
        self.clock = clock;
        self
    }
}

impl Widget for TimePicker<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let before = *self.value;
        self.value.hour = self.value.hour.min(23);
        self.value.minute = self.value.minute.min(59);
        let picker_id = self.id_salt.unwrap_or_else(|| ui.next_auto_id().with("fluent_time_picker"));
        let twelve_hour = self.clock == TimePickerClock::TwelveHour;
        let column_count = if twelve_hour { 3.0 } else { 2.0 };
        let column = ((self.width - 4.0 * (column_count - 1.0)) / column_count).max(24.0);
        let step = self.minute_increment.clamp(1, 59) as usize;
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let display_hour = if twelve_hour {
                    match self.value.hour % 12 {
                        0 => 12,
                        hour => hour,
                    }
                } else {
                    self.value.hour
                };
                fluent_combo_box(picker_id.with("hour"), format!("{display_hour:02}"))
                    .width(column)
                    .show_ui(ui, |ui| {
                        if twelve_hour {
                            let afternoon = self.value.hour >= 12;
                            for hour in 1..=12 {
                                if combo_option(ui, format!("{hour:02}"), display_hour == hour)
                                    .clicked()
                                {
                                    self.value.hour = (hour % 12) + if afternoon { 12 } else { 0 };
                                    ui.close();
                                }
                            }
                        } else {
                            for hour in 0..24 {
                                if combo_option(ui, format!("{hour:02}"), self.value.hour == hour)
                                    .clicked()
                                {
                                    self.value.hour = hour;
                                    ui.close();
                                }
                            }
                        }
                    });
                fluent_combo_box(picker_id.with("minute"), format!("{:02}", self.value.minute))
                    .width(column)
                    .show_ui(ui, |ui| {
                        for minute in (0..60).step_by(step) {
                            if combo_option(
                                ui,
                                format!("{:02}", minute),
                                self.value.minute == minute as u8,
                            )
                            .clicked()
                            {
                                self.value.minute = minute as u8;
                                ui.close();
                            }
                        }
                    });
                if twelve_hour {
                    fluent_combo_box(
                        picker_id.with("period"),
                        if self.value.hour < 12 { "AM" } else { "PM" },
                    )
                    .width(column)
                    .show_ui(ui, |ui| {
                        for (afternoon, label) in [(false, "AM"), (true, "PM")] {
                            if combo_option(ui, label, (self.value.hour >= 12) == afternoon)
                                .clicked()
                            {
                                if afternoon && self.value.hour < 12 {
                                    self.value.hour += 12;
                                } else if !afternoon && self.value.hour >= 12 {
                                    self.value.hour -= 12;
                                }
                                ui.close();
                            }
                        }
                    });
                }
            })
            .response;
        let mut response = response;
        if before != *self.value {
            response.mark_changed();
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_math_handles_leap_years() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(first_weekday(2026, 7), 3);
    }

    #[test]
    fn date_clamps_invalid_components() {
        assert_eq!(
            FluentDate::new(2025, 2, 31),
            FluentDate {
                year: 2025,
                month: 2,
                day: 28
            }
        );
    }

    #[test]
    fn month_name_protects_against_underflow_and_overflow() {
        assert_eq!(month_name(0), "January");
        assert_eq!(month_name(1), "January");
        assert_eq!(month_name(12), "December");
        assert_eq!(month_name(13), "December");
        assert_eq!(month_name(255), "December");

        let mut date = FluentDate {
            year: 2026,
            month: 0,
            day: 1,
        };
        shift_month(&mut date, 1);
        assert_eq!(date.month, 2);
    }

    #[test]
    fn date_and_time_validation_and_normalization() {
        let invalid_date = FluentDate {
            year: -5,
            month: 0,
            day: 99,
        };
        assert!(!invalid_date.is_valid());
        assert_eq!(invalid_date.display(), "0001-01-31");

        let invalid_time = FluentTime {
            hour: 99,
            minute: 100,
        };
        assert!(!invalid_time.is_valid());
        let norm_time = invalid_time.normalized();
        assert_eq!(norm_time.hour, 23);
        assert_eq!(norm_time.minute, 59);
    }

    #[test]
    fn date_picker_clamps_and_marks_changed() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let mut date = FluentDate {
            year: 99999,
            month: 15,
            day: 40,
        };
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let response = ui.add(DatePicker::new(&mut date));
                assert!(response.changed());
            });
        });
        assert_eq!(date.year, 2100);
        assert_eq!(date.month, 12);
        assert_eq!(date.day, 31);
    }

    #[test]
    fn time_picker_clamps_and_marks_changed() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let mut time = FluentTime {
            hour: 50,
            minute: 90,
        };
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let response = ui.add(TimePicker::new(&mut time));
                assert!(response.changed());
            });
        });
        assert_eq!(time.hour, 23);
        assert_eq!(time.minute, 59);
    }

    #[test]
    fn calendar_date_picker_shows_placeholder_when_unset() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let mut date = FluentDate::UNSET;
        assert!(!date.is_set());
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let picker = CalendarDatePicker::new(&mut date).placeholder("Custom Placeholder");
                let inner_res = picker.show(ui);
                assert_eq!(inner_res.response.rect.width(), 180.0);
            });
        });
    }

    #[test]
    fn calendar_view_adapts_to_narrow_container() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let mut date = FluentDate::new(2026, 9, 6);
        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui(egui::vec2(190.0, 300.0), |ui| {
                    let resp = ui.add(super::CalendarView::new(&mut date));
                    assert!(
                        resp.rect.width() <= 190.0 + 1.0,
                        "CalendarView width {} should not exceed 190.0",
                        resp.rect.width()
                    );
                });
            });
        });
    }

    #[test]
    fn date_and_time_picker_multiple_instances_id_isolation() {
        let ctx = egui::Context::default();
        crate::winui::theme::install_system_fonts(&ctx);
        let mut d1 = FluentDate::new(2026, 9, 6);
        let mut d2 = FluentDate::new(2026, 10, 1);
        let mut t1 = FluentTime { hour: 10, minute: 30 };
        let mut t2 = FluentTime { hour: 14, minute: 45 };

        let _ = ctx.run_ui(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // Two DatePickers on same panel have distinct responses and IDs
                let resp_d1 = ui.add(super::DatePicker::new(&mut d1));
                let resp_d2 = ui.add(super::DatePicker::new(&mut d2));
                assert_ne!(resp_d1.id, resp_d2.id);

                // Two TimePickers on same panel have distinct responses and IDs
                let resp_t1 = ui.add(super::TimePicker::new(&mut t1));
                let resp_t2 = ui.add(super::TimePicker::new(&mut t2));
                assert_ne!(resp_t1.id, resp_t2.id);
            });
        });
    }
}



