//! Window placement and sizing rules (Preferences → View → Window).
//!
//! Sizing and positioning are deliberately separate: a size policy never moves
//! the window, and a position policy never resizes it, so the two settings
//! cannot fight each other. The rules are applied at launch and/or on every
//! newly displayed image, per [`WindowRulesApply`].
//!
//! All geometry is stored in egui points, which are DPI-independent by
//! definition, so a saved rectangle survives a DPI change. Monitor work areas
//! come from Win32 on Windows (the taskbar-excluding `rcWork`); elsewhere the
//! reported monitor size is used with the desktop origin at zero.

use eframe::egui;

/// Where the OS window is placed when the rules apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WindowPosition {
    /// Leave placement to the OS: send no position command at all.
    OsDefault,
    /// Centre on the work area of the monitor the window is currently on.
    #[default]
    Centre,
    /// Restore the last saved position, clamped to an attached monitor.
    RememberLast,
    /// Centre on the work area of the monitor the cursor is on.
    FollowCursor,
}

impl WindowPosition {
    pub(crate) fn label(self) -> &'static str {
        match self {
            WindowPosition::OsDefault => "OS default",
            WindowPosition::Centre => "Centre",
            WindowPosition::RememberLast => "Remember last position",
            WindowPosition::FollowCursor => "Follow cursor",
        }
    }

    pub(crate) const ALL: [WindowPosition; 4] = [
        WindowPosition::OsDefault,
        WindowPosition::Centre,
        WindowPosition::RememberLast,
        WindowPosition::FollowCursor,
    ];
}

/// How the OS window is sized when the rules apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WindowSize {
    /// Size the window to the image plus the non-canvas chrome.
    #[default]
    FitToImage,
    /// Size the window to the monitor work area.
    FitToScreen,
    /// Restore the last saved size.
    RememberLast,
    /// Maximize; no size command is sent.
    Maximized,
    /// Use the configured width and height.
    Custom,
}

impl WindowSize {
    pub(crate) fn label(self) -> &'static str {
        match self {
            WindowSize::FitToImage => "Fit to image",
            WindowSize::FitToScreen => "Fit to screen",
            WindowSize::RememberLast => "Remember last size",
            WindowSize::Maximized => "Maximized",
            WindowSize::Custom => "Custom size",
        }
    }

    pub(crate) const ALL: [WindowSize; 5] = [
        WindowSize::FitToImage,
        WindowSize::FitToScreen,
        WindowSize::RememberLast,
        WindowSize::Maximized,
        WindowSize::Custom,
    ];
}

/// When the window rules are applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WindowRulesApply {
    /// Once, when the app starts (the first image, for image-derived sizes).
    #[default]
    OnLaunch,
    /// On every newly displayed image.
    OnEveryImage,
    /// On every newly displayed image, but only resize when it does not fit.
    WhenImageDoesNotFit,
}

impl WindowRulesApply {
    pub(crate) fn label(self) -> &'static str {
        match self {
            WindowRulesApply::OnLaunch => "On app launch only",
            WindowRulesApply::OnEveryImage => "On every new image",
            WindowRulesApply::WhenImageDoesNotFit => "When the image does not fit",
        }
    }

    pub(crate) const ALL: [WindowRulesApply; 3] = [
        WindowRulesApply::OnLaunch,
        WindowRulesApply::OnEveryImage,
        WindowRulesApply::WhenImageDoesNotFit,
    ];
}

/// A saved window rectangle in egui points (monitor space).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct WindowGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl WindowGeometry {
    pub(crate) fn pos(self) -> egui::Pos2 {
        egui::pos2(self.x, self.y)
    }

    pub(crate) fn size(self) -> egui::Vec2 {
        egui::vec2(self.width, self.height)
    }

    /// A rectangle is only usable when every field is finite and the size is
    /// positive; a hand-edited or truncated config must not place the window
    /// at NaN or collapse it to nothing.
    pub(crate) fn is_usable(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|v| v.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// The monitor work area (taskbar excluded) that contains the cursor, in
/// egui points. `None` when the platform cannot report it.
#[cfg(windows)]
pub(crate) fn work_area_at_cursor(ppp: f32) -> Option<egui::Rect> {
    let mut point = Point { x: 0, y: 0 };
    // SAFETY: `point` is a valid out-parameter for GetCursorPos.
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return None;
    }
    // SAFETY: MonitorFromPoint takes the point by value and returns a handle
    // or null; GetMonitorInfoW fills the struct we pass.
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    work_area_of(monitor, ppp)
}

/// The monitor work area containing `hwnd`, in egui points.
#[cfg(windows)]
pub(crate) fn work_area_for_window(hwnd: *mut std::ffi::c_void, ppp: f32) -> Option<egui::Rect> {
    // SAFETY: `hwnd` comes from eframe's window handle and is only read.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    work_area_of(monitor, ppp)
}

/// Whether `rect` (egui points) overlaps any attached monitor. Used to reject
/// a remembered position left behind by a display that is no longer attached.
#[cfg(windows)]
pub(crate) fn is_on_some_monitor(rect: egui::Rect, ppp: f32) -> bool {
    let physical = Rect {
        left: (rect.min.x * ppp).round() as i32,
        top: (rect.min.y * ppp).round() as i32,
        right: (rect.max.x * ppp).round() as i32,
        bottom: (rect.max.y * ppp).round() as i32,
    };
    // SAFETY: MonitorFromRect reads the rect by pointer and returns a handle
    // or null; MONITOR_DEFAULTTONULL makes "no monitor" an explicit null.
    let monitor = unsafe { MonitorFromRect(&physical, MONITOR_DEFAULTTONULL) };
    !monitor.is_null()
}

#[cfg(not(windows))]
pub(crate) fn is_on_some_monitor(_rect: egui::Rect, _ppp: f32) -> bool {
    true
}

#[cfg(windows)]
fn work_area_of(monitor: *mut std::ffi::c_void, ppp: f32) -> Option<egui::Rect> {
    if monitor.is_null() || !(ppp.is_finite() && ppp > 0.0) {
        return None;
    }
    let mut info = MonitorInfo {
        cb_size: std::mem::size_of::<MonitorInfo>() as u32,
        rc_monitor: Rect::default(),
        rc_work: Rect::default(),
        dw_flags: 0,
    };
    // SAFETY: `info.cb_size` is set as the API requires and the struct is
    // sized for MONITORINFO.
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let work = info.rc_work;
    Some(egui::Rect::from_min_max(
        egui::pos2(work.left as f32 / ppp, work.top as f32 / ppp),
        egui::pos2(work.right as f32 / ppp, work.bottom as f32 / ppp),
    ))
}

/// Non-Windows fallback: the reported monitor size with the desktop origin at
/// zero. Wayland cannot position windows at all, so callers gate on
/// [`positioning_supported`] before using this.
#[cfg(not(windows))]
pub(crate) fn work_area_at_cursor(_ppp: f32) -> Option<egui::Rect> {
    None
}

#[cfg(not(windows))]
pub(crate) fn work_area_for_window(_hwnd: *mut std::ffi::c_void, _ppp: f32) -> Option<egui::Rect> {
    None
}

#[cfg(not(windows))]
pub(crate) fn is_on_some_monitor(_rect: egui::Rect, _ppp: f32) -> bool {
    true
}

/// Whether this platform lets a client position its own window. Wayland
/// compositors ignore `OuterPosition`, so the position modes are hidden there.
pub(crate) fn positioning_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        // winit selects the backend at runtime; a Wayland session sets these.
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return false;
        }
    }
    true
}

/// Centre `size` inside `area`, returning the top-left position.
pub(crate) fn centred_in(area: egui::Rect, size: egui::Vec2) -> egui::Pos2 {
    egui::pos2(
        area.min.x + (area.width() - size.x) * 0.5,
        area.min.y + (area.height() - size.y) * 0.5,
    )
}

/// Clamp `pos` so a window of `size` stays inside `area` when it fits, and so
/// it never lands entirely off screen when it does not.
pub(crate) fn clamp_into(area: egui::Rect, size: egui::Vec2, pos: egui::Pos2) -> egui::Pos2 {
    let max_x = (area.max.x - size.x).max(area.min.x);
    let max_y = (area.max.y - size.y).max(area.min.y);
    egui::pos2(pos.x.clamp(area.min.x, max_x), pos.y.clamp(area.min.y, max_y))
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// `MONITORINFO` from winuser.h: `cbSize`, `rcMonitor`, `rcWork`, `dwFlags`.
#[cfg(windows)]
#[repr(C)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: Rect,
    rc_work: Rect,
    dw_flags: u32,
}

#[cfg(windows)]
const MONITOR_DEFAULTTONULL: u32 = 0;
#[cfg(windows)]
const MONITOR_DEFAULTTONEAREST: u32 = 2;

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetCursorPos(point: *mut Point) -> i32;
    fn MonitorFromPoint(point: Point, flags: u32) -> *mut std::ffi::c_void;
    fn MonitorFromWindow(hwnd: *mut std::ffi::c_void, flags: u32) -> *mut std::ffi::c_void;
    fn MonitorFromRect(rect: *const Rect, flags: u32) -> *mut std::ffi::c_void;
    fn GetMonitorInfoW(monitor: *mut std::ffi::c_void, info: *mut MonitorInfo) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(100.0, 50.0), egui::pos2(1100.0, 850.0))
    }

    #[test]
    fn centred_in_uses_the_area_origin() {
        let pos = centred_in(area(), egui::vec2(400.0, 300.0));
        assert_eq!(pos, egui::pos2(400.0, 300.0));
    }

    #[test]
    fn clamp_into_keeps_a_fitting_window_inside() {
        let pos = clamp_into(area(), egui::vec2(400.0, 300.0), egui::pos2(-500.0, -500.0));
        assert_eq!(pos, egui::pos2(100.0, 50.0));
        let pos = clamp_into(area(), egui::vec2(400.0, 300.0), egui::pos2(5000.0, 5000.0));
        assert_eq!(pos, egui::pos2(700.0, 550.0));
    }

    #[test]
    fn clamp_into_pins_an_oversize_window_to_the_origin() {
        // Larger than the area: the max edge collapses onto the min edge.
        let pos = clamp_into(area(), egui::vec2(2000.0, 2000.0), egui::pos2(400.0, 400.0));
        assert_eq!(pos, egui::pos2(100.0, 50.0));
    }

    #[test]
    fn geometry_rejects_degenerate_values() {
        let good = WindowGeometry {
            x: 10.0,
            y: 20.0,
            width: 800.0,
            height: 600.0,
        };
        assert!(good.is_usable());
        assert!(!WindowGeometry { width: 0.0, ..good }.is_usable());
        assert!(!WindowGeometry { height: -1.0, ..good }.is_usable());
        assert!(!WindowGeometry { x: f32::NAN, ..good }.is_usable());
    }

    #[test]
    fn labels_are_stable() {
        assert_eq!(WindowPosition::Centre.label(), "Centre");
        assert_eq!(WindowPosition::OsDefault.label(), "OS default");
        assert_eq!(WindowSize::FitToImage.label(), "Fit to image");
        assert_eq!(WindowSize::Maximized.label(), "Maximized");
        assert_eq!(WindowRulesApply::OnLaunch.label(), "On app launch only");
    }

    #[test]
    fn defaults_are_centre_and_fit_to_image() {
        assert_eq!(WindowPosition::default(), WindowPosition::Centre);
        assert_eq!(WindowSize::default(), WindowSize::FitToImage);
        assert_eq!(WindowRulesApply::default(), WindowRulesApply::OnLaunch);
    }
}
