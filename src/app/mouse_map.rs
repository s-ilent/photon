//! Mouse gesture mapping (Roadmap §10).
//!
//! Every gesture resolves through the active preset to one action. Browse,
//! Navigate and Select are presets of the whole mapping, so cycling a preset
//! (Tab) swaps all six gestures at once. A preset only offers the actions that
//! make sense for a gesture; an invalid or unknown persisted entry falls back
//! to that preset's default for the gesture.

use crate::app::MouseMode;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A physical mouse gesture the canvas resolves through the active preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MouseGesture {
    LeftDrag,
    MiddleDrag,
    RightDrag,
    WheelUp,
    WheelDown,
    DoubleClick,
}

impl MouseGesture {
    pub(crate) const ALL: [MouseGesture; 6] = [
        MouseGesture::LeftDrag,
        MouseGesture::MiddleDrag,
        MouseGesture::RightDrag,
        MouseGesture::WheelUp,
        MouseGesture::WheelDown,
        MouseGesture::DoubleClick,
    ];

    /// Form label including the colon (UI-DESIGN §4).
    pub(crate) fn label(self) -> &'static str {
        match self {
            MouseGesture::LeftDrag => "Left drag:",
            MouseGesture::MiddleDrag => "Middle drag:",
            MouseGesture::RightDrag => "Right drag:",
            MouseGesture::WheelUp => "Wheel up:",
            MouseGesture::WheelDown => "Wheel down:",
            MouseGesture::DoubleClick => "Double-click:",
        }
    }

    /// The actions this gesture can run, in menu order.
    pub(crate) fn allowed_actions(self) -> &'static [MouseAction] {
        match self {
            MouseGesture::LeftDrag | MouseGesture::MiddleDrag | MouseGesture::RightDrag => {
                &DRAG_ACTIONS
            }
            MouseGesture::WheelUp | MouseGesture::WheelDown => &WHEEL_ACTIONS,
            MouseGesture::DoubleClick => &DOUBLE_CLICK_ACTIONS,
        }
    }
}

/// What a gesture can do. The variant set is shared, but each gesture accepts
/// only its own subset (see [`MouseGesture::allowed_actions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MouseAction {
    None,
    Pan,
    SelectRegion,
    ZoomIn,
    ZoomOut,
    PreviousImage,
    NextImage,
    FitImage,
    ActualSize,
    ToggleFullscreen,
}

const DRAG_ACTIONS: [MouseAction; 3] = [
    MouseAction::Pan,
    MouseAction::SelectRegion,
    MouseAction::None,
];
const WHEEL_ACTIONS: [MouseAction; 5] = [
    MouseAction::ZoomIn,
    MouseAction::ZoomOut,
    MouseAction::PreviousImage,
    MouseAction::NextImage,
    MouseAction::None,
];
const DOUBLE_CLICK_ACTIONS: [MouseAction; 5] = [
    MouseAction::FitImage,
    MouseAction::ActualSize,
    MouseAction::ToggleFullscreen,
    MouseAction::NextImage,
    MouseAction::None,
];

impl MouseAction {
    /// Stable config token, independent of the UI label.
    pub(crate) fn config_name(self) -> &'static str {
        match self {
            MouseAction::None => "none",
            MouseAction::Pan => "pan",
            MouseAction::SelectRegion => "select_region",
            MouseAction::ZoomIn => "zoom_in",
            MouseAction::ZoomOut => "zoom_out",
            MouseAction::PreviousImage => "previous_image",
            MouseAction::NextImage => "next_image",
            MouseAction::FitImage => "fit_image",
            MouseAction::ActualSize => "actual_size",
            MouseAction::ToggleFullscreen => "toggle_fullscreen",
        }
    }

    /// `None` for an unknown token (a removed action, or a typo).
    pub(crate) fn from_config_name(name: &str) -> Option<Self> {
        Some(match name {
            "none" => MouseAction::None,
            "pan" => MouseAction::Pan,
            "select_region" => MouseAction::SelectRegion,
            "zoom_in" => MouseAction::ZoomIn,
            "zoom_out" => MouseAction::ZoomOut,
            "previous_image" => MouseAction::PreviousImage,
            "next_image" => MouseAction::NextImage,
            "fit_image" => MouseAction::FitImage,
            "actual_size" => MouseAction::ActualSize,
            "toggle_fullscreen" => MouseAction::ToggleFullscreen,
            _ => return None,
        })
    }

    /// Dropdown label (sentence case, like the other combo values).
    pub(crate) fn label(self) -> &'static str {
        match self {
            MouseAction::None => "None",
            MouseAction::Pan => "Pan",
            MouseAction::SelectRegion => "Select region",
            MouseAction::ZoomIn => "Zoom in",
            MouseAction::ZoomOut => "Zoom out",
            MouseAction::PreviousImage => "Previous image",
            MouseAction::NextImage => "Next image",
            MouseAction::FitImage => "Fit image",
            MouseAction::ActualSize => "Actual size",
            MouseAction::ToggleFullscreen => "Toggle fullscreen",
        }
    }

    pub(crate) fn allowed_on(self, gesture: MouseGesture) -> bool {
        gesture.allowed_actions().contains(&self)
    }
}

impl Serialize for MouseAction {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.config_name())
    }
}

/// One action per gesture: the editable preset behind a [`MouseMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct MousePreset {
    pub left_drag: MouseAction,
    pub middle_drag: MouseAction,
    pub right_drag: MouseAction,
    pub wheel_up: MouseAction,
    pub wheel_down: MouseAction,
    pub double_click: MouseAction,
}

impl MousePreset {
    /// The default Browse mode: any drag pans, the wheel zooms at the cursor.
    pub(crate) fn browse() -> Self {
        Self {
            left_drag: MouseAction::Pan,
            middle_drag: MouseAction::Pan,
            right_drag: MouseAction::Pan,
            wheel_up: MouseAction::ZoomIn,
            wheel_down: MouseAction::ZoomOut,
            double_click: MouseAction::None,
        }
    }

    /// The default Navigate mode: middle drag pans, the wheel steps images.
    pub(crate) fn navigate() -> Self {
        Self {
            left_drag: MouseAction::None,
            middle_drag: MouseAction::Pan,
            right_drag: MouseAction::None,
            wheel_up: MouseAction::PreviousImage,
            wheel_down: MouseAction::NextImage,
            double_click: MouseAction::None,
        }
    }

    /// The default Select mode: left drag draws the selection, the wheel zooms.
    pub(crate) fn select() -> Self {
        Self {
            left_drag: MouseAction::SelectRegion,
            middle_drag: MouseAction::None,
            right_drag: MouseAction::None,
            wheel_up: MouseAction::ZoomIn,
            wheel_down: MouseAction::ZoomOut,
            double_click: MouseAction::None,
        }
    }

    pub(crate) fn for_mode(mode: MouseMode) -> Self {
        match mode {
            MouseMode::Browse => Self::browse(),
            MouseMode::Navigate => Self::navigate(),
            MouseMode::Select => Self::select(),
        }
    }

    pub(crate) fn action(self, gesture: MouseGesture) -> MouseAction {
        match gesture {
            MouseGesture::LeftDrag => self.left_drag,
            MouseGesture::MiddleDrag => self.middle_drag,
            MouseGesture::RightDrag => self.right_drag,
            MouseGesture::WheelUp => self.wheel_up,
            MouseGesture::WheelDown => self.wheel_down,
            MouseGesture::DoubleClick => self.double_click,
        }
    }

    /// Assign an action, ignoring one the gesture does not offer.
    pub(crate) fn set_action(&mut self, gesture: MouseGesture, action: MouseAction) {
        if !action.allowed_on(gesture) {
            return;
        }
        match gesture {
            MouseGesture::LeftDrag => self.left_drag = action,
            MouseGesture::MiddleDrag => self.middle_drag = action,
            MouseGesture::RightDrag => self.right_drag = action,
            MouseGesture::WheelUp => self.wheel_up = action,
            MouseGesture::WheelDown => self.wheel_down = action,
            MouseGesture::DoubleClick => self.double_click = action,
        }
    }

    /// Resolve a persisted preset over these defaults (the receiver is the
    /// fallback): a missing field, an unknown token and an action the gesture
    /// does not offer all keep the default action for that gesture.
    fn resolved(self, raw: MousePresetRaw) -> Self {
        Self {
            left_drag: resolve(raw.left_drag, MouseGesture::LeftDrag, self.left_drag),
            middle_drag: resolve(raw.middle_drag, MouseGesture::MiddleDrag, self.middle_drag),
            right_drag: resolve(raw.right_drag, MouseGesture::RightDrag, self.right_drag),
            wheel_up: resolve(raw.wheel_up, MouseGesture::WheelUp, self.wheel_up),
            wheel_down: resolve(raw.wheel_down, MouseGesture::WheelDown, self.wheel_down),
            double_click: resolve(
                raw.double_click,
                MouseGesture::DoubleClick,
                self.double_click,
            ),
        }
    }
}

fn resolve(
    value: Option<MouseAction>,
    gesture: MouseGesture,
    fallback: MouseAction,
) -> MouseAction {
    match value {
        Some(action) if action.allowed_on(gesture) => action,
        _ => fallback,
    }
}

/// The three presets, one per [`MouseMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct MousePresets {
    pub browse: MousePreset,
    pub navigate: MousePreset,
    pub select: MousePreset,
}

impl Default for MousePresets {
    fn default() -> Self {
        Self {
            browse: MousePreset::browse(),
            navigate: MousePreset::navigate(),
            select: MousePreset::select(),
        }
    }
}

impl MousePresets {
    pub(crate) fn for_mode(&self, mode: MouseMode) -> MousePreset {
        match mode {
            MouseMode::Browse => self.browse,
            MouseMode::Navigate => self.navigate,
            MouseMode::Select => self.select,
        }
    }

    pub(crate) fn for_mode_mut(&mut self, mode: MouseMode) -> &mut MousePreset {
        match mode {
            MouseMode::Browse => &mut self.browse,
            MouseMode::Navigate => &mut self.navigate,
            MouseMode::Select => &mut self.select,
        }
    }
}

/// Persisted form: action tokens as strings, all fields optional so a partial
/// preset keeps its defaults.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct MousePresetRaw {
    #[serde(deserialize_with = "known_action")]
    left_drag: Option<MouseAction>,
    #[serde(deserialize_with = "known_action")]
    middle_drag: Option<MouseAction>,
    #[serde(deserialize_with = "known_action")]
    right_drag: Option<MouseAction>,
    #[serde(deserialize_with = "known_action")]
    wheel_up: Option<MouseAction>,
    #[serde(deserialize_with = "known_action")]
    wheel_down: Option<MouseAction>,
    #[serde(deserialize_with = "known_action")]
    double_click: Option<MouseAction>,
}

/// Unknown tokens become `None` here (a missing field also defaults to
/// `None`); `MousePreset::resolved` then applies the per-gesture default.
fn known_action<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<MouseAction>, D::Error> {
    let name = String::deserialize(deserializer)?;
    Ok(MouseAction::from_config_name(&name))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct MousePresetsRaw {
    browse: MousePresetRaw,
    navigate: MousePresetRaw,
    select: MousePresetRaw,
}

impl<'de> Deserialize<'de> for MousePresets {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = MousePresetsRaw::deserialize(deserializer)?;
        Ok(Self {
            browse: MousePreset::browse().resolved(raw.browse),
            navigate: MousePreset::navigate().resolved(raw.navigate),
            select: MousePreset::select().resolved(raw.select),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_reproduce_the_three_modes() {
        let browse = MousePreset::browse();
        assert_eq!(browse.left_drag, MouseAction::Pan);
        assert_eq!(browse.middle_drag, MouseAction::Pan);
        assert_eq!(browse.right_drag, MouseAction::Pan);
        assert_eq!(browse.wheel_up, MouseAction::ZoomIn);
        assert_eq!(browse.wheel_down, MouseAction::ZoomOut);
        assert_eq!(browse.double_click, MouseAction::None);

        let navigate = MousePreset::navigate();
        assert_eq!(navigate.left_drag, MouseAction::None);
        assert_eq!(navigate.middle_drag, MouseAction::Pan);
        assert_eq!(navigate.right_drag, MouseAction::None);
        assert_eq!(navigate.wheel_up, MouseAction::PreviousImage);
        assert_eq!(navigate.wheel_down, MouseAction::NextImage);
        assert_eq!(navigate.double_click, MouseAction::None);

        let select = MousePreset::select();
        assert_eq!(select.left_drag, MouseAction::SelectRegion);
        assert_eq!(select.middle_drag, MouseAction::None);
        assert_eq!(select.right_drag, MouseAction::None);
        assert_eq!(select.wheel_up, MouseAction::ZoomIn);
        assert_eq!(select.wheel_down, MouseAction::ZoomOut);
        assert_eq!(select.double_click, MouseAction::None);
    }

    #[test]
    fn every_preset_gesture_resolves_to_an_allowed_action() {
        let presets = MousePresets::default();
        for mode in [MouseMode::Browse, MouseMode::Navigate, MouseMode::Select] {
            let preset = presets.for_mode(mode);
            for gesture in MouseGesture::ALL {
                let action = preset.action(gesture);
                assert!(
                    action.allowed_on(gesture),
                    "{:?} assigns {:?} to {:?}",
                    mode,
                    action,
                    gesture
                );
            }
        }
    }

    #[test]
    fn set_action_rejects_actions_the_gesture_does_not_offer() {
        let mut preset = MousePreset::browse();
        preset.set_action(MouseGesture::WheelUp, MouseAction::Pan);
        assert_eq!(preset.wheel_up, MouseAction::ZoomIn);
        preset.set_action(MouseGesture::LeftDrag, MouseAction::FitImage);
        assert_eq!(preset.left_drag, MouseAction::Pan);
        preset.set_action(MouseGesture::LeftDrag, MouseAction::SelectRegion);
        assert_eq!(preset.left_drag, MouseAction::SelectRegion);
    }

    #[test]
    fn cycling_presets_keeps_the_status_bar_name() {
        assert_eq!(MouseMode::default().name(), "Browse");
        let mut mode = MouseMode::default();
        for expected in ["Navigate", "Select", "Browse"] {
            mode = mode.next();
            assert_eq!(mode.name(), expected);
        }
    }

    #[test]
    fn mouse_action_config_roundtrip_all_variants() {
        let actions = [
            MouseAction::None,
            MouseAction::Pan,
            MouseAction::SelectRegion,
            MouseAction::ZoomIn,
            MouseAction::ZoomOut,
            MouseAction::PreviousImage,
            MouseAction::NextImage,
            MouseAction::FitImage,
            MouseAction::ActualSize,
            MouseAction::ToggleFullscreen,
        ];
        for action in actions {
            let name = action.config_name();
            let back = MouseAction::from_config_name(name).expect("roundtrip");
            assert_eq!(back, action);
        }
        assert_eq!(MouseAction::from_config_name("typo"), None);
    }

    #[test]
    fn mouse_action_config_tokens_unique() {
        let actions = [
            MouseAction::None,
            MouseAction::Pan,
            MouseAction::SelectRegion,
            MouseAction::ZoomIn,
            MouseAction::ZoomOut,
            MouseAction::PreviousImage,
            MouseAction::NextImage,
            MouseAction::FitImage,
            MouseAction::ActualSize,
            MouseAction::ToggleFullscreen,
        ];
        let mut names = std::collections::HashSet::new();
        for action in actions {
            let name = action.config_name();
            assert!(names.insert(name));
        }
        assert_eq!(names.len(), 10);
    }

    #[test]
    fn mouse_preset_for_mode_maps_to_constructors() {
        assert_eq!(
            MousePreset::for_mode(MouseMode::Browse),
            MousePreset::browse()
        );
        assert_eq!(
            MousePreset::for_mode(MouseMode::Navigate),
            MousePreset::navigate()
        );
        assert_eq!(
            MousePreset::for_mode(MouseMode::Select),
            MousePreset::select()
        );
    }

    #[test]
    fn mouse_presets_for_mode_mut_mutates_right_preset_read_back() {
        let mut presets = MousePresets::default();
        presets.for_mode_mut(MouseMode::Navigate).left_drag = MouseAction::SelectRegion;
        assert_eq!(
            presets.for_mode(MouseMode::Navigate).left_drag,
            MouseAction::SelectRegion
        );
        assert_eq!(
            presets.for_mode(MouseMode::Browse).left_drag,
            MouseAction::Pan
        );
        assert_eq!(
            presets.for_mode(MouseMode::Select).left_drag,
            MouseAction::SelectRegion
        );
    }
}
