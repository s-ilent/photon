//! A small WinUI 3 inspired presentation layer built on public egui APIs.

mod backdrop;
mod collections;
mod commands;
mod date_time;
mod design;
mod easy;
mod extended;
mod fundamentals;
mod guidance;
mod icon_catalog;
mod icons;
mod layout;
mod motion;
mod text;
mod theme;
mod widgets;

pub use backdrop::BackdropKind;
pub use collections::{
    AnnotatedScrollBar, AnnotatedScrollBarLabel, CollectionItem, FlipView, GridSelectionMode,
    GridView, ItemsRepeater, ItemsRepeaterLayout, ItemsView, ListBox, ListView, Pivot,
    PullToRefresh, PullToRefreshResponse, ScrollView, ScrollViewer, SelectorBar, SemanticZoom,
    SwipeControl, SwipeControlResponse, TreeNode, TreeSelectionMode, TreeView,
};
pub use commands::{
    AppBarButton, AppBarSeparator, AppBarToggleButton, CommandBar, CommandBarFlyout, CommandList,
    CommandListResponse, FluentPopup, MenuBar, MenuDefinition, MenuFlyout, MenuFlyoutResponse,
    MenuItem, NavigationView, NavigationViewItem, SplitView, SplitViewDisplayMode,
    SplitViewPanePlacement, SplitViewResponse, StandardUICommand, StandardUICommandKind, TitleBar,
    TitleBarResponse, ToggleSplitButton, XamlUICommand,
};
pub use date_time::{
    CalendarDatePicker, CalendarView, DatePicker, FluentDate, FluentTime, TimePicker,
    TimePickerClock,
};
pub use design::{CornerRadiusTable, ResourceScopePreview, SpacingRamp, TypographyRamp};
pub use easy::{FluentUi, WinUiExt};
pub use extended::{
    BreadcrumbBar, ColorSplitButton, ColorSplitButtonResponse, DropDownButton, HyperlinkButton,
    InfoBadge, InfoBadgeKind, NumberBox, NumberBoxSpinButtonPlacement, PersonPicture, PipsPager,
    RatingControl, RepeatButton, SplitButton, SplitButtonResponse, TabView,
    TabViewCloseButtonOverlayMode, TabViewResponse, TabViewWidthMode, TeachingTip,
    TeachingTipResponse, ToggleButton, evaluate_number_expression,
};
pub use fundamentals::{
    CounterControl, CounterMode, TemperatureConverterControl, TemperatureConverterResponse,
    ValidatedPasswordBox, ValidatedPasswordResponse, validated_submit_button,
};
pub use guidance::ColorGuidance;
pub use icon_catalog::{FluentIconCatalog, FluentIconEntry, fluent_icon_catalog};
pub use icons::{FluentIcon, icon_font_id};
pub use layout::{
    AcrylicBrush, Canvas, FluentBorder, FluentImage, GridPanel, IconElement, LineElement,
    Orientation, RadialGradientBrush, RelativePanel, RelativePanelUi, ShapeElement, ShapeKind,
    StackPanel, Stretch, StretchDirection, VariableSizedWrapGrid, Viewbox, compact_sizing,
};
pub use motion::{
    AnimatedIcon, AnimatedVisualPlayer, CompositionInteropStatus, ConnectedAnimation,
    EasingFunction, ImplicitTransition, PageTransition, ParallaxView, ThemeShadow, ThemeTransition,
    XamlCompInterop, transition_color,
};
/// ```
pub use text::{
    AutoSuggestBox, AutoSuggestResponse, PasswordBox, RichEditBox, RichTextBlock, text_box,
};
pub use theme::{
    FluentPalette, FluentTheme, ThemeConfig, accent_presets, add_icon_font, apply_theme,
    card_frame, card_frame_with_config, content_frame, content_frame_with_config, default_accent,
    install, palette, palette_with_config, surface_frame, surface_frame_with_config,
};
pub use widgets::{
    AccentButton, ButtonKind, ContentDialog, ContentDialogAction, ContentDialogResponse,
    FluentButton, FluentCheckBox, FluentContentButton, FluentProgressBar, FluentRadioButton,
    FluentSlider, FluentTextEdit, FlyoutButton, FlyoutOption, IconButton, InfoBar, InfoBarKind,
    InfoBarResponse, NavigationGroup, NavigationGroupResponse, ProgressRing, SegmentedControl,
    SettingsChoiceResponse, SettingsChoiceRow, SettingsExpander, SettingsExpanderResponse,
    SettingsNavigationRow, Toast, ToggleSwitch, TriStateCheckBox, animated_page, card_columns,
    combo_option, fluent_combo_box, fluent_text_edit, navigation_branch_item,
    navigation_child_item, navigation_item, section_card, setting_row, settings_footer,
    settings_group,
};

pub mod prelude {
    pub use super::{
        ButtonKind, FluentButton, FluentIcon, FluentSlider, FluentTextEdit, FluentTheme, FluentUi,
        WinUiExt,
    };
}

pub(crate) fn bubble_changed_if_any<R: 'static>(response: &mut egui::Response, inner: &R) {
    let any = inner as &dyn std::any::Any;
    if let Some(r) = any.downcast_ref::<egui::Response>() {
        if r.changed() {
            response.mark_changed();
        }
    } else if let Some(r) = any.downcast_ref::<Option<egui::Response>>() {
        if r.as_ref().is_some_and(|r| r.changed()) {
            response.mark_changed();
        }
    } else if let Some((r1, r2)) = any.downcast_ref::<(egui::Response, egui::Response)>()
        && (r1.changed() || r2.changed())
    {
        response.mark_changed();
    }
}

