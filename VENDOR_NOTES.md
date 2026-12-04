# Vendored forks

## egui-wgpu 0.37.0 — `vendor/egui-wgpu`

**Why.** Stock `egui-wgpu` 0.37 cannot request an HDR surface: `SurfaceConfig`
carries only the present mode and frame latency, `RenderState::create` always
takes the SDR format, and the renderer picks the gamma shader entry for a
non-sRGB target. An `Rgba16Float` scRGB surface would therefore receive
gamma-encoded values. The vendored copy adds the minimal hook set.

**The patch.**
1. `SurfaceConfig` gains `hdr: Option<bool>` (default `None` = auto); the two
   constants set it to `None`.
2. `RenderState` gains `color_space`, `linear_framebuffer`, `live_hdr` and
   `display_hdr_info`. `live_hdr` is an `Arc<LiveHdrState>` holding the SDR
   white level, headroom and restart flag in atomics.
3. `RenderState::create` looks for `Rgba16Float` with
   `EXTENDED_SRGB_LINEAR` in the surface's `format_capabilities` when `hdr` is
   set, falls back to the normal SDR format with a warning, and reads
   `Surface::display_hdr_info`. On Windows it also computes
   `linear_white_scale = sdr_white_nits / 80`, because scRGB 1.0 is 80 nits.
4. `Renderer::new_with_linear` selects `fs_main_linear_framebuffer` for a
   linear target and carries the shared `LiveHdrState`; the uniform reads the
   current white scale on every update. `Renderer::new` keeps the old
   behaviour.
5. `winit.rs` writes `color_space` into `SurfaceConfiguration`, converts the
   gamma-space clear colour to linear and applies the white scale, and forces
   `CompositeAlphaMode::Opaque` for a linear target.
6. The painter re-queries `display_hdr_info` at most twice a second for the
   root viewport on paint, updates the shared atomics, and logs value changes.
   It sets the restart flag when an SDR surface sees HDR headroom.
7. The clear alpha is forced to 1.0 on a linear target.

**Upgrading.** Re-apply the seven changes to a new upstream `egui-wgpu`, or
upstream them. The upstreamable shape is `SurfaceConfig` fields plus a
linear-target flag, reference-white scale and a live display-state handle; the
crate has no other Photon-specific edits. Then drop the patch entry and
`vendor/egui-wgpu` once the release carries the hook.

## egui-phosphor 0.14.0 — `vendor/egui-phosphor` (optional, `phosphor-icons`)

**Why.** The `phosphor-icons` feature swaps every chrome glyph from the
Fluent icon set to Phosphor (see `src/app/icons.rs`). The feature is off by
default; the Fluent set is the shipped look.

**The patch.** `vendor/egui-phosphor/Cargo.toml` carries one change against
the crates.io 0.14.0 manifest: `egui = { version = "0.37", default-features
= false }`. `src/`, `res/` and the licence files are upstream 0.14.0
unchanged.

**Upgrading.** When upstream accepts egui 0.37, bump the requirement, drop
the patch entry and the vendor directory, and re-run both configurations
(`env cargo test --release` and `--features phosphor-icons`).

## fluent-egui 0.1.1 — `vendor/fluent-egui`

**Why.** The `winui` widget library (Fluent 2 design system for egui) is
consumed as vendored source, not a crates.io dependency: upstream 0.1.1 is a
0.1.x single-maintainer crate, and Photon trims it to what it can use. The
vendored copy is a standalone crate patched via `[patch.crates-io]`.

**The trim.** Only `src/winui` is kept; upstream's eframe shell (`shell.rs`,
`lib.rs` demo wiring), `platform.rs`, `web.rs`, `gallery.rs`,
`gallery_settings.rs` and the Chinese (Noto Sans SC) font are removed. The
manifest drops eframe/glow/wgpu/winit entirely — deps are `egui 0.37`
(default-features off), `serde`, `serde_json`, `flate2`.

**Source deltas** (all mechanical except the last two):
1. egui-0.37 deprecation renames: `WidgetType::*` → `Role::*` variants
   (`Checkbox`→`CheckBox`, `SelectableLabel`→`Button`, `Other`→`Unknown`;
   `WidgetType` itself → `Role`), `Id::new` → `Id::unique` (verified
   behavior-identical — `Id::new` just calls `unique`), `Ui::id` →
   `scope_id`, `TextEdit::vertical_align(Align::Center)` →
   `align(Align2::CENTER_CENTER)`, `ComboBox<'_>` lifetime.
2. `easy.rs`: the `example`/`page_header` methods (gallery demo support) and
   their test call are removed.
3. `backdrop.rs` is reduced to the `BackdropKind` enum (the winit/Windows sync
   functions are gone; Photon sets no Mica/Acrylic).
4. `theme.rs`: the Windows font probing and Noto Sans SC install are removed;
   the icon-font block is extracted into `pub fn add_icon_font(&mut
   FontDefinitions)` (called by Photon's font loader). `install_system_fonts`
   stays `pub(crate)` for this crate's tests.
5. One upstream doctest bug fixed: `FluentButton::new("Save").accent()` →
   `FluentButton::accent("Save")` (the method is an associated constructor).
6. `widgets.rs` + `extended.rs` (Photon delta): the private `ui_palette`
   helpers derive their `FluentPalette` from the live egui `Visuals`
   (accent, text, control fills/borders, selection, semantic colors) so
   Fluent widgets follow the host application's palette; fields no Visual
   carries keep the Fluent per-mode defaults. Without this every Fluent
   widget rendered Fluent-constant grays regardless of theme.
7. `widgets.rs` `combo_option` (Photon delta): popup rows size to their
   content (never filling the popup) and follow the host's interact height
   instead of a fixed 32 px, so Fluent popup menus read like the host's
   other menus.
8. `icons.rs` (Photon additions): ten `FluentIcon` variants Photon's chrome
   uses and the enum lacked — `Crop, FitPage, Mouse, OpenPane, Document,
   Picture, Photo, ErrorBadge, Subtract, Library` — named/coded from
   IconsData.json, same code in both cfg arms, plus `pub fn text(self) ->
   String` (`Into<WidgetText>` for button text; egui has no `From<char>`).
   The full enum (all 65 variants, both arms) was verified against the
   decompressed font's cmap on 2026-10-25 (fontTools) — every codepoint is
   drawable; a Photon test keeps the added variants catalog-coded.
   CAVEAT (2026-10-25, visual): cmap membership does not mean correct shape —
   the CrossPlatform font fills many codepoints with unrelated glyphs
   (ChevronLeft draws a dotted line, FolderOpen a "1.8x", Warning a shield).
   Photon therefore resolves icons by catalog NAME and only uses names whose
   shapes were visually verified on the `icon_sheet` render check; left-
   pointing chevrons are mirrored `ChevronRight`s (TSTransform, scale −1).

**Upgrading.** Diff a new upstream `src/winui` against the vendored copy,
re-apply deltas 1–8, and re-run `env cargo test` inside `vendor/fluent-egui`
plus the root `env cargo test --release`. Upstream's own tests fail in
debug builds (epaint's dropped-TexturesDelta debug assertion in their
ctx-drawing tests); release — this repo's test mode — is green.
