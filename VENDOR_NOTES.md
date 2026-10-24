# Vendored forks

## egui-phosphor 0.14.0 — `vendor/egui-phosphor`

**Why.** Photon uses the Phosphor icon font through `egui_phosphor::add_to_fonts`
and its icon constants. The latest upstream release (0.14.0) declares
`egui = "0.36"`; Photon is on egui 0.37. The source is API-compatible, so the
vendored copy only raises the requirement.

**The patch.** `vendor/egui-phosphor/Cargo.toml` carries one change against the
crates.io 0.14.0 manifest: `egui = { version = "0.37", default-features = false }`.
`src/`, `res/` and the licence files are upstream 0.14.0 unchanged
(`FontData::from_static` still exists in 0.37).

**Upgrading.** When upstream publishes a release that accepts egui 0.37:
1. Bump the `egui-phosphor` requirement in the root `Cargo.toml`.
2. Delete the `egui-phosphor` entry from `[patch.crates-io]` and the
   `vendor/egui-phosphor` directory.
3. `env cargo check --release --all-targets`; confirm `cargo tree -p photon -i
   egui-phosphor` names the registry version (cargo warns if a patch is unused).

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

**Upgrading.** Diff a new upstream `src/winui` against the vendored copy,
re-apply deltas 1–5, and re-run `env cargo test` inside `vendor/fluent-egui`
plus the root `env cargo test --release`.
