# UI-DESIGN — Photon

The interface design authority. Every UI change — menu, panel, dialog, widget —
follows this document. The command registry (`src/commands.rs`) is the
behavioural spine; this file is the presentation layer above it: where things
appear, what they are called, and how they behave. Rules bind new work
immediately; gaps between this document and the shipped UI are tracked in
`Todo.md`, not silently tolerated.

Guiding principle: a viewer gets out of the way. The canvas is the product;
chrome exists to navigate, inform, and edit — minimally.

## 1. Layout architecture

The classic desktop three-region model:

| Region | Widget | Contents |
| --- | --- | --- |
| Top | Windows: custom title/menu row + toolbar; macOS/Linux: native titlebar + menu row + toolbar | App identity and registry-driven menus, then grouped command buttons |
| Left | `SidePanel::left` | File list — navigation only |
| Centre | `CentralPanel` | The image canvas — the workspace |
| Bottom | `TopBottomPanel::bottom` | Info bar: index, filename, dimensions, colour space, pixel readout, status; responsive zoom controls, fullscreen, animation transport and clickable mouse-mode indicator on the right |

Rules:

- Never mix navigation and property editing in one pane.
- The canvas stays uncluttered; overlays carry transient state only (loading,
  error), one at a time.
- Panels are toggled, not rebuilt; toggling preserves their state.
- On Windows the title/menu row is custom-drawn and draggable, with minimize,
  maximize/restore, close and resize affordances; macOS/Linux retain native
  window decorations and keep the menu row in the app content.
- The bottom bar reserves the right edge for mouse mode and animation controls;
  the zoom slider appears at widths of 900 points or more and collapses below
  that, while the percentage preset menu and fullscreen action remain available
  at the 640×480 minimum.
- The toolbar hides overflow buttons instead of forcing a wide window: when
  the row exceeds the available width, buttons disappear in a fixed priority
  order (`HIDE_ORDER` in `ui/toolbar.rs`, least-essential first; Open, Save,
  previous/next are never hidden) and orphaned separators collapse with
  their group. Every command stays reachable through the menus.
- The window's minimum size is derived, not constant: the collapsed toolbar
  row horizontally and the measured chrome height vertically (the canvas may
  collapse to zero, the bars may not), pushed to the OS when it changes and
  used as the fit-window floor. The 640×480 lower bound above still holds.
- Layout state persists across restarts so the app looks like the last
  session: the sidebar width and open/closed state, and whether Preferences,
  Image Information and Convert are open. Stored in `config.ron`; the sidebar
  width is clamped to `200..=half the window` when applied, and a resize is
  committed on drag end (no per-frame config writes).

## 2. Menus

The menu bar is generated from the registry: `MenuGroup` places a command,
`Command::all()` orders it, `starts_menu_section()` separates it. A new command
joins a menu by declaring its group — never hand-append a registry-capable
action to a menu. (The runtime-only View tail — Lock Zoom, Fit Window to Image,
Centre Window, Zoom to Desktop — is the one fixed exception; Lock Zoom draws as
a selectable label showing the locked state, the other three with `add_enabled`.)

Placement rule for a new command — ask what it touches:

| Group | Question | Today's contents |
| --- | --- | --- |
| File | Files, or opens a tool window? | Open…, Save As…, Save Selection As…, Convert…, Image Information…, Settings… |
| Edit | The edit history, or the clipboard? | Undo Edit, Redo Edit, Copy, Paste |
| Image | The current image's pixels? | Rotate ×3, Flip ×2, Crop to Selection, Grayscale, Negative |
| View | The viewport or app state? | Next/Previous, Fit Image, Actual Size, Ignore Transparency, Play/Pause Animation, Previous/Next Frame, Cycle Mouse Mode, Toggle Sidebar, Toggle Fullscreen (+ zoom/window actions) |

- Sections hold 2–5 related items, separated by the section flag. No more
  separators than content.
- Every command has an enable state. Disable, never hide (`add_enabled`) —
  vanishing items shift the menu.
- Menu items show their shortcut right-aligned, read from the live binding
  table (an unbound command shows no hint).
- Microcopy:
  - Menu items, buttons, window titles: Title Case.
  - Checkbox/radio labels, body text: sentence case.
  - Ellipsis (`…`) only when input stands between the click and the effect
    (`Open…`, `Save As…`, `Convert…`); never on immediate actions.
  - Verbs, no jargon, no internal terms ("unsaved changes", not "dirty").

## 3. Controls

The control set is the vendored Fluent 2 library (`fluent-egui::winui`),
palette-following through the live egui Visuals; where a Fluent widget
cannot honour Photon's rules below, a token-drawn equivalent in
`ui/widgets.rs` keeps the visual language.

- **Checkbox** — independent binary state, never one-of-many. Photon's
  token-drawn checkbox (`widgets::checkbox`): the Fluent 20 px box, accent
  fill, Fluent checkmark, caption at the live font wrapping at the field
  column (the vendored FluentCheckBox hardcodes a no-wrap 14 pt label).
- **Radio buttons** — mutually exclusive, 2–5 options, all visible at once.
- **Ignore Transparency** (View menu, toolbar, Preferences → View) draws the
  image opaque: the shader forces the output alpha to 1.0. Screen only —
  copy, save and the pixel readout keep the real pixels.
- **Combo box** — mutually exclusive, 6+ options, or tight space.
  `fluent_combo_box`; popup rows are Fluent menu items (`widgets::combo_row`)
  with the accent selection bar.
- **Button** — triggers an immediate action. Never a state toggle; never
  "… Now" phrasing ("Save", not "Save Now"). `FluentButton` (standard /
  accent / subtle); icon-only actions are `IconButton`. In a destructive
  alert the confirm pair is accent, the safe pair subtle (§4).
- **Progress** — determinate runs are `FluentProgressBar`; indeterminate
  waits are `ProgressRing` (overlay spinner, pending table cells).
- **Table** — tabular data lists (the batch file list, the operation chain)
  via `egui_extras::TableBuilder`: header row on, columns resizable.
  `Grid` is the form idiom (§4), not a data table — the Add step… dialog is
  a `Grid`, not a table.

## 4. Forms and dialogs

- Forms use `egui::Grid`: two columns, labels right-aligned with colon, fields
  left-aligned, one spacing vocabulary — **except Preferences**, whose pages
  are WinUI settings cards (`widgets::settings_card`/`setting_row`: title and
  description left, control in a reserved right-hand column, hairline row
  separators) after the gallery example; Batch Convert keeps the Grid idiom.
  The Shortcuts page's rows size their control column at runtime from the
  widest chord plus the edit pair — a fixed width clips three-key chords —
  and hold three stable columns: label, Change/Clear (Clear disabled on
  unbound rows), keycaps right-aligned in the chord column. Each surface fixes one label width
  (`settings_window::LABEL_WIDTH`, `batch_window::LABEL_WIDTH`), so the field
  column starts at the same x everywhere on it — a page switch never moves the
  form and the two Batch Convert grids line up. The Preferences detail pane
  centres each page on one content column (≤ 460 px), form and shortcut table
  alike; the hint paragraph inside it stays left-aligned. A field too narrow
  for its control truncates with an ellipsis (combo values); a caption that
  must stay readable wraps (checkbox labels). No freehand `horizontal` rows.
  Flex lines cannot align a label column across rows, so a form built on a
  layout engine is a worse Grid — engines do not take forms over.
- Layout mechanism by case, one idiom per window: native `Layout` first;
  `egui_flex` is the sanctioned engine for flow layout (wrapping or
  width-pressured rows) when native stops coping (Todo.md). The remaining
  rules in this section are engine-independent — swapping the mechanism never
  rewrites them.
- Spacing comes from `Style`/`Spacing`, not per-call pixel values; independent
  blocks get one `add_space`, related rows get none. Every chrome size, padding,
  radius and column width is a named constant in `ui/metrics.rs` — a call site
  never writes a pixel number inline, and egui's `interact_size` is pinned to
  the same `CONTROL_HEIGHT` the Fluent widgets use, so one form row's controls
  line up whatever draws them.
- Tool windows (Preferences, Batch Convert, Image Information) are **native OS
  child windows** via `show_viewport_immediate` viewports — the WM owns their title bar, resizing
  and close button; never an `egui::Window` pane. Confirmations (the batch
  overwrite prompt) are `egui::Modal`s: centred, with an input-blocking
  backdrop so a paused run cannot be operated behind them.
- Alert anatomy: a bold one-line headline question; a smaller consequence
  body; verb buttons (`Discard`/`Cancel`, not `OK`); the destructive action
  visually separated from the safe pair.
- Progressive disclosure: design the default view for the common workflow;
  advanced parameters go behind a `CollapsingHeader`.
- A parameterised effect shows a live preview: original and result side by
  side, updating as parameters move.

## 5. Immediate-mode discipline

- Never block `update()`. Long work runs on background threads with channel
  results (the loader-worker pattern); `request_repaint()` on completion; a
  spinner or determinate progress meanwhile.
- No layout jitter: prefer disabling widgets or reserving space over making
  them appear and disappear.
- Labels are not selectable (`selectable_labels = false` — viewer rule). A
  `TextEdit` re-enables selectability locally, never globally.

## 6. Status and feedback

- Bottom-bar status messages are plain text — no colour; colour is reserved
  for extreme errors.
- The right side of the bottom bar groups the zoom slider (when space allows),
  zoom-percentage preset menu, fullscreen action, animation transport and a
  clickable mouse-mode indicator. Fit Image and Actual Size remain available
  from the zoom menu as well as their existing command surfaces.
- Animation playback is readout, not chrome: the frame counter is plain text,
  and the previous / play-pause / next controls are icon buttons with
  tooltips. They appear only while an animated image is displayed beside the
  mouse-mode indicator, and are disabled until a preloaded first frame has
  been upgraded.
- One status line at a time; a new message replaces the old.
- Load failures land in the centre overlay, classified unsupported-format vs
  error. No dialog storms.

## 7. Theme

- Two independent settings: **Appearance** (Dark / Light / Follow system) and
  **Palette** (Dracula / Solarized / Nord / System / Fluent). Every family has
  a light and a dark variant; the appearance selects it. Follow system reads
  the OS dark/light report, re-applies when it changes, and falls back to the
  dark variant while the report is unknown. The System family reads the live
  OS palette (KDE `kdeglobals` / GNOME portal / macOS / Windows) at startup
  and on OS theme flips; the bundled Breeze constants are the fallback when
  no reader answers.
- Every variant fills the same named tokens (`app/theme.rs`): `bg`
  window/panel fill, `surface` raised fill at rest, `surface_hover` hover
  fill, `well` text-edit/scroll background, `stroke` separators and borders,
  `fg` primary text, `subdued` secondary text, `accent` selection and pressed
  fill, `on_accent` text/icons over the accent, and `error`, `warning`, `ok`.
- One chrome for every palette: egui's default spacing, 2 px widget and 6 px
  window/menu corner radii. Colour never changes geometry.
- Widgets read colours through `theme::palette(ctx)` — never hardcode one.
  Pressed/active text is `on_accent` (egui derives `strong_text_color()` from
  it); the selection fill is `accent`; the sidebar selection text is
  `on_accent`.
- Contrast rule (tested per variant): `fg/bg` ≥ 5.5, `subdued/bg` ≥ 3.5,
  `error/bg` ≥ 3.0, `warning/bg` ≥ 2.4, `ok/bg` ≥ 2.5,
  `on_accent/accent` ≥ 2.4, and `fg` on `surface`/`surface_hover` ≥ 4.0.
  The semantic and on-accent floors are lower because the System palette
  publishes its warning/success and selection-text tones as fill colours; those
  roles are used for short labels and icons.
- Keycaps show shortcut chords (one cap per `+` part); chips show compact
  state readouts. Both draw only tokens.
- Icons are Fluent catalog glyphs resolved **by name** (`app::icons`,
  `widgets::icon_button`) and restricted to names **visually verified** on
  the `icon_sheet.png` render check — the CrossPlatform icon font fills many
  codepoints with unrelated glyphs, so cmap membership proves nothing. There
  is no working left-pointing or warning/question glyph: left chevrons are
  mirrored `ChevronRight`s, and the "?" (unsupported format) and "−"
  (skipped) marks are token-drawn (`widgets::question_badge`, `minus_line`).
  The set is swappable: `--features phosphor-icons` resolves the same
  semantic names onto Phosphor glyphs (`cargo build --release --features
  phosphor-icons`), and the Phosphor set covers the names the Fluent set
  cannot draw. Icon-pick changes are judged by reading the sheet, not by name. Glyphs draw
  at the body font size — the Fluent ink-per-em matches the icon font Photon
  used before (median 0.81em vs 0.75em, measured), so any reduction reads as
  shrunken icons.
- Font size changes go through Settings, which re-applies the active theme.

## 8. Verification

- Pure presentation helpers (geometry, label forms, section flags) get unit
  tests next to the code.
- egui-context surfaces are checked by **rendering** them: `ui/render_checks.rs`
  draws the tool-window bodies through `egui_kittest` at their real window
  sizes, with the app fonts and theme and the same panel wrap the viewport
  uses, and saves PNGs to `target/snapshots/` (`cargo test --release render_`).
  Read the images before accepting a layout change — it is not done when it
  compiles.
- Layout rules that cost a bug stay written down here: text in `ui.strong`
  takes `strong_text_color`, which the theme derives from the pressed-fill
  colour — set an explicit colour for header text.
- User-visible changes ship with a manual click-through brief (exact values +
  the release binary).
