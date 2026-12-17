# AGENTS.md

This file is a guide for AI coding agents working in this repository. It assumes the reader knows nothing about the project.

---

## 1. Project Overview

**Photon** (crate/binary name: `photon`) is a fast, hardware-accelerated image viewer and browser written in Rust. The product name is "Photon" even though the repository directory is named `PyImageBrowser` (a legacy name; there is no Python in this project).

Core philosophy: zero-latency paging through folders of images (tens of thousands of files), with the UI getting out of the way. The GUI is immediate-mode (`egui`) rendered on top of a `wgpu` surface; images are uploaded as GPU textures and drawn by Photon's own wgpu render pass (`src/render.rs` + `src/render/image.wgsl`) through an `egui_wgpu` paint callback — see §3, not by `egui`'s painter.

- **Language:** Rust 2024 edition. Toolchain used for development: Rust 1.99.0.
- **License:** MIT OR Apache-2.0.
- **Repository:** https://github.com/s-ilent/photon
- **Author note (from README):** As of 0.1.0, almost all code is AI-generated.

### Supported image formats

Formats recognized by the directory walker and the file dialog, from the single
source of truth `dir_walker::SUPPORTED_EXTENSIONS`:
`png`, `apng`, `jpg`, `jpeg`, `gif`, `bmp`, `tiff`, `tif`, `webp`, `dds`, `exr`,
`tga`, `pnm`, `pbm`, `pgm`, `ppm`, `pam`, `ico`, `cur`, `hdr`, `jxl`, `jxr`.

Most decoding is performed by the `image` crate (features enabled in `Cargo.toml`), which decodes everything to RGBA8 on the CPU before GPU upload. The format is decided by the file's **magic bytes** first (`image_loader::detect_format` sniffs `image`'s signature table), falling back to the extension when the content names nothing — TGA carries no header magic, so only its name can identify it — which also means a mislabeled file (PNG bytes under `.tga`, or the reverse) decodes as its real format. The animation stream opener (`open_animation`) keeps the extension-first `format_for` helper, for the same TGA reason. `.dds` files are the exception: `image_loader::load_dds` routes them through `image_dds`. When the device supports block-compressed textures (`Features::TEXTURE_COMPRESSION_BC`) and the image fits one texture, a BC1–BC7 DDS keeps its **compressed mip-0 surfaces** (`DecodedImage.format == DecodedFormat::Bc(kind)`) and uploads straight to a matching wgpu BC texture — no CPU decode (shader M3). Every other case (unsupported format, oversize, or a device without the feature) falls back to decoding **every layer** to RGBA8 — cubemap faces in DirectX order (+X, -X, +Y, -Y, +Z, -Z) and texture-array entries (`DecodedImage.layers`, capped at 64 layers). `load_image` always returns RGBA8 for the batch/clipboard/save callers; only the loader worker uses `load_image_opts(.., DecodeOptions { allow_bc, max_dim })`. Each image also carries a `ColorSpace` (see "Colour space"). Images whose width or height exceed `device.limits().max_texture_dimension_2d` are chunked (RGBA8 only); a compressed image over the limit takes the CPU path so it can be chunked. Zero-extent images fail with an error overlay. `Plan.md`/`iced.md` are historical notes; the "compressed bytes straight to VRAM" vision is now real but only for the common case above.

**Animation (Roadmap §2).** GIF, APNG and animated WebP decode through `image`'s `AnimationDecoder` (`GifDecoder`, `PngDecoder::apng()`, `WebPDecoder`) into `DecodedImage.frames: Vec<Frame>` — the page axis above the existing layer axis. JPEG XL animation uses a separate `JxlAnimationSource` backend inside `AnimationStream`: `animation_path` checks the JXL header, `open_jxl_animation` builds a displayed-keyframe list (reference and LF keyframes are skipped), and each keyframe is rendered on demand with its TPS-scaled `duration` as the delay. SDR frames stay RGBA8; PQ/HLG frames stay `Float16`/`Pq` and linear scRGB frames `Float16`/`Scrgb`, so HDR animation goes through the same render path as a still. A cached animated JXL is its still frame 0, so `request_current` detects it with `jxl_has_animation` and starts the active animation load. The JXL stream parses the whole file to enumerate frames, an accepted exception to the folder policy below. A still image is one frame with one layer, DDS is one frame with N layers, and an animation is N frames with one layer each. **Folder policy: only the playing animation is ever parsed past its first frame.** Preloads of animation files decode frame 0 only, and that single frame is the one animation image the texture cache ever holds (`insert_cached_image` admits animations only when `animation_incomplete()`); navigating to it shows frame 0 instantly and starts the active load. Playback runs on a **dedicated animation worker**, separate from the image-loader queue, so navigation never queues behind a decode and vice versa; `load_image` routes active animation paths there and `open_animation_session` forwards same-extension stills (plain PNG, still WebP) back to the loader queue. The worker decodes on demand: each `WorkerMessage::AnimationFetch { target, generation }` produces exactly the requested frame as a single-frame `RenderImage` (`LoadResult::AnimationFrame`, `window_start == index`), restarting the sequential decoder for requests behind the frontier, skipping requests whose `generation` a newer seek made pointless, and reporting `LoadResult::AnimationEnd` with the true total past the end. `AnimationStream::set_limited(false)` lifts the one-shot 512-frame/256 MiB caps for the session (they still bound eager/CPU decodes). Playback (`app/animation.rs`) keeps a **dynamically sized lookahead**: the main thread requests up to `ANIMATION_LOOKAHEAD_MAX` (16) frames ahead, sized by a smoothed request→arrival latency (`animation_decode_ewma`) against the frame delay, so the decode thread stays saturated without over-buffering; decoded successors queue in `animation_ready` and swap in at their deadlines. `animation_total` is `None` until a decode reaches the stream's end (`N/…` in the info bar; the counter's tooltip shows the measured decode time and lookahead); JXL sets it from the header up front. The info bar's transport (prev / play-pause / next / counter) is pinned beside the mouse-mode readout and the counter reserves its widest rendering, right-aligned. Pixel edits are disabled while an animation is displayed, and Save writes the displayed frame with a `(frame N of M)` status note.

---

## 2. Build, Run, and Test Commands

Run in release mode — debug builds print a warning and image decoding is slow:

```bash
# Run with switches and/or a folder/file path argument (--help lists them all)
cargo run --release -- /path/to/image/directory

# Build the optimized binary (output: target/release/photon)
cargo build --release

# Run the (small) test suite
cargo test --release

# Lint
cargo clippy --release
```

There is no separate workspace; `Cargo.toml` is a single binary package. `dist-workspace.toml` exists only to configure `cargo-dist` for releases and marks `cargo:.` as a workspace member for that tool.

### Release profile (`Cargo.toml`)

```toml
[profile.release]
opt-level = 3
lto = true
codegen-units = 1
strip = true

[profile.dist]
inherits = "release"
lto = "thin"
```

### Release / CI

Releases are driven by `cargo-dist` (v0.32.0) via `.github/workflows/release.yml`, triggered by pushing a SemVer-looking git tag (e.g. `v0.1.0`). CI builds for `aarch64-apple-darwin`, `x86_64-apple-darwin`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-gnu`, and `x86_64-pc-windows-msvc`, and produces a shell installer. Do not edit `release.yml` by hand — it is autogenerated by `cargo-dist`.

---

## 3. Architecture and Module Layout

All source lives under `src/`. The binary entry point is `src/main.rs`.

```
src/
├── main.rs              # Entry point. `fn main()` bootstrap + `impl eframe::App` (menu bar + panels, delegates bodies to ui/ and dispatches commands).
├── input.rs             # Shortcut scanner: `take_commands(ctx, bindings)` reads the passed binding table off egui input (incl. the Ctrl+C/V command-event gotcha) + `take_pasted_image` for `Event::PasteImage`.
├── commands.rs          # Command registry (Roadmap §1): `Command` enum, `MenuGroup`, `default_bindings()`/`effective_bindings()` + the shortcut-text/override helpers, `PhotonApp::run_command()`/`command_enabled()` — the single key→action table; the File/Edit/Image/View menu bar iterates `Command::all()` by group (taxonomy: UI-DESIGN.md).
├── ui.rs                # Module root for the ui/ submodule.
├── app.rs               # PhotonApp state struct + shared types (Priority, WorkerMessage, LoadResult, StatusOverlay, SaveStatus, MouseMode, SortMode, ZoomReset, AppSettings). Module root for the app/ submodule.
├── dir_walker.rs        # DirWalker + `SUPPORTED_EXTENSIONS` (single source of truth for recognised formats; reused by the Open dialog): fast non-recursive (max_depth=1, non-hidden) scan of supported image files.
├── image_loader.rs      # load_image()/load_image_opts() -> DecodedImage: DDS via image_dds (kept BC-compressed when allowed; float/BC6H decoded to f32), EXR/HDR via into_rgba32f, JXL via jxl-oxide (SDR -> RGBA8, PQ/HLG -> Float16 + ColorSpace::Pq, linear float -> Float16 + ColorSpace::Scrgb, animation via JxlAnimationSource), JXR via jxr (8/16-bit -> RGBA8, float -> Float16 + ColorSpace::Scrgb), animation formats via AnimationDecoder into a frame axis, everything else via the image crate with Exif orientation applied at decode; content-based format detection (`detect_format`: magic-byte sniff, extension fallback) routes the decoder; DecodedFormat (Rgba8/Bc/Float16), BcKind, ColorSpace (Srgb/Linear/Scrgb/Pq), DecodeOptions/AnimationMode, Frame/AnimationInfo/LoopCount, DecodeError.
├── render.rs            # Image canvas render pass: WGSL pipeline, RGBA8 tile chunking / native BC upload, colour-space encode, DrawImageCallback (see "GPU / render pipeline") + the headless GPU test harness (`#[cfg(test)] mod gpu_tests`).
├── ui/
│   ├── toolbar.rs       # Top menu bar (File/Edit/Image/View, registry-driven) + toolbar panel body: a declarative button table dispatched through the same registry; tooltips carry binding-table shortcut hints.
│   ├── info_bar.rs      # Bottom info bar (index, filename, dimensions, zoom, save status, layer/face selector).
│   ├── sidebar.rs       # Left file-list sidebar (sort combo + virtualized rows).
│   ├── settings_window.rs # Preferences window (its own OS child window via show_viewport_immediate): master-detail categories — General / View / Shortcuts — with live-applied settings.
│   ├── batch_window.rs  # Batch Convert window (its own OS child window via show_viewport_immediate): file table, format/quality/folder, operation chain (incl. convolution filters), recipe text in/out, non-blocking run, determinate progress + per-file status.
│   ├── info_window.rs   # Image Information window (native viewport): File/Image/Metadata rows from the probe + the Exif tag table; background probe with automatic re-probe on target change.
│   ├── metrics.rs       # The one metrics vocabulary: control height, paddings, radii, column widths.
│   ├── widgets.rs       # Token-drawn keycaps, info-bar chips, the Fluent-language checkbox (wrapping, style-font), combo popup rows, icon buttons and the shared slider.
│   └── overlay.rs       # Centre-screen status overlay (spinner / error / unsupported) + loading text.
└── app/
    ├── animation.rs     # Animation playback clock (Roadmap §2): effective_delay + pure `advance` (delays, finite/infinite loops, truncation, stall backlog), play/pause/step, and `tick_animation` scheduling `request_repaint_after`.
    ├── loader.rs        # Worker thread (decode + GPU tile upload), LRU texture cache, speculative neighbor preload (first frame only), animation upgrade, directory load + watcher, sorting.
    ├── mouse_map.rs     # Gesture → action mapping behind the mouse presets (Roadmap §10): MouseGesture/MouseAction/MousePreset(s), per-gesture allowed actions, config fallback.
    ├── canvas.rs        # Image workspace: zoom/pan/selection drawing, checkerboard background, input handling per mouse mode.
    ├── view.rs          # Fit/zoom geometry (Roadmap §3): FitMode, FitWindow, fit_window_target (image + chrome, per-axis clamped to the monitor so an oversize image still grows the window as far as the screen allows, floored at the derived minimum window; None only for `DontFit`/degenerate input), fit_window_size, fit_zoom, canvas_for_window, zoom_limits (adaptive, image-derived), zoom_to_fill, zoom_to_desktop, centered_window_pos, ZoomLock, image_pixel_at, html_hex, tile_offsets. All wired into canvas/info bar/Settings/View menu. Window recentring sends OuterPosition, which Wayland compositors ignore (it works on X11/Windows/macOS).
    ├── settings.rs      # AppSettings + Appearance + PaletteFamily + SortMode + ZoomReset (split out of app.rs), re-exported from app.rs so paths are unchanged.
    ├── batch.rs         # Batch conversion engine (Roadmap §5): SaveOptions (incl. preserve_metadata), OutputFormat, ConversionJob, convert_file/run_batch(_with_progress) (`rayon` par_iter driver). Driven by the Batch Convert window; ops come from `image_op`.
    ├── image_op.rs      # The shared operation vocabulary (Roadmap §1): ImageOp (directional rotates, flips, grayscale/negative, Resize{w,h,filter}, Filter, Crop-as-margins), apply(), ResampleFilter/FilterKind/convolve, and the Appendix-B text form (to_cli/from_cli, recipe_text/parse_recipe) shared by batch recipes and the CLI.
    ├── cli.rs           # The chainable command line (Roadmap §10): --switch argv parsing into a launch (op chain, playlist paths, --save target with pre-flight), the usage text, and check_cli_launch (applies the chain + save once the first image displays).
    ├── image_info.rs    # Headers-only metadata probe behind the Image Information window (Roadmap §9): one decoder parse yields format, colour depth, alpha and the raw Exif/ICC/XMP/IPTC blocks; read_blocks() feeds save-time preservation. Format detection sniffs the magic bytes (`image_loader::detect_format`), so a lying extension probes as its real format; DDS content takes its own image_dds header branch.
    ├── icc.rs           # Display-side ICC colour management (Roadmap §9): qcms maps a 33³ RGB grid from the embedded profile to sRGB, alpha 255, one transform per LUT. IccCache (per loader thread, keyed by ICC block hash) serves repeated profiles; a 2³ identity cube covers no-profile images.
    ├── metadata.rs      # Save-time metadata injection (Roadmap §9): MetadataBlocks + byte-level splice into encoded JPEG (APP1 Exif/XMP, APP13 IPTC, APP2 ICC chunked at 65519 bytes) and PNG (eXIf, iTXt, iCCP with exact CRCs). Sanitises the copied Exif: Orientation→1, thumbnail IFD orphaned, PixelX/YDimension→saved size. Other containers are a no-op.
    ├── exif.rs          # Exif tag rows (kamadak-exif) from the raw block: IFD/tag/value, capped, malformed blocks yield none.
    ├── edit.rs          # Interactive editing buffers + bounded whole-image undo (Roadmap §4): Rgba (the single transform implementation: rotate/flip/crop/grayscale/negative) + CropRect + UndoStack. Pure; driven from canvas.rs via image_op.
    ├── clipboard.rs     # Copy (with optional crop from selection) and paste via arboard; current_rgba() source of truth for displayed bytes.
    ├── config.rs        # Settings persistence: config.ron via serde + RON, config dir via the directories crate.
    ├── saver.rs         # Save / Save Selection As: rfd save-as dialog, background encode, metadata re-injection from the source file (optional), bottom-bar status feedback.
    └── theme.rs         # Palette families (5 families, light/dark variants), system-font loading (native-theme) + the vendored Fluent icon font.
```

### Key types and enums (in `src/app.rs` and `src/app/settings.rs`)

- `PhotonApp` — the central state struct (texture cache, worker channels, zoom/pan/selection, settings, GPU device/queue/render_state handles). Fields are `pub(crate)` and methods are `pub(crate)`; the crate is a binary, so there is no public API.
- `Priority::{Active, Preload}` — worker request priority. `Active` is the image the user is currently viewing; `Preload` is the speculative neighbor load.
- `WorkerMessage::{Load(LoadRequest), Paste { rgba, width, height }}` — messages sent to the loader worker thread.
- `LoadResult::{Loaded, Failed}` — worker results. `Loaded` carries the `TextureView`, dimensions, and the decoded `rgba` for `Active`/`Paste` results (`None` for `Preload`, so the bounded result channel doesn't pin several full-size buffers). `Failed` carries an `is_format_error` flag that selects `StatusOverlay::UnsupportedFormat` vs `Error`.
- `StatusOverlay::{NoImages, Loading(String), Error(String), UnsupportedFormat(String)}` — center-screen overlay states; loader failures for the active target land in `PhotonApp::error_overlay` (cleared on navigation/paste/dir load).
- `SaveStatus` — transient bottom-bar message for save success/failure (set by `app/saver.rs`, polled via `check_save_status`).
- `MouseMode::{Browse, Navigate, Select}` — cycles with Tab/Backslash and selects one of the three mouse presets (`MousePreset`, `app/mouse_map.rs`); the canvas resolves each gesture through it.
- `SortMode` — six modes (alphabetical, alphabetical desc, date modified newest/oldest, file size largest/smallest). Applied to `self.images` in `sort_images`.
- `AppSettings` (in `app/settings.rs`) — user-facing settings exposed in the Settings window (appearance, palette family, font size, scale-to-fit, sharp scaling, checkerboard background, tile-repeat, zoom-reset, fit mode, fit window, lock zoom, display-side ICC conversion, preserve metadata when saving, opt-in folder watching default off, sort mode), plus persisted layout state not shown there: sidebar width and open flag, and the Preferences / Image Information / Convert open flags. Re-exported from `app.rs`.

### Runtime architecture (concurrency model)

There are four background threads plus the main (render) thread, connected by `std::sync::mpsc` channels:

1. **Directory walker thread** (`load_directory` in `app/loader.rs`): spawned when a folder is opened, builds a `Vec<PathBuf>` via `DirWalker`, sorts it, sends the result back on a channel. The main thread polls it in `check_dir_load_complete` each frame.
2. **Directory watcher thread** (also `load_directory`, **opt-in** via `settings.watch_folder`, default off): a `notify-debouncer-full` watcher (non-recursive, 500ms debounce) that re-walks the directory on changes and sends fresh listings on its own channel (`check_dir_watch` → `apply_dir_refresh`). It runs only while the setting is on; `sync_dir_watch` starts it when enabled for the open folder and stops it when disabled, so no watcher thread exists by default. Refreshes preserve the user's place: the displayed image stays selected by path and is **not reloaded unless its mtime changed on disk** (then the stale cache entry is freed and re-requested). A replaced watcher stops the old thread via a dropped stop-sender; refreshes are skipped while the initial walk is in flight and ignored when the listing is unchanged.
3. **Image loader worker thread** (`init_worker` in `app/loader.rs`): long-lived thread that owns a clone of the wgpu `Device`/`Queue`. It receives `WorkerMessage`s on a channel, maintains a `VecDeque` of pending requests, drops stale `Active` requests that don't match the current target id, and prioritizes `Active`/`Paste`/`AnimationFetch` over `Preload`. An active file goes through `start_animation` when its sniffed content can carry animation (the format is detected from the bytes — `image_loader::detect_format` — so a lying extension still routes correctly): it opens an `AnimationSession`, uploads the first window and sends it as `LoadResult::Loaded`; later `AnimationFetch` messages build `LoadResult::AnimationWindow`s from the same decoder, discarding frames outside the window. Everything else uses `load_image_opts` with `allow_bc` set from `device.features().contains(TEXTURE_COMPRESSION_BC)` and an `animation` mode (first frame only for `Preload`; `AllFrames` for one-shot callers), uploads every frame/layer (RGBA8 or half-float chunked, or one BC texture), and sends `LoadResult::Loaded` on a `sync_channel(5)`. **Only 8-bit RGBA frames hand their bytes back** in `Loaded.rgba`/`AnimationWindow.rgba` (indexed frame → layer); a compressed or half-float layer sends `None`, so `current_rgba` re-decodes from disk for copy/save/edit (and the pixel readout is hidden for a BC-viewed DDS). Zero-extent images fail with `LoadResult::Failed`. Non-target results are cached but never displayed; a stale stream's first frame is dropped instead of overwriting a complete cache entry.
4. **Animation worker thread** (also `init_worker` in `app/loader.rs`): a dedicated decode thread separate from the image-loader queue, so animated playback and navigation never queue behind each other. `AnimationFetch` requests move the session's decoder to the requested frame and return exactly the requested frame as `LoadResult::AnimationFrame`; a fetch past the stream's end reports `LoadResult::AnimationEnd` (with the stream's total). The main thread's `apply_animation_window` aligns the fetched frame to `current_frame`.
5. **Main render thread** (`check_load_complete` in `app/loader.rs`): each frame drains the result channel, inserts into the LRU texture cache (capacity 24, plus the animated-frame byte budget), and updates the displayed image if this was the active target. `apply_animation_window` verifies the request id, replaces the resident window in the display/cache, aligns `current_frame` to the fetched target, and restarts the frame delay; a retained first window serves as the loop anchor. A newly displayed animation starts its clock when `settings.animate_images` is on. Failed loads for the active target set `error_overlay`; a failed animation upgrade keeps the first frame already on screen. `check_dir_load_complete`, `check_dir_watch`, `tick_animation`, and `check_save_status` run each frame the same way.

`request_current` always issues an `Active` load for the current index and `Preload` loads for `images[current±1]`, skipping anything already in the texture cache. A cached image whose animation is `incomplete` is shown first and upgraded with an `Active` load; a complete one starts playback. The `latest_req_id` atomic counter lets the worker discard superseded `Active` requests when the user navigates quickly. `PhotonApp::active_rgba` keeps the active image's decoded bytes (frame → layer) so copy/save don't re-decode from disk; it is cleared whenever the target changes and on cache-hit loads (which never pass through the worker — `current_rgba` falls back to an all-frames re-decode then).

Zoom/pan reset on image switch per the configured `ZoomReset` setting (`always` / `dimension_change` / `never`, default `dimension_change`) — see the tests in `app/loader.rs`. All settings persist to `config.ron` (serde + RON, `#[serde(default)]` so partial files load; directory from the `directories` crate, overridable with `PHOTON_CONFIG_DIR`). This includes the layout state: the sidebar width (clamped to 200..=half the window when applied; a resize is captured on drag end, so dragging does not rewrite the file per frame) and open flag, and the open flags of the Preferences, Image Information, and Batch Convert windows. Settings are rewritten only when they actually change, so hand edits survive while nothing is touched.

Viewer concurrency is raw `std::thread` + `mpsc`; the batch engine additionally uses `rayon`'s `par_iter`. The previously-listed unused dependencies (`tokio`, `chrono`, `parking_lot`, `bytemuck`, `thiserror`) have been removed from `Cargo.toml` (roadmap entries for reintroducing each live in `Todo.md`). Current extras: `image_dds` (DDS decode), `jxl-oxide` (JPEG XL decode; pure Rust, `moxcms` for ICC), `jxr` (JPEG XR decode; pure Rust, CPU), `jxl-encoder` (optional `jxl-encode` feature; JPEG XL output, AGPL — never in release artifacts), `serde`/`ron` (config), `directories` (config dir), `log`/`env_logger` (diagnostics), `egui-phosphor` (**vendored** at `vendor/egui-phosphor`; the default chrome icon set — `--no-default-features` swaps to the Fluent icon set), `fluent-egui` (Fluent 2 widget library, **vendored trimmed** to its `winui` module at `vendor/fluent-egui` via `[patch.crates-io]` — see `VENDOR_NOTES.md`; supplies the whole Fluent control set, the icon font + `FluentIcon` catalog, and the Fluent palette family; its `ui_palette` delta makes every Fluent widget follow the live egui Visuals), `egui-wgpu` (**vendored** at `vendor/egui-wgpu` via `[patch.crates-io]`: the 0.37 HDR-surface hook, see `VENDOR_NOTES.md`), `native-theme` (live OS theme colours behind the System palette family — `native` feature — and system UI font resolution — `system-fonts` feature; dark/light detection beyond that still comes from `ctx.system_theme()`), `notify-debouncer-full` (directory watching), `rayon` (batch parallelism), `half` (f16/HDR buffers), `jiff` (dates in Image Information), `humansize` (file sizes), `kamadak-exif` (Exif tag panel), `pollster` (dev-only; drives the async wgpu calls in the GPU tests), `shellexpand` (`~`/`$VAR` expansion in command-line paths), `egui_extras` (TableBuilder — the Batch Convert file and operation tables), `flate2` (zlib for the PNG iCCP metadata chunk), `qcms` (MIT, pure Rust; ICC profile transforms for the display LUT). `egui-winit` is the stock crates.io release: since 0.37 it emits `egui::Event::PasteImage` when Ctrl+V finds no text on the clipboard, which Photon handles itself (no fork needed).

### GPU / render pipeline

The image canvas draws through a **custom wgpu render pass** (`src/render.rs` + `src/render/image.wgsl`), not egui's `painter.image`: a WGSL pipeline built at startup against the surface's format (`RenderState::target_format`), registered in `renderer.callback_resources`, drawing the displayed frame's **tiles** with a per-frame uniform (viewport transform, tint, sharp-sampling flag). The **loader worker** builds the GPU-resident `RenderImage` (`frames: Vec<Arc<RenderFrame>> → layers → tiles` with bind groups and vertex quads) using the same bind group layouts cloned from `PhotonApp::image_renderer` — bind groups must be created from the *same layout objects* the pipeline uses. `FrameUploader` owns one LUT view and uploads frames against it, so streamed chunks share the already-uploaded frame textures; `DrawImageCallback` carries a `frame` and a `layer` index, and playback changes only `frame`, so no upload or shader change is involved. Images larger than the GPU's `max_texture_dimension_2d` are chunked (`render::chunk_grid`) and reassembled in image space; only zero-extent images fail to load. Each tile quad carries two vertex attributes: an **image-global uv** for the screen position and a **tile-local 0..1 uv** for every texture sample and derivative (tile textures are tile-sized, so the sample path must never use the global uv).

The device requests `max_texture_dimension_2d` of 16384, clamped to what the adapter supports, and `TEXTURE_COMPRESSION_BC` where supported (the `WgpuSetupCreateNew::device_descriptor` callback in `main.rs`). Tile textures are `Rgba8Unorm` for decoded pixels, or a **non-sRGB BC format** (`Bc1RgbaUnorm`…`Bc7RgbaUnorm`) for a natively-uploaded DDS; a BC layer is a single texture (no chunking) uploaded with `bytes_per_row = block_copy_size * ceil(width/4)`. **Sampling is a shader decision**: there is exactly ONE sampler and it is **linear** — a nearest sampler must **never** be created or bound. Sharp/pixel scaling is done in `image.wgsl` by snapping the sample coordinate to the texel centre (`sharp_sample_uv`, filter box from `fwidth`), so the linear sampler returns the exact texel. **Minification uses shader-based supersampling and no mip chain** (`mip_level_count` stays 1): once the footprint exceeds one texel, the shader averages 2×2 to 4×4 bilinear level-0 taps spread over that footprint (the article's rotated grid at K=2, a centred grid above), fades the offsets out at ≤1:1, and averages in linear light before tonemap/encode/tint. The magnified `sharp` path remains the single exact-texel tap.

**Colour space.** Every image carries a `ColorSpace` (`Srgb`/`Linear`/`Scrgb`/`Pq`) on `DecodedImage`, `RenderImage`, and `PhotonApp::current_color_space` (shown in the info bar). Photon's canvas is a **display/gamma-space pass** — egui prefers a non-sRGB surface and its shader emits sRGB-encoded values with no conversion — so an sRGB image is uploaded to a **non-sRGB** texture and drawn as-is, while a **linear** image (non-sRGB BC/uncompressed DDS) is encoded to display space in `image.wgsl` (`gamma_from_linear_rgb`, driven by the `Globals::linear_source` uniform) before tint. `Scrgb` is linear 1.0=80 nits (HDR captures); `Pq` is decoded to linear in the shader first. Do not switch tiles to `*UnormSrgb` variants: the hardware would linearise on sample and the gamma-space pass would then be wrong.

**Ignore Transparency.** The View toggle (menu, toolbar, Preferences → View) forces the drawn alpha to 1.0 in `image.wgsl` (`Globals::alpha_opaque`), so a transparent image shows its colour over the canvas instead of the background/checkerboard. Display-only: `current_rgba` still returns the real pixels for copy and save. Covered by a GPU test that draws a half-alpha source with the flag on and off.

**HDR (shader M4).** EXR/HDR and float/BC6H DDS decode to half-float (`DecodedFormat::Float16`, packed LE `f16`, `Rgba16Float` textures — filterable in core WebGPU with no device feature, so no capability branch) and keep values above 1.0. `RenderImage.hdr` drives `Globals::hdr_source`; a float source is **exposed and tonemapped** (`rgb*exp2(exposure)` then the selected Reinhard, ACES or Hable curve, exposure in EV from `settings.exposure`) before the same display encode. An 8-bit linear source is gamma-encoded only (no tonemap); an sRGB source passes through. The info bar shows the colour space and an `HDR` chip. Copy/save of an HDR image still re-decode to 8-bit via `load_image` (out of scope so far).

**JPEG XL.** `jxl-oxide` (pure Rust, MIT/Apache) decodes `.jxl` stills through
`image_loader::load_jxl`: SDR sources are requested as sRGB and return RGBA8,
PQ/HLG sources are requested as PQ/BT.2020 and return `Float16` with
`ColorSpace::Pq`. Linear float JXL (Steam/ReShade scRGB captures, where 1.0 is
80 nits) is detected by `FloatSample` + `tf == Linear`, requested as linear sRGB,
and returned as `Float16` + `ColorSpace::Scrgb`; `hdr_type()` alone misses it.
The shader applies the PQ EOTF and BT.2020→BT.709 matrix, desaturating
out-of-gamut 2020 colours toward the 709 luma, or passes scRGB through at its
80-nit reference. JXL animation is wired into `AnimationStream` through the
`JxlAnimationSource` backend described under "Animation". Metadata comes from the
container's Exif/XMP aux boxes plus the codestream ICC. `jxl-encode`
(non-default) adds lossless SDR and lossless PQ HDR output through
`jxl-encoder`; release binaries do not enable it (AGPL), see
`JXL-HDR-scope.md` §2.1.

**JPEG XR.** `jxr` (pure Rust, MIT/Apache, CPU only) decodes `.jxr` stills
through `image_loader::load_jxr`. Float16/Float32 sources are the scRGB
Windows Game Bar and NVIDIA App capture convention, where 1.0 is 80 nits; the
viewer keeps them as `Float16` + `ColorSpace::Scrgb`, and the non-viewer path
tonemaps them to RGBA8. Unsigned 8/16-bit sources decode to RGBA8 + `Srgb`.
`load_linear_f32` also handles JXR so HDR Save works on a capture. JXR
orientation is applied by the decoder. Limits: unsigned HDR10/PQ JXR is
treated as SDR, the embedded ICC profile is exposed by the probe but not
applied to the canvas, and JPEG XR has no encoder path.

**HDR presentation.** `Settings -> View -> HDR output` defaults to **Auto**:
the surface requests `Rgba16Float` + `ExtendedSrgbLinear` when the display
reports HDR headroom above 1.0 and the adapter supports the pair. `Off` forces
SDR for compatibility; `On` forces scRGB for testing or a display that reports
itself incorrectly. The choice is made at startup through the vendored
`egui-wgpu` `SurfaceConfig.hdr` hook. `RenderState.linear_framebuffer` makes
the egui shader write linear light; the image shader skips the SDR curve, applies
exposure, and soft-clips at the display headroom. Windows scRGB defines 1.0 as
80 nits, so SDR-white-relative output is scaled by `sdr_white_nits / 80`
(423/80 = 5.29 on the test display). scRGB sources use their native 80-nit
scale; PQ nets to `nits / 80`. The surface is opaque and Mica is disabled
while HDR is active. Falls back to the SDR path when the display is SDR or the
surface lacks the pair. The painter re-queries the SDR white level and headroom
at most twice a second while the linear surface is active, so the UI and image
shaders follow SDR-white and headroom changes. The surface format is fixed at
startup: an SDR surface that sees HDR turn on shows a `Restart for HDR` chip,
and changing the mode needs a restart.

**ICC colour management (Roadmap §9).** `AppSettings.apply_icc` (default on, Preferences → View) converts the *screen* through an embedded RGB ICC profile; pixels, copy, and save stay in the source colour space. For an 8-bit sRGB source the loader worker reads the raw block with `image_info::read_blocks`, builds a 33³ RGBA8 LUT from the profile to sRGB in one `qcms` RGB8 transform (`app/icc.rs`, cached per ICC hash in the loader thread), and passes it on `DecodedImage.icc_lut` → `build_render_image`. Each image uploads one `Rgba8Unorm` `texture_3d` (mip level 1) and binds it at binding 2 of every tile bind group; the shader samples it with the **same linear sampler** and applies `rgb = lut(rgb)` after the encode/tonemap branches and before the tint, gated by `Globals::icc`. Images without a usable profile, BC textures, and linear/HDR sources bind a 2³ identity cube with `RenderImage.has_profile` false, so the flag never turns on for them; the binding is always valid. Toggling the setting only changes the uniform, so the screen updates live. Save-side is deliberately faithful: saved files keep the original encoded pixels **and** the ICC profile (metadata preservation), not sRGB-converted bytes. Deferred: 16-bit LUTs, non-RGB profiles, untagged-input and output-profile choices.

**GOTCHA — `callback_resources` is a TypeId-keyed map.** The renderer state must be registered/fetched through `ImageRendererState::insert_into` / `from_resources` (which name the `Arc<ImageRendererState>` key in one place). A raw `resources.get::<T>()` with a type that doesn't match what was inserted returns `None` — and because both `prepare` and `paint` bail on `None`, the **whole canvas silently draws nothing** (checkerboard only, no error). Always go through the helpers.

GPU lifetime is **wgpu refcounting**: the cache and `PhotonApp::displayed_image` hold `Arc<RenderImage>`, and dropping the last reference (including in-flight frames, which wgpu tracks) frees the resources. There is no manual `free_texture` bookkeeping — do not reintroduce it. egui's `TextureId` registration is no longer used for the image canvas.

**Filters**: convolution/effect filters are intended to move to a `wgpu` compute pass (`Roadmap.md` §5b), but the **CPU implementations are the retained fallback** — core functions must work without a GPU, so do not delete the CPU path, and resampling (resize) stays CPU. The `app/batch.rs` CPU engine covers the cheap chain steps (format, resize, rotate/flip, grayscale/negative).

### Mouse modes and input

Each mouse mode is a **preset of a gesture → action mapping** (`app/mouse_map.rs`): left/middle/right drag, wheel up/down and double-click each resolve through the active preset to one action. Drag gestures offer Pan / Select region / None; wheel gestures offer Zoom in / Zoom out / Previous image / Next image / None; double-click offers Fit image / Actual size / Toggle fullscreen / Next image / None. Tab/Backslash cycles the presets (the bottom bar shows the active preset's name). Settings → Mouse edits the active preset and can reset it; the whole mapping persists as `mouse_presets` in `config.ron`, and a missing, unknown or disallowed entry falls back to that preset's default for the gesture.

- **Browse** (default): any drag pans; wheel up/down zooms (log-scale, around the cursor, limits derived from the image/viewport); double-click does nothing. Files/folders can be drag-and-dropped onto the window to open them (`open_path`, shared with the Open dialog) — **X11 and Windows/macOS only**: winit's Wayland backend has no file drop support, so on Wayland the drop is a no-op.
- **Navigate**: wheel up/down steps previous/next (30-point accumulator threshold); middle drag pans; the other drags do nothing.
- **Select**: left drag draws a box in screen space, converted to image space via the current scale/pan; the box is used by `copy_to_clipboard` to crop the copied image. Wheel up/down zooms.

### Custom font and theme

Photon embeds no UI font. `PhotonApp::load_fonts` (theme.rs) builds the font stack at startup: the OS UI font resolved through `native-theme` (the OS-configured face — KDE `kdeglobals` general font, SF Pro on macOS, Segoe UI on Windows — with fontconfig's `sans-serif` substitute as the second try; a failed resolution silently falls back to egui's bundled fonts, which must stay in the chain because egui 0.37 panics on glyphs no font can draw), egui's defaults, and the vendored Fluent icon font (`fluent_egui::winui::add_icon_font`). `AppSettings` carries two independent theme settings: `appearance` (Dark / Light / Follow system) and `palette` family (Dracula / Solarized / Nord / System / Fluent). Every family supplies a light and a dark variant; **System reads the live OS theme** (KDE `kdeglobals` / GNOME portal / macOS / Windows, via `app/system_theme.rs`) at startup and on OS theme flips, with the bundled Breeze constants as the fallback when no reader answers (`theme::Palette`, 12 named tokens); the appearance selects the variant, and Follow system re-applies on OS theme changes (unknown falls back to dark). There is one chrome for every palette: egui's default spacing, 2 px widget and 6 px window/menu radii. UI code reads colours through `theme::palette(ctx)`. Font size is adjustable in Settings and re-applies the active theme. `src/ui/widgets.rs` holds the token-drawn keycap and chip widgets.

---

## 4. Keyboard Shortcuts

Defined in `src/commands.rs` (`default_bindings()`) via `egui::KeyboardShortcut` and `Modifiers::COMMAND` (Cmd on macOS, Ctrl elsewhere); `src/main.rs` only dispatches the results through `input::take_commands`:

| Action | Shortcut |
| --- | --- |
| Open file/folder | `Cmd/Ctrl + O` (also the "Open" button) |
| Save as… | `Cmd/Ctrl + S` (save-as dialog; "Save Selection As…" is a button and File-menu item, enabled with a selection in Select mode) |
| Copy (or crop-copy if a selection exists) | `Cmd/Ctrl + C` |
| Paste image | `Cmd/Ctrl + V` |
| Next image | `Space` / `Right Arrow` |
| Previous image | `Backspace` / `Left Arrow` |
| Cycle mouse mode | `Tab` / `Backslash` |
| Toggle fullscreen | `F11` |
| Image Information | `Cmd/Ctrl + I` (also the File menu) |
| Undo / redo edit | `Cmd/Ctrl + Z` / `Cmd/Ctrl + Shift + Z` |

Every shortcut is user-rebindable (Roadmap §10): Settings → Shortcuts captures a key (Esc cancels; a conflict auto-unbinds the previous holder, last wins; Clear/Reset All) and the deltas persist to `config.ron` as `shortcut_overrides`, applied over `default_bindings()` into `PhotonApp::bindings` at startup and rebuilt on every change. Menus and toolbar tooltips read the live table. Copy/Paste always answer `Cmd/Ctrl + C/V` — egui-winit rewrites those keys into command events before Photon sees them — so rebinding manages the extra raw-key binding, and the capture UI maps the rewritten events back to shortcuts.

Icon glyphs always draw in their own font family (`app::icons::font_id`): a PUA codepoint resolved through the proportional chain can land in a CJK-capable system UI font that maps the same range to unrelated glyphs.

The File/Edit/Image/View menu bar and the toolbar panel (both in `ui/toolbar.rs`) are driven by the registry: every `Command` is listed under its `MenuGroup` with its `command_enabled()` state, so the menus are the discoverable home for the pixel-edit ops (under Image), the tool windows (Convert…, Image Information…, Settings…), Save Selection As…, and the runtime-only View actions (Lock Zoom, Fit Window to Image, Centre Window, Zoom to Desktop) that are not registry commands. The toolbar renders from a declarative button table (`TOOLS_LEFT`/`TOOLS_RIGHT`) through the same dispatch; a toolbar button *is* a command with an icon. Which command belongs in which menu is decided by the placement rules in `UI-DESIGN.md` §2 — files/tool windows → File, history/clipboard → Edit, pixels → Image, viewport/app state → View.

GOTCHA: egui-winit rewrites `Cmd/Ctrl+C`, `V`, and `X` into `egui::Event::Copy`/`Paste`/`Cut` at the input layer; when the text read succeeds, the key event never exists. With no usable text on the clipboard it emits `egui::Event::PasteImage(Arc<ColorImage>)` instead (0.37). Copy/paste are therefore dispatched from those command events, with the registry's raw-key fallback rows in `take_commands` (`src/input.rs`) covering backends that don't rewrite. `take_pasted_image` consumes `PasteImage` and `PhotonApp::paste_color_image` converts it to straight RGBA8 (`app/clipboard.rs::color_image_to_rgba`) and sends the existing `WorkerMessage::Paste`; the toolbar/menu Paste command still reads arboard directly. If a TextEdit is ever added, it will not see Ctrl+V for text — handle it there deliberately.

---

## 5. Testing

The suite lives beside the code it tests (all pure-CPU except the GPU harness in `render.rs`):

- `commands.rs` — registry invariants: every `Command` has ≥1 binding row, the table names only known commands, `cli_name`s are unique and non-empty, no duplicate key binding, Copy/Paste carry their raw-key fallbacks, `command_enabled()` gating (undo/redo/crop/edit/Save/selection disabled without history/selection/image), the Image Information command toggling the window, the menu presentation invariants (groups contiguous in `Command::all()`, every group populated, no section separator opening a menu), toolbar window toggles, shortcut hints rendered from the passed binding table, the shortcut-text round-trips, and the rebinding mechanics (`apply_binding_change` incl. conflict auto-unbind, `binding_overrides` ↔ `effective_bindings` round-trip).
- `app/cli.rs` — argv parsing (interleaved ordering, `=`/`--` forms, unknown-switch errors, `--save` pre-flight, `~`/`$VAR` expansion) and the launch sequencing (ops + save apply once the first image displays, dropped when that load fails).
- `input.rs` — `take_commands` dispatch: clipboard command events (`Event::Copy`/`Paste`), Ctrl+C/V key fallbacks, `PasteImage` consumption, navigation/mode/fullscreen shortcuts, two-key dedup, and no false positives — run against a bare `egui::Context` fed synthetic `RawInput`.
- `image_loader.rs` — DDS roundtrip of an in-memory uncompressed RGBA8 DDS; a cubemap test asserting all six faces decode in file order (and `is_cubemap` is set); a DX10 3-layer array test; a no-Exif decode is byte-identical; an Exif `orientation=6` PNG fixture decodes with swapped dimensions and a rotation permutation (Roadmap §3); the native-BC path (compressed kept with `allow_bc` incl. byte length + colour space, RGBA8 without it, oversize fallback, legacy DXT1 → `Bc1`/`Srgb`, DXGI BC5 → `Bc5Unorm`/`Linear`); the float path (a `R32G32B32A32_Float` DDS round-trips exact `f16` values incl. >1.0, BC6H decodes to `Float16`, `allow_bc`/`max_dim` don't gate it); the colour-space/DXGI/f16 mapping helpers; the animation path (an in-memory 3-frame GIF yields frame count/delays/loop, `FirstFrameOnly` marks the preload incomplete, a single-frame GIF stays still, the `src/testdata/` APNG/WebP fixtures decode all frames, and the pull stream yields frames one at a time with a peek that distinguishes a still from an animation); plus `DecodeError::is_unsupported_format` classification (Roadmap §8); two committed JXL still fixtures (`src/testdata/tiny_sdr.jxl`, `tiny_pq.jxl`) plus an HLG fixture (`tiny_hlg.jxl`) decode in the default build — SDR to RGBA8, PQ to `Float16`/`Pq` for the viewer, HLG converted through the same PQ request, and RGBA8 for the copy/batch path; two committed JXR fixtures (`tiny_sdr.jxr`, `tiny_scrgb.jxr`) decode — unsigned to RGBA8, float to `Float16`/`Scrgb` with values above 1.0, and the float source tonemaps to RGBA8 for non-viewer callers; a three-frame JXL animation fixture (`tiny_anim.jxl`) streams its frames with TPS-scaled delays, a finite loop count and a still JXL rejected as an animation, and frame 1 decodes to SDR bytes for copy/save; the cache-hit path starts the animation upgrade for a preloaded animated JXL. HDR selection saving crops the f32 source and reuses the PQ encode path.
- `app/animation.rs` — the playback clock (Roadmap §2): delay clamping, frame advance at the delay boundary, waiting inside a long frame, infinite/finite loop counts, truncation holding the last frame, a long stall dropping the backlog, a windowed first frame starting playback, a window starting away from zero advancing absolute indices, a fully resident animation wrapping in place, the window frontier requesting the next window, and the frontier holding instead of stopping.
- `app/view.rs` — fit/zoom geometry (Roadmap §3): each `FitMode`, `FitWindow` (don't / enlarge-if-smaller / always) and `fit_window_target`, which sizes the window to image + chrome, clamped per axis to the monitor (an oversize image still resizes it), with the caller's derived minimum window as the floor, `canvas_for_window`, `centered_window_pos`, `zoom_to_desktop`, adaptive `zoom_limits`, zero-size guards, `clamp_to_limits`, `zoom_to_fill`, `ZoomLock`, plus the pixel-readout helpers (`image_pixel_at`, `html_hex`) and `tile_offsets`. Pure.
- `app/image_op.rs` — the operation vocabulary (Roadmap §1): every `ImageOp` applied to known buffers (rotate both directions, flip, grayscale luma, negative, resize incl. aspect, crop margins, chain order), the convolution `convolve` + `FilterKind`, `to_cli`/`from_cli`/`recipe_text`/`parse_recipe` round-trips and Appendix-B forms (case-insensitivity, rejected `%`/free-rotate/unknown switches).
- `app/image_info.rs` — the metadata probe (Roadmap §9): PNG (with and without an Exif block), JPEG, a DDS matrix (BC1/BC5/BC7/uncompressed → compression family, alpha, dimensions), JXR and JXL headers probed headers-only; HDR transfer (PQ/HLG/scRGB/Linear) and declared peak are reported for HDR sources, plus the colour-depth and size/date display helpers.
- `app/metadata.rs` — save-time preservation (Roadmap §9): JPEG segment framing (exact 16-bit lengths, APP1 Exif/XMP, APP13 Photoshop header, ICC chunks at 65519 bytes), PNG chunk CRCs (known-vector CRC test), `eXIf`/`iTXt`/`iCCP` placement before IDAT and zlib round-trip, no duplicate segments, oversized blocks dropped safely, unsupported containers untouched, Exif sanitisation in both TIFF byte orders (Orientation→1, thumbnail next-IFD orphaned, dimension tags rewritten, malformed blocks untouched), and saver round-trips for JPEG and PNG with preservation on/off. Pure except the tempfile round-trips.
- `app/icc.rs` — the display LUT builder (Roadmap §9): an sRGB profile is near-identity (±2/255 over the whole 33³ grid), a gamma-1.0 profile built with qcms maps mid-grey 128 to ~188 (measurably brighter than identity), the 2³ identity cube has the expected corners, every RGBA8 sample carries alpha 255, and an invalid ICC block yields no LUT.
- `app/exif.rs` — the tag panel: a synthetic little-endian TIFF block yields the expected Make/Orientation rows (kamadak's own renderings), and truncated/garbage blocks yield no rows without panicking.
- `app/batch.rs` — the conversion engine (Roadmap §5): `SaveOptions`, `OutputFormat::extension`, overwrite-skip (incl. `Ask` behaving as skip), `run_batch_with_progress` counting, metadata preservation through `convert_file` (on by default, off via `preserve_metadata`), HDR JXL output when the source is float (`preserve_hdr`), with the operation chain applied on the f32 buffer, and an end-to-end PNG→JPEG via `tempfile`. Pure/CPU.
- `app/edit.rs` — interactive edits (Roadmap §4): each rotation/flip on a known buffer, crop clamping, grayscale weights, negative, and undo/redo incl. bounded-capacity eviction. Pure.
- `ui/batch_window.rs` — pure helpers behind the Convert window (`build_jobs`, `status_label`, `summarize`, file-list dedup, resize-with-no-dims no-op, filter-choice mapping), plus the `table_probe` smoke test: the file table's header/row text reaches the paint list (no GPU, no colours).
- `render.rs` — tile `chunk_grid` math, the uniform struct's WGSL layout, `bc_texture_format` mapping, and the **GPU harness** (`gpu_tests`): the render pipeline builds on a live adapter, an image draws to an offscreen target (pixels read back), a hand-built BC1 texture uploads and samples correctly, a half-float HDR texture is exposed + tonemapped (and a +1 EV step measurably brightens it), the Reinhard, ACES and Hable modes produce different SDR bytes, a profile-carrying mid-grey image brightens only with the ICC flag on while a no-profile image is byte-identical either way, a two-frame image draws the requested frame's pixels, a linear-target draw writes linear values while the SDR path tonemaps, a PQ source decodes through the PQ EOTF and BT.2020→BT.709 matrix, out-of-gamut BT.2020 primaries desaturate to 709 without negative components, the SDR-white scale and the scRGB 80-nit SDR fallback map the expected bytes, and a compute dispatch round-trips — all skip when no adapter (the BC test also skips without `TEXTURE_COMPRESSION_BC`).
- `dir_walker.rs` — `is_supported_image` extension recognition (including the tga/pnm/ico/hdr additions) and `SUPPORTED_EXTENSIONS` is lowercase with no duplicates.
- `app/clipboard.rs` — three `crop_rgba` tests (empty rect, single pixel, clamping) and a `current_rgba` test for following the displayed layer.
- `app/saver.rs` — PNG and JPEG encoders write decodable files (JPEG drops alpha), and `encode_to_path` carries injected metadata into the written file.
- `app/loader.rs` — zoom-reset semantics (`ZoomReset::DimensionChange`/`Never`/`Always`), sharp-scaling sampler pick, and directory-refresh semantics (place preserved without reload / reload on mtime change / landing when the current file vanishes) on cached loads, exercised through `request_current`/`apply_dir_refresh` without a GPU; plus animation windows (a partial window in the cache requests an upgrade, a fetched window replaces the resident frames and aligns the absolute current frame, and a stale window is dropped).
- `app/config.rs` — RON config: empty file → defaults, roundtrip, partial file fills defaults (incl. `fit_mode` → `ReduceOnly`), malformed file → defaults.

There is a **headless GPU test harness** (`src/render.rs`, `#[cfg(test)] mod gpu_tests`): `headless_device()` acquires a headless Vulkan/fallback adapter and returns `None` when unavailable, so GPU tests **skip cleanly** on a machine without one. Use that pattern for any new wgpu code (compute filters, render-pass changes).

`src/ui/render_checks.rs` holds the **render checks**: `egui_kittest` draws the tool-window bodies at their real window sizes, with the app fonts and theme applied and the same `CentralPanel` wrap the native viewport uses, and writes PNGs to `target/snapshots/` (`cargo test --release render_`). A layout change is accepted by **reading those images** — it is not done when it compiles. Renders serialize on a process-wide lock: every kittest harness builds a wgpu context, and parallel creation segfaults the driver intermittently. When adding behavior to pure, side-effect-free functions (path filtering, crop math, encoder wrappers, cache-hit state transitions, config parsing), add `#[cfg(test)]` unit tests next to the code, matching the existing pattern.

Run tests with `cargo test --release` (debug builds are slow to compile and run here). Do not record a running test count anywhere in the docs — it churns on every change; describe coverage qualitatively.

---

## 6. Code Style and Conventions

- **Idiomatic Rust**, rustfmt defaults. The `.gitignore` mentions rustfmt `*.rs.bk` backups, so `cargo fmt` is the expected formatter.
- `pub(crate)` visibility for everything inside the crate (it is a binary; there is no library API).
- Module conventions:
  - `mod` declarations in `src/main.rs` (`app`, `dir_walker`, `image_loader`) and in `src/app.rs` (`canvas`, `clipboard`, `loader`, `saver`, `theme`).
  - Functionality for `PhotonApp` is split across `impl PhotonApp` blocks in the `app/*.rs` files by concern, not in one big file.
- Error handling: the application uses **string errors** (`Result<_, String>` in `image_loader::load_image` and the saver) and `println!` for background-thread diagnostics rather than `anyhow`/`thiserror`. Match the surrounding pattern; do not introduce a new error type unless the task requires it.
- Diagnostics go through the **`log` facade + `env_logger`** (default filter `photon=info,warn` so dependency crates like zbus/wgpu stay quiet; `RUST_LOG` overrides). Use `log::debug!`/`info!`/`warn!`/`error!` — no raw `println!` diagnostics.
- **UI changes follow `UI-DESIGN.md`** — the interface design authority (layout regions, menu placement rules, control semantics, microcopy, dialogs, immediate-mode discipline). The menu bar and toolbar are registry-driven: a new command joins a menu by declaring its `MenuGroup`; never hand-append actions to a menu.
- **No selectable text**: the theme sets `style.interaction.selectable_labels = false` (both dark and light). Photon is a viewer; egui's selectable-label cursor caused offset selection rectangles and scroll-jumps. If a TextEdit is ever added, re-enable selectability locally.
- eframe/egui 0.37 APIs are used (e.g. the unified `egui::Panel::top/bottom/left` with `show` from `App::ui`, `ComboBox::from_id_salt`, `TexelCopyTextureInfo`/`TexelCopyBufferLayout`, `StrokeKind::Outside`, `TextWrapMode::Extend`, `Id::unique`/`IdSalt`, `Atom::custom` taking an `IdSalt`, `Event::PasteImage`). The wgpu version is 30 (`VertexState::buffers` is `&[Option<VertexBufferLayout>]`; `get_mapped_range` returns a `Result`). `apply_style` pins `button_padding`/`interact_size` to egui 0.34's metrics so the pre-migration chrome and the Batch Convert height budget stay identical. Match these API versions exactly; do not pull in newer or older wgpu APIs.
- When editing existing code, follow `CLAUDE.md` (in the repo root): surface assumptions, prefer the minimum change that solves the problem, touch only what the task requires, match surrounding style, and do not delete pre-existing dead code — mention it instead. (The `CLAUDE.md` file also contains a strict instruction: never suggest "let's go with a simpler approach"; if stuck, ask for clarification.)

### Known minor issues (do not "fix" unless asked)

- The build and `cargo clippy --release` are currently **warning-free**; keep it that way.
- The loader worker decides the overlay via `DecodeError::is_unsupported_format()` (`image_loader.rs`), carried across the result channel as `LoadResult::Failed`'s `is_format_error` bool. When you add a decode failure path, classify it (unsupported/`InvalidData` vs a non-format error) — do not reintroduce string comparisons.
- `Todo.md` is the live worklist (open feature gaps, perf items, deferred shader-pass work). `Roadmap.md` is the long-horizon forward feature map (grouped by capability, with algorithm/CLI reference appendices). Check both before planning changes.

---

## 7. Files and Directories Outside the Source Tree

Many extra files in the repo are **ignored by git** (see `.gitignore`) and are AI scratch / reference material, not part of the product:

- `.claude/`, `.remember/`, `.serena/` — AI agent state.
- `examples~/` — vendored reference projects (halloy, iced tutorials, wgpu-template, etc.) used as API examples. Do not treat them as part of Photon.
- `gemini/` — staged design drafts (`1 dir_walker.md` … `5 main.md.`) from an earlier AI-assisted build.
- `iced.md`, `Plan.md` — historical design notes. `iced.md` records the decision to stay with `egui` and not switch to `iced`. `Plan.md` describes the original architecture vision (not all of which is implemented — see the DDS caveat in section 1).
- `scratch/` — throwaway experiments (`refactor.py`, `test_egui.rs`, `make_animation_fixtures.py` — the generator for the tiny `src/testdata/` animation fixtures). Not built, not referenced by `Cargo.toml`.
- `agents/all.txt` — a concatenated copy of the "Pragmatic Rust Guidelines" reference. Read for style expectations; it is not project-specific configuration.

`CLAUDE.md`, `Todo.md` and `Roadmap.md` are tracked and are **project-specific guidance** — read `CLAUDE.md` before making changes. `Roadmap.md` is the forward feature map (capability roadmap + algorithm/CLI reference); `Todo.md` is its near-term slice.

---

## 8. Security and Operational Considerations

- Photon is a local-only desktop application. It reads files from disk the user selects via `rfd` dialogs or passes as a CLI argument; it does not perform network access beyond what the GUI/graphics stack and the OS clipboard require.
- Clipboard operations (`arboard` with the `wayland-data-control` feature) copy/paste raw image bytes. Copy, save-as, and save-selection resolve bytes through `current_rgba` (`app/clipboard.rs`), which prefers the loader's already-decoded `active_rgba`/`pasted_rgba` and only re-reads from disk as a fallback — keep it that way rather than re-decoding.
- The worker thread holds `Arc` clones of the wgpu `Device`/`Queue`. GPU resources are wgpu-refcounted (`Arc<RenderImage>` in the cache / display state), so dropping the last reference frees them — there is no manual free bookkeeping. Keep it that way: reintroducing manual `free_texture`-style lifecycle on top of Arc sharing is how double-frees happen.
- There is no untrusted-input parsing of exotic file formats beyond what the `image` crate itself handles; treat format-decoding bugs as upstream concerns.

---

## 9. Quick Start for an Agent

1. Read `CLAUDE.md` for behavioral rules.
2. `cargo build --release` to confirm the tree compiles (expect zero warnings, no errors).
3. `cargo test --release` to confirm the unit tests pass.
4. For runtime work, `cargo run --release -- /some/folder/of/images` to launch.

Note for agents running inside the ZCode desktop app: the sandbox rewrites `argv[0]`, which breaks rustup's proxy dispatch — invoke toolchain commands as `env cargo build --release` etc.

When in doubt about whether a `Plan.md`/`iced.md` feature actually exists, trust the source code in `src/` over the design docs.