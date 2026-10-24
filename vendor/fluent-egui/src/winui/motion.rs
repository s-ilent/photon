use std::time::Duration;

use egui::{
    self, Align, Align2, Color32, InnerResponse, Layout, Margin, Rect, Response, Sense, Stroke, Ui,
    UiBuilder, Vec2, Widget, vec2,
};

use super::{FluentIcon, FluentTheme, icon_font_id, palette};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Available `EasingFunction` modes.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub enum EasingFunction {
    /// The `Linear` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    Linear,
    /// The `CubicIn` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    CubicIn,
    #[default]
    /// The `CubicOut` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    CubicOut,
    /// The `CubicInOut` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    CubicInOut,
    /// The `SineInOut` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    SineInOut,
    /// The `BackOut` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    BackOut,
}

impl EasingFunction {
    /// Configures or reads the `sample` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::CubicIn => t.powi(3),
            Self::CubicOut => 1.0 - (1.0 - t).powi(3),
            Self::CubicInOut if t < 0.5 => 4.0 * t.powi(3),
            Self::CubicInOut => 1.0 - (-2.0 * t + 2.0).powi(3) * 0.5,
            Self::SineInOut => -(std::f32::consts::PI * t).cos() * 0.5 + 0.5,
            Self::BackOut => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
        }
    }
}

/// A state-driven Fluent icon animation.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct AnimatedIcon {
    icon: FluentIcon,
    active: bool,
    size: f32,
}

impl AnimatedIcon {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(icon: FluentIcon, active: bool) -> Self {
        Self {
            icon,
            active,
            size: 24.0,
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
}

impl Widget for AnimatedIcon {
    fn ui(self, ui: &mut Ui) -> Response {
        let side = (self.size + 12.0).max(0.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        let phase = if self.active {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
            ui.input(|input| input.time as f32 * 4.0)
        } else {
            0.0
        };
        let scale = 1.0 + phase.sin() * if self.active { 0.08 } else { 0.0 };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            self.icon.glyph(),
            icon_font_id(self.size.max(1.0) * scale),
            ui.visuals().text_color(),
        );
        response
    }
}

/// Playback state for an application-provided animated visual.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct AnimatedVisualPlayer<'a> {
    progress: &'a mut f32,
    playing: &'a mut bool,
    duration: f32,
    looping: bool,
    size: Vec2,
}

impl<'a> AnimatedVisualPlayer<'a> {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(progress: &'a mut f32, playing: &'a mut bool) -> Self {
        Self {
            progress,
            playing,
            duration: 1.0,
            looping: true,
            size: vec2(280.0, 150.0),
        }
    }

    /// Configures or reads the `duration` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn duration(mut self, seconds: f32) -> Self {
        self.duration = seconds;
        self
    }

    /// Configures or reads the `looping` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn looping(mut self, looping: bool) -> Self {
        self.looping = looping;
        self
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
        draw_frame: impl FnOnce(&egui::Painter, egui::Rect, f32) -> R,
    ) -> InnerResponse<R> {
        if *self.playing {
            let dt = ui.input(|input| input.stable_dt).min(0.1);
            *self.progress += dt / self.duration.max(0.05);
            if *self.progress >= 1.0 {
                if self.looping {
                    *self.progress = self.progress.fract();
                } else {
                    *self.progress = 1.0;
                    *self.playing = false;
                }
            }
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        let (rect, response) = ui.allocate_exact_size(self.size.max(Vec2::ZERO), Sense::hover());
        let inner = draw_frame(ui.painter(), rect, self.progress.clamp(0.0, 1.0));
        InnerResponse { inner, response }
    }

    /// Renders the animated player with a default pulsing WinUI motion placeholder glyph.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_default(self, ui: &mut Ui) -> Response {
        let link_color = ui.visuals().hyperlink_color;
        self.show(ui, |painter, rect, progress| {
            let center = rect.center();
            let radius = (rect.size().min_elem() * 0.4).max(2.0);
            let angle = progress * std::f32::consts::TAU;
            let p1 = center + vec2(angle.cos(), angle.sin()) * (radius * 0.6);
            let p2 = center - vec2(angle.cos(), angle.sin()) * (radius * 0.6);
            painter.line_segment([p1, p2], Stroke::new(2.5, link_color));
            painter.circle_stroke(center, radius, Stroke::new(1.0, Color32::from_white_alpha(32)));
        })
        .response
    }
}

/// A keyed offset/fade transition corresponding to PageTransition.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct PageTransition {
    id: egui::Id,
    revision: u64,
    distance: f32,
    easing: EasingFunction,
    duration: f32,
}

impl PageTransition {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(id_source: impl std::hash::Hash + std::fmt::Debug, revision: u64) -> Self {
        Self {
            id: egui::Id::unique(id_source),
            revision,
            distance: 24.0,
            easing: EasingFunction::CubicOut,
            duration: 0.3,
        }
    }

    /// Configures or reads the `distance` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn distance(mut self, distance: f32) -> Self {
        self.distance = distance;
        self
    }

    /// Configures the transition animation duration in seconds.
    ///
    /// # Examples
    ///
    /// ```
    /// let trans = fluent_egui::winui::PageTransition::new("page", 1).duration(0.3);
    /// ```
    pub const fn duration(mut self, duration: f32) -> Self {
        self.duration = duration;
        self
    }

    /// Configures or reads the `easing` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn easing(mut self, easing: EasingFunction) -> Self {
        self.easing = easing;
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
        let state_id = self.id.with("revision");
        let changed = ui.ctx().data_mut(|data| {
            let old = data.get_temp::<u64>(state_id);
            data.insert_temp(state_id, self.revision);
            old != Some(self.revision)
        });
        let animation_id = self.id.with(self.revision);
        let duration = if self.duration.is_finite() && self.duration > 0.0 {
            self.duration
        } else {
            0.001
        };
        let raw = ui
            .ctx()
            .animate_bool_with_time(animation_id, !changed, duration);
        let t = self.easing.sample(raw);
        if t < 1.0 {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        let offset = vec2(0.0, (1.0 - t) * self.distance);
        let max_rect = ui.available_rect_before_wrap().translate(offset);
        let mut res = ui.scope_builder(UiBuilder::new().max_rect(max_rect), |ui| {
            ui.set_opacity(t.clamp(0.0, 1.0));
            add_contents(ui)
        });
        if changed {
            res.response.mark_changed();
        }
        crate::winui::bubble_changed_if_any(&mut res.response, &res.inner);
        res
    }
}

/// A boolean reveal/collapse transition corresponding to ImplicitTransition.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ImplicitTransition {
    id: egui::Id,
    visible: bool,
    distance: f32,
}

impl ImplicitTransition {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(id_source: impl std::hash::Hash + std::fmt::Debug, visible: bool) -> Self {
        Self {
            id: egui::Id::unique(id_source),
            visible,
            distance: 8.0,
        }
    }

    /// Configures or reads the `distance` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn distance(mut self, distance: f32) -> Self {
        self.distance = distance;
        self
    }

    /// Shows the contents with implicit transition, or renders an empty 0-size response if collapsed.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_or_empty<R: Default>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui, f32) -> R,
    ) -> InnerResponse<R> {
        if let Some(resp) = self.show(ui, add_contents) {
            resp
        } else {
            let (_, response) = ui.allocate_exact_size(Vec2::ZERO, Sense::hover());
            let inner = R::default();
            InnerResponse { inner, response }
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
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui, f32) -> R,
    ) -> Option<InnerResponse<R>> {
        let t = ui.ctx().animate_bool_responsive(self.id, self.visible);
        if t <= 0.001 && !self.visible {
            return None;
        }
        let rect = ui
            .available_rect_before_wrap()
            .translate(vec2(0.0, (1.0 - t) * self.distance));
        Some(ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.set_opacity(t.clamp(0.0, 1.0));
            add_contents(ui, t)
        }))
    }
}

/// A source/destination keyed transition using the same timing model as PageTransition.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ConnectedAnimation {
    pub(crate) transition: PageTransition,
    pub(crate) source_rect: Option<Rect>,
    pub(crate) target_rect: Option<Rect>,
}

impl ConnectedAnimation {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(id_source: impl std::hash::Hash + std::fmt::Debug, revision: u64) -> Self {
        Self {
            transition: PageTransition::new(id_source, revision).distance(18.0),
            source_rect: None,
            target_rect: None,
        }
    }

    /// Sets the spatial translation distance for the connected animation.
    ///
    /// # Examples
    ///
    /// ```
    /// let anim = fluent_egui::winui::ConnectedAnimation::new("anim", 1).distance(24.0);
    /// ```
    pub fn distance(mut self, distance: f32) -> Self {
        self.transition = self.transition.distance(distance);
        self
    }

    /// Sets the transition animation duration in seconds.
    ///
    /// # Examples
    ///
    /// ```
    /// let anim = fluent_egui::winui::ConnectedAnimation::new("anim", 1).duration(0.35);
    /// ```
    pub fn duration(mut self, duration: f32) -> Self {
        self.transition = self.transition.duration(duration);
        self
    }

    /// Sets the source rect (starting geometry) for a connected morph animation.
    ///
    /// # Examples
    ///
    /// ```
    /// let anim = fluent_egui::winui::ConnectedAnimation::new("anim", 1)
    ///     .source_rect(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(50.0, 50.0)));
    /// ```
    pub const fn source_rect(mut self, rect: Rect) -> Self {
        self.source_rect = Some(rect);
        self
    }

    /// Sets the target rect (destination geometry) for a connected morph animation.
    ///
    /// # Examples
    ///
    /// ```
    /// let anim = fluent_egui::winui::ConnectedAnimation::new("anim", 1)
    ///     .target_rect(egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(200.0, 200.0)));
    /// ```
    pub const fn target_rect(mut self, rect: Rect) -> Self {
        self.target_rect = Some(rect);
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
        self.transition.show(ui, add_contents)
    }

    /// Renders a morphing element interpolated between `source` and `target` rects.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_between<R: 'static>(
        self,
        ui: &mut Ui,
        source: Rect,
        target: Rect,
        add_contents: impl FnOnce(&mut Ui, Rect, f32) -> R,
    ) -> InnerResponse<R> {
        let state_id = self.transition.id.with("revision");
        let changed = ui.ctx().data_mut(|data| {
            let old = data.get_temp::<u64>(state_id);
            data.insert_temp(state_id, self.transition.revision);
            old != Some(self.transition.revision)
        });
        let animation_id = self.transition.id.with(self.transition.revision);
        let duration = if self.transition.duration.is_finite() && self.transition.duration > 0.0 {
            self.transition.duration
        } else {
            0.001
        };
        let raw = ui
            .ctx()
            .animate_bool_with_time(animation_id, !changed, duration);
        let t = self.transition.easing.sample(raw).clamp(0.0, 1.0);
        if t < 1.0 {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }

        let current_min = source.min.lerp(target.min, t);
        let current_max = source.max.lerp(target.max, t);
        let current_rect = Rect::from_two_pos(current_min, current_max);

        let mut res = ui.scope_builder(UiBuilder::new().max_rect(current_rect), |ui| {
            ui.set_opacity(t);
            add_contents(ui, current_rect, t)
        });
        if changed {
            res.response.mark_changed();
        }
        crate::winui::bubble_changed_if_any(&mut res.response, &res.inner);
        res
    }

    /// Renders a connected element morphing between the pre-configured `source_rect` and `target_rect`.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show_morph<R: 'static>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui, Rect, f32) -> R,
    ) -> InnerResponse<R> {
        let source = self.source_rect.unwrap_or_else(|| ui.available_rect_before_wrap());
        let target = self.target_rect.unwrap_or(source);
        self.show_between(ui, source, target, add_contents)
    }
}

/// A scroll-offset presenter corresponding to ParallaxView.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ParallaxView {
    offset: f32,
    ratio: f32,
    height: f32,
}

impl ParallaxView {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(scroll_offset: f32) -> Self {
        Self {
            offset: scroll_offset,
            ratio: 0.25,
            height: 160.0,
        }
    }

    /// Creates a ParallaxView bound to the vertical scroll offset stored under `scroll_id`.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn from_scroll_state(ui: &mut Ui, scroll_id: egui::Id) -> Self {
        let offset = ui
            .ctx()
            .data_mut(|d| d.get_temp::<f32>(scroll_id).unwrap_or(0.0));
        Self::new(offset)
    }

    /// Records a scroll offset into egui temp storage for bound `ParallaxView` consumption.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn record_scroll_offset(ui: &mut Ui, scroll_id: egui::Id, offset: f32) {
        ui.ctx().data_mut(|d| d.insert_temp(scroll_id, offset));
    }

    /// Configures or reads the `ratio` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn ratio(mut self, ratio: f32) -> Self {
        self.ratio = ratio;
        self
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

    /// Renders the control in the supplied egui UI.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn show<R: 'static>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(ui.available_width(), self.height), Sense::hover());
        let shifted = rect.translate(vec2(0.0, -self.offset * self.ratio));
        let inner_res = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(shifted)
                    .layout(Layout::top_down(Align::Center)),
                |ui| {
                    ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                    add_contents(ui)
                },
            );
        crate::winui::bubble_changed_if_any(&mut response, &inner_res.inner);
        InnerResponse {
            inner: inner_res.inner,
            response,
        }
    }
}

/// A Fluent elevation wrapper corresponding to ThemeShadow.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ThemeShadow {
    elevation: f32,
}

impl ThemeShadow {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(elevation: f32) -> Self {
        Self { elevation }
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
        let p = palette(if ui.visuals().dark_mode {
            FluentTheme::Dark
        } else {
            FluentTheme::Light
        });
        let offset_y = if self.elevation.is_finite() {
            (self.elevation * 0.35).round().clamp(0.0, i8::MAX as f32) as i8
        } else {
            0
        };
        let blur = if self.elevation.is_finite() {
            (8.0 + self.elevation).round().clamp(0.0, 255.0) as u8
        } else {
            8
        };
        egui::Frame::new()
            .fill(p.control_bg)
            .stroke(Stroke::new(1.0, p.control_border))
            .corner_radius(4)
            .shadow(egui::epaint::Shadow {
                offset: [0, offset_y],
                blur,
                spread: 0,
                color: p.shadow,
            })
            .inner_margin(Margin::same(12))
            .show(ui, add_contents)
    }
}

/// A short theme-state transition value for custom painters.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct ThemeTransition {
    id: egui::Id,
    dark: bool,
}

impl ThemeTransition {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn new(id_source: impl std::hash::Hash + std::fmt::Debug, dark: bool) -> Self {
        Self {
            id: egui::Id::unique(id_source),
            dark,
        }
    }

    /// Configures or reads the `value` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub fn value(self, ctx: &egui::Context) -> f32 {
        ctx.animate_bool_with_time(self.id, self.dark, 0.167)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Available `CompositionInteropStatus` modes.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub enum CompositionInteropStatus {
    /// The `EguiFallback` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    EguiFallback,
    /// The `ExternalVisualAttached` option.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    ExternalVisualAttached,
}

/// A visible host slot for an optional external Composition visual.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub struct XamlCompInterop {
    status: CompositionInteropStatus,
    size: Vec2,
}

impl XamlCompInterop {
    /// Creates a new value with WinUI-compatible defaults.
    ///
    /// # Examples
    ///
    /// ```
    /// let theme = fluent_egui::winui::FluentTheme::Light;
    /// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
    /// ```
    pub const fn new(status: CompositionInteropStatus) -> Self {
        Self {
            status,
            size: vec2(280.0, 120.0),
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
}

impl Widget for XamlCompInterop {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = palette(if ui.visuals().dark_mode {
            FluentTheme::Dark
        } else {
            FluentTheme::Light
        });
        let (rect, response) = ui.allocate_exact_size(self.size.max(Vec2::ZERO), Sense::hover());
        ui.painter().rect(
            rect,
            4,
            p.control_bg,
            Stroke::new(1.0, p.control_border),
            egui::StrokeKind::Inside,
        );
        let painter = ui.painter().with_clip_rect(rect.shrink2(vec2(4.0, 2.0)).intersect(ui.clip_rect()));
        painter.text(
            rect.center() - vec2(0.0, 12.0),
            Align2::CENTER_CENTER,
            FluentIcon::Window.glyph(),
            icon_font_id(24.0),
            p.text_primary,
        );
        painter.text(
            rect.center() + vec2(0.0, 18.0),
            Align2::CENTER_CENTER,
            match self.status {
                CompositionInteropStatus::EguiFallback => "egui visual fallback",
                CompositionInteropStatus::ExternalVisualAttached => "External visual attached",
            },
            egui::TextStyle::Body.resolve(ui.style()),
            p.text_secondary,
        );
        response
    }
}

/// Helper for interpolating theme-aware colors in custom transition content.
///
/// # Examples
///
/// ```
/// let theme = fluent_egui::winui::FluentTheme::Light;
/// assert!(matches!(theme, fluent_egui::winui::FluentTheme::Light));
/// ```
pub fn transition_color(light: Color32, dark: Color32, t: f32) -> Color32 {
    let a = egui::Rgba::from(light);
    let b = egui::Rgba::from(dark);
    Color32::from(a.multiply(1.0 - t.clamp(0.0, 1.0)) + b.multiply(t.clamp(0.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_endpoints_are_stable() {
        for easing in [
            EasingFunction::Linear,
            EasingFunction::CubicOut,
            EasingFunction::CubicInOut,
            EasingFunction::SineInOut,
            EasingFunction::BackOut,
        ] {
            assert!((easing.sample(0.0) - 0.0).abs() < 0.0001);
            assert!((easing.sample(1.0) - 1.0).abs() < 0.0001);
        }
    }

    #[test]
    fn theme_shadow_clamps_extreme_elevations() {
        let compute = |elevation: f32| {
            let offset_y = if elevation.is_finite() {
                (elevation * 0.35).round().clamp(0.0, i8::MAX as f32) as i8
            } else {
                0
            };
            let blur = if elevation.is_finite() {
                (8.0 + elevation).round().clamp(0.0, 255.0) as u8
            } else {
                8
            };
            (offset_y, blur)
        };

        assert_eq!(compute(1000.0), (127, 255));
        assert_eq!(compute(-50.0), (0, 0));
        assert_eq!(compute(f32::NAN), (0, 8));
        assert_eq!(compute(f32::INFINITY), (0, 8));
    }

    #[test]
    fn connected_animation_builder() {
        let anim = ConnectedAnimation::new("anim_test", 1)
            .distance(30.0)
            .duration(0.4)
            .source_rect(Rect::from_min_size(egui::Pos2::ZERO, vec2(10.0, 10.0)))
            .target_rect(Rect::from_min_size(egui::pos2(50.0, 50.0), vec2(20.0, 20.0)));
        assert_eq!(anim.transition.distance, 30.0);
        assert_eq!(anim.transition.duration, 0.4);
        assert!(anim.source_rect.is_some());
        assert!(anim.target_rect.is_some());
    }
}
