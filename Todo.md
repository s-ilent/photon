# TODO — Photon

Living worklist, re-prioritized 2026-10-11 after the config/logging/shortcut
pass. Per CLAUDE.md, do not delete pre-existing dead code opportunistically;
list it here and address it deliberately.

The long horizon — the full forward feature map, grouped by capability, with
the decided scope and the explicit out-of-scope list — lives in `Roadmap.md`.
This file is the near-term, moving slice of it; when something on the roadmap
comes into focus, add it here with a concrete plan.

---

## Recommended order

What's next, in the order I'd do it (full arcs in `Roadmap.md` §13):

1. **Metadata follow-ups** (`Roadmap.md` §9) — Exif panel and Image Information
   landed 2026-10-13, save-time Exif/IPTC/XMP/ICC preservation 2026-10-18,
   display-side ICC colour management 2026-10-18 (save-side deliberately keeps
   the source pixels + profile); what remains is **DPI** (not exposed by
   `image` 0.25 — needs a direct `png` dependency and per-format header
   parsing) and the untagged-input/output-profile/rendering-intent choices.
2. ~~**Mouse-mode mapping** (`Roadmap.md` §10)~~ — DONE 2026-10-18 (gesture →
   action presets + Settings → Mouse); see the Done log.
3. **Shader M5: cubemap view** and the **normal-map preview** — the remaining
   shader-pass items (M3 BCn and M4 HDR/tonemap both landed 2026-10-13).
4. **Full browser** (`Roadmap.md` §7) with the persistent thumbnail cache.
5. **Texture inspection sidebar** — DEFERRED: the user is designing this.
   Implement only against their design when it's ready.
6. **Property map mode** — when a spec exists.
7. **Fluent follow-ups** — buttons, combos, checkboxes, icon buttons,
   progress, the settings cards (Preferences and Image Information) and the
   slider helper all landed 2026-10-25/26. Still open from the vendored
   library: the Fluent **InfoBar** for save/error status moments,
   **SegmentedControl** for 2–3-way toggles (fit mode), **ContentDialog**
   for the batch overwrite prompt (currently an `egui::Modal` with Fluent
   buttons), and the **ItemsRepeater** if the sidebar ever goes
   virtualized-by-crate. The menu bar stays registry-driven `ui.menu_button`
   (Fluent's MenuBar is a thin wrapper over the same call with no shortcut
   hints).

Done recently (2026-10-12/13): viewing polish (§3), the editing core (§4), the
batch polish (§5), shader **M3 native BCn + the colour-space model** and
**M4 HDR + tonemap** (§5b), and the **§1 registry spine** (one `ImageOp`
vocabulary + the recipe text form + batch recipe import/export) are all
complete; see the Done log. The **§10 chainable CLI + key rebinding** landed
2026-10-14.

---

## Features & behavior gaps

- [x] **Texture inspection sidebar** — DONE (2026-10-24, see
      `Texture-sidebar-design.md`): toggleable panel (T, registry command),
      cards for frames/faces/layers/mip levels/ICO pages with lazy worker
      thumbnails, click displays the sub-image; copy/save follow the selection.
- [x] **Info window layout redesign** — DONE (2026-10-18): the width cap and
      truncated values are gone. Hand-laid rows replace `Grid`, and file name,
      path, and Exif values wrap anywhere (`LayoutJob::break_anywhere`), so a
      long unbroken value cannot widen the window.
- [~] **Batch converter + operation chain** (`Roadmap.md` §5) — engine core
- [ ] **Info window layout redesign** — the 2026-10-14 bounding (window width
      cap + truncated value labels) is a stopgap; the user rejected a size cap
      as the solution. The real fix is a layout that adapts — long values wrap,
      the window stays resizable — rather than clamping. Redesign when next
      touched.
- [x] **Batch converter + operation chain** (`Roadmap.md` §5) — engine core
      (`app/batch.rs`) and the **Convert… window** (`ui/batch_window.rs`) are
      DONE (2026-10-11): file list, format/quality/folder, operation chain,
      non-blocking `rayon` run, per-file status. The chain, save options and
      progress advanced 2026-10-12: the seven convolution filters
      (blur/soften/sharpen/Gaussian3/Gaussian5/emboss/edge, Roadmap Appendix A
      kernels) as the retained CPU path, `SaveOptions` (JPEG quality + PNG
      compression; WebP quality and TIFF compression are unavailable in
      `image` 0.25), and a determinate progress bar via
      `run_batch_with_progress`. Recipe import/export landed 2026-10-13 and the
      interactive overwrite prompt landed 2026-10-18. The filter compute path
      remains the §5b direction; the CPU kernels stay as the fallback.
- [x] **Batch rename** (`Roadmap.md` §5) — DONE 2026-10-18: mask tokens (file
      and image attributes, `<start,step,digits>` counters), search-and-replace,
      an asynchronous probe-backed live preview, conflict-checked two-phase
      rename and per-row status. **Deferred:** the reorderable rules list
      (order matters for counters) — the mask field is a single expression for
      now.
- [x] **Light editing core** (`Roadmap.md` §4) — DONE 2026-10-12. Pure ops +
      bounded undo in `app/edit.rs` (2026-10-11) plus the canvas/menu wiring:
      `apply_edit`/`undo_edit`/`redo_edit` re-upload the result on the main
      thread (kept out of the LRU cache, so an edit is transient and copy/save
      always match the screen), the eight edit ops + Undo/Redo are registry
      commands, and the Edit menu drives them.
- [ ] **Full browser** (`Roadmap.md` §7) — thumbnail grid + disk cache, views,
      sort, filters, folder tree/history, preview pane, file ops.
- [ ] **Panorama creator** (`Roadmap.md` §6) — concatenation stitch only.
- [x] **ICC / color profiles (display side)** (`Roadmap.md` §9) — DONE
      2026-10-18: embedded RGB profiles render through a shader 3D LUT (see the
      Done log). Still open: untagged-input profile, output profile, rendering
      intent, 16-bit LUTs, non-RGB profiles.
- [x] **Watcher niceties** (post-MVP folder watching, shipped 2026-10-11) —
      DONE 2026-10-24: a deleted/renamed watched directory stops the watcher
      cleanly and shows a "Folder no longer available" overlay; an emptied
      folder drops to the empty state, which now offers Open folder…. See the
      Done log.
- [ ] **Drag-and-drop on Wayland** — works on X11/Windows/macOS but winit
      0.30's Wayland backend has no file-drop support (verified in winit
      source: `DroppedFile` is emitted from the X11 event processor only).
      Blocked on winit; revisit on winit upgrades. The `open_path` plumbing
      is done and platform-agnostic.
- [x] **Tiled/chunked viewing of very large images** — SHIPPED with the
      shader pass (2026-10-11): oversized images are chunked at the GPU's
      max texture dimension and reassembled in image space; the oversized
      rejection is gone. Remaining limit is RAM for the CPU-side decode.
- [x] **Key configuration** — DONE 2026-10-14 (keyboard, Roadmap §10):
      `shortcut_overrides` deltas in config.ron applied over the defaults, and
      the Settings → Shortcuts section (capture-a-key with Esc to cancel,
      conflicts auto-unbind last-wins, Clear/Reset All). Copy/Paste always
      answer Ctrl+C/V — egui-winit rewrites those keys into command events —
      so rebinding manages the extra raw-key binding. **Mouse-mode mapping**
      (the other half) landed 2026-10-18.
- [x] **Layout persistence** (`UI-DESIGN.md` §1) — DONE 2026-10-18: the
      sidebar width (committed on drag end, clamped to `200..=half the window`
      when applied) and open/closed state, plus the Preferences, Image
      Information and Convert windows' open flags, persist in `config.ron` as
      `AppSettings` fields (`#[serde(default)]` keeps old files loadable). No
      egui-memory persistence; the panel width is seeded through
      `default_size`. Root window geometry stays out of scope (Roadmap §10).
- [x] **Exif auto-rotate on load** (`Roadmap.md` §3) — DONE 2026-10-11: applied
      at decode in `image_loader.rs` via the `image` crate's
      `into_decoder`/`orientation`/`apply_orientation` (no new dep); dimensions
      swap for 90/270. Landscape/portrait phone photos now load upright.
- [x] **Fit modes + zoom set** (`Roadmap.md` §3) — DONE 2026-10-12. Fit +
      zoom limits + the fit-mode Setting + `Fit`/`100%` buttons (2026-10-11),
      then fit-window-per-axis (`FitWindow` + Settings combo + View menu),
      centre-window and zoom-to-desktop actions, and `ZoomLock` (persisted
      `lock_zoom`, Settings checkbox + View menu toggle) — the last
      `#[allow(dead_code)]` in `app/view.rs` is gone.
- [x] **Status-bar pixel readout** (`Roadmap.md` §3) — DONE 2026-10-11:
      hovered pixel (RGB/alpha/hex) in the info bar, click-to-copy; sampled from
      `active_rgba` (blank on cache-hit loads). Tile-repeat ("seamless texture")
      view also landed: `settings.tile_repeat` draws the image in a viewport-
      covering grid (canvas-only, no shader change).
- [x] **Batch conversion engine** (`Roadmap.md` §5) — DONE 2026-10-11 (core):
      `app/batch.rs` — `Operation` chain (rotate/flip/grayscale/negative/resize
      with the resample filters), `OutputFormat` encoders, overwrite policy,
      per-file `FileStatus`, `rayon` `par_iter` `run_batch`. Remaining:
      convolution filters (**CPU fallback now; compute path is future —
      `Roadmap.md` §5b**),
      per-format save options, recipe import/export, and the "Convert…" UI
      dialog + progress.
- [x] **Content-based format detection** (`Roadmap.md` §5) — DONE 2026-10-24:
      `image_loader::detect_format` sniffs the magic bytes first and falls
      back to the extension for magic-less formats (TGA); decode, probe and
      the animation-worker gate all route by content. See the Done log.
- [x] **Decode-error enum** (`Roadmap.md` §8) — DONE 2026-10-11: typed
      `DecodeError` in `image_loader.rs` (hand-rolled `Display`/`Error`, no new
      dep); `LoadResult::Failed.is_format_error` now derives from
      `is_unsupported_format()` instead of the `"Failed to decode"` prefix. The
      `thiserror` reintroduction stays optional (the manual impl is fine).

## Test-gap backlog (2026-10-22 sweep)

A 16-auditor workflow sweep (325 proposals) with an independent verifier pass
kept 291 coverage gaps and left 10 uncertain; the full list with verifier
notes lives in `Test-gaps.md`. Line references there are verdict-time
locations. Priorities when a test-writing workstream picks this up:

**Status (2026-10-24): the three priority tiers are closed.** The sweep's
top items were backfilled by c35c70d (main) and the `ws/test-gaps` branch
(cb76cd5, f4858d9, +wire-names, 5dd64b3). What closed:

- **claimed-missing** — all landed upstream of this pass: the cli `~`
  expansion test (`path_arguments_expand_leading_tilde_using_home`), the
  tick_animation finite-loop / truncated-stop / stale-purge tests, and the
  JPEG alpha-drop color-type test; the saver JPEG test now also asserts the
  decoded pixels (lossy ±2 tolerance). No AGENTS §5 claims needed trimming —
  every stated claim is now true in the tests.
- **load-bearing fns** — `load_frame` (incl. the still-decoder fallback: it
  returns frame 0 for any index, which is fine because the only caller passes
  `current_frame` = 0 for stills), `IccCache::lut_for_file` (format/colour
  gates, unusable profiles, per-hash caching, full-map clear at capacity),
  `crop_op_from_selection` (conversion, guards, clamping), the batch window's
  `operation_label`/`filter_label`/`status_icon`/`probes_settled`,
  `file_type_icon`, and the mouse_map token round-trip (all 10 tokens +
  uniqueness — the "3 of 10" note was stale).
- **clusters** — settings `*::label()` strings, config enum wire names (every
  variant of Appearance/PaletteFamily/SortMode/ZoomReset/Side/FitMode/
  FitWindow pinned as literal snake_case tokens, parse-back checked),
  `DecodeError`'s Display arms (all 13), and the metadata boundary matrix
  incl. the non-TIFF Exif passthrough and PNG's no-signature / no-IDAT guards.
- **Remaining (low priority, from the 291-list)** — the long tail of
  `untested`/`edge` entries in `Test-gaps.md` not named above, and the 10
  uncertain canvas/render/clipboard integration shapes (no pure part worth
  extracting was found; still skipped by design). Consult `Test-gaps.md`
  directly when picking up more.

The original priority list, for reference:

- **claimed-missing** — AGENTS §5's stated coverage is not in the tests: the
  cli expansion tests never take a leading `~`, the saver's JPEG test asserts
  size only (not the alpha drop it claims), and `tick_animation` never
  exercises finite loop counts, the truncated stop path or the stale-buffer
  purge. Add the test or trim the AGENTS claim — decide which.
- **load-bearing untested fns** — `image_loader::load_frame` (clipboard's
  frame path depends on it), `IccCache::lut_for_file` (the loader's ICC gate),
  `crop_op_from_selection`, the batch window's `operation_label` /
  `filter_label` / `status_icon` / `probes_settled`, `file_type_icon`, and the
  mouse_map token round-trip (`config_name`/`from_config_name` pin 3 of 10
  tokens — a typo is silently masked by the config fallbacks).
- **real defects** — the sweep's two headline hypotheses were audited and
  **refuted** (see `Test-gaps.md` § Status audit): `dds_layer_count` ×36 was
  a ddsfile-version mixup (0.5.2 is locked and correct), and the NaN fallback
  leak is both semantically wrong and unreachable. The same audit confirmed
  instead: the paste path accepted buffer/size pairs it did not compute and
  config.ron could load an out-of-range exposure — both fixed and tested.
- **clusters worth one test each** — every `*::label()` string in settings
  (6 functions, ~18 strings), the serde snake_case wire names (round-trip
  every variant — a wrong name silently falls back to defaults), the
  metadata.rs boundary matrix (segment sizes, malformed-Orientation,
  non-TIFF Exif blocks, PNG guard branches), `DecodeError`'s Display arms
  beyond FileNotFound, and the config enum round-trips beyond the one
  variant each.
- The 10 uncertain items are canvas/render/clipboard integration shapes —
  decide whether their pure parts are extractable before writing tests.

## Shader pass milestones (the long arc)

Upload textures as their native format, do gamma/tonemap/sharp filtering on
the GPU via `egui_wgpu::CallbackTrait` (feasibility reviewed 2026-10-11 —
viable and architecturally clean). Unblocks: correct sharp scaling, gamma,
HDR, normal-map preview, cubemap 3D view, compressed-VRAM DDS.

- [x] **M1 + M2 + chunked viewing** (2026-10-11) — the image canvas renders
      through a custom WGSL pipeline (`src/render.rs`): per-frame uniform
      (viewport transform, tint, sharp flag), tiles drawn per layer, and
      oversized images chunked at the GPU limit and reassembled in image
      space. Sharp (pixel) sampling works as designed — nearest in the
      shader when magnified, linear otherwise. GPU lifetime is wgpu
      refcounting (`Arc<RenderImage>`); all manual free bookkeeping is gone.
      Color space: RGBA8 passes through untouched (sRGB-encoded, matching
      egui).
- [x] **M3: native BCn upload** — DONE 2026-10-12. BC1–BC7 DDS bytes upload
      straight to VRAM (no CPU decode) when the device supports
      `TEXTURE_COMPRESSION_BC` and the image fits one texture; the CPU decode
      is the fallback (unsupported/float formats, oversize, no feature). No new
      pipeline was needed — a wgpu pipeline does not depend on the sampled
      texture's format, only the texture does; the tile layout and single
      linear sampler are unchanged (all BC unorm/snorm formats are filterable).
      A compressed layer is one non-sRGB BC texture; copy/save/edit re-decode
      from disk (the worker hands back no RGBA8 for a compressed layer).
      Plus the **colour-space model**: `ColorSpace` (Srgb/Linear) on the image,
      chosen to match the display pipeline (egui is a non-sRGB, gamma-space
      target), so linear sources (EXR/HDR, non-sRGB DDS) are encoded to display
      in `image.wgsl` — the field EXR/RAW and §9 ICC build on. Info bar shows
      the colour space.
- [x] **GPU test harness** (`Roadmap.md` §5b) — DONE 2026-10-11: headless
      adapter + `#[cfg(test)] mod gpu_tests` in `render.rs`; tests the real
      render pipeline builds and a compute pass round-trips, skipping cleanly
      with no adapter (`pollster` dev-dep drives the async wgpu calls). AGENTS'
      "don't unit-test wgpu" rule replaced with "use the harness".
- [ ] **Compute-shader image filters (future)** (`Roadmap.md` §5b) — move
      convolution/effect filters to a `wgpu` compute pass (input texture →
      output texture), faster than CPU especially for convolution. **Keep the
      CPU implementations as the fallback path**; resampling (resize) stays
      CPU. Not a now-mandate.
- [x] **M4: HDR + tonemap** — DONE 2026-10-13. EXR/HDR and float/BC6H DDS decode
      to half-float (`DecodedFormat::Float16`, `Rgba16Float` textures — filterable
      in core WebGPU with no device feature, chosen over `Rgba32Float` +
      `float32_filterable` to avoid a capability branch) so values above 1.0
      survive. `Globals::hdr_source`/`exposure` drive the shader: exposure (EV,
      persisted setting + slider) then Reinhard, then the M3 display encode.
      Info bar shows an `HDR` chip. Copy/save of HDR still re-decode to 8-bit.
- [ ] **M5: cubemap view** — true pan-around-the-sphere navigation (decided
      2026-10-11: face buttons now, 3D view here).
- [ ] **Normal-map preview mode** — reconstruct `B = sqrt(1 - R² - G²)` and/or
      single-channel views; trivial now that the image goes through our own
      shader. (Sample: `mountainslab02_n.dds`.)

## Deferred / needs a spec

- [ ] **Retained dead code: `edit::pixel_count`** — no current caller; was
      kept deliberately per the no-opportunistic-deletion rule (its code
      comment said so and was removed in the 2026-10-22 comment-discipline
      pass). Delete or wire it deliberately.
- [ ] **Frame-aware edits + extract** — edits are disabled for animations.
      Roadmap §2 wants whole-frame-list edits, undo, and extract current/all.
      Encoding is asymmetric: `GifEncoder::encode_frames` exists, APNG needs
      the `png` crate's animated encoder, and `image-webp` has no animation
      encoder.
- [ ] **Animation-aware batch/export** — batch conversion flattens an animated
      source to its first frame; animation-preserving conversion follows the
      encoder limits above.
- [ ] **Multipage TIFF / ICO pages** — `image` 0.25.10 exposes no page
      iteration (`ImageDecoder` has no `next_image`); needs the `tiff` crate
      or ICO directory parsing. (The ICO half shipped 2026-10-24 with the
      texture sidebar's `src/ico.rs`; multipage TIFF remains deferred.)
- [ ] **Animation metadata in Image Information** — frame count, loop count and
      delay range from the probe; a GIF count needs a header walk (the decoded
      `RenderImage` already carries the loaded metadata).
- [ ] **UI component kit** (`ui/kit.rs`, `UI-DESIGN.md` §4) — shared helpers so
      dialogs stop hand-assembling widgets: Grid form rows (right-aligned
      labels + colon), dialog scaffolding with live-preview panes, destructive
      buttons, empty states. Introduce when the next dialog (Filter preview,
      batch rename) needs them, and migrate the Settings/Batch windows then.
- [ ] **Property map mode for lightramp setup** — proposed extra mouse/view
      mode; needs a spec before implementation.
- [ ] **Logging console UI** — `egui_logger 0.10.1` widget if we ever want
      in-app log display; the `log`+`env_logger` backend landed 2026-10-11.
- [ ] **Perf: profiling zones** — `profiling` facade + opt-in
      puffin/tracy backends (Sophia's pattern) when the shader pass needs
      frame-time work.

## Verify

- [ ] **Menu + toolbar click-through** (2026-10-14) — menus are now File
      (Open…, Save As…, Save Selection As… | Convert…, Image Information…,
      Settings…), Edit (Undo/Redo | Copy/Paste), Image (Rotate ×3 | Flip ×2,
      Crop | Grayscale, Negative), View (Next/Prev | Fit Image, Actual Size |
      Cycle Mouse Mode, Toggle Sidebar, Fullscreen | Lock Zoom | window-fit
      actions) with section separators. The toolbar is registry-driven too:
      every button dispatches through `run_command` with `command_enabled`
      gating — the toolbar **Save button is now disabled without an image**
      (was always clickable). Shortcuts unchanged. Confirm dispatch and
      enable states on both surfaces.
- [ ] **Image copy/paste across apps on Wayland** — Sophia's notes claim
      arboard is "text-only on Wayland". Evidence update 2026-10-11: Photon's
      app-internal copy→paste works on this Wayland session (buttons), so the
      data-control path functions; still worth one manual cross-app test
      (Photon → GIMP/Krita and back) to confirm other apps accept our image
      MIME offers. Fallbacks if broken: XWayland or wl-clipboard-rs.
      2026-10-14: Ctrl+V with an image clipboard was dead — egui-winit reads the
      clipboard as *text* and returns before emitting any event when that read
      fails, so neither the Paste event nor the key event existed. Fixed first
      by a vendored `egui-winit` patch; egui 0.37 made that obsolete (it emits
      `Event::PasteImage`, handled by `input::take_pasted_image`, and the fork
      is gone). Ctrl+V → paste now needs one more manual cross-app
      confirmation.
- [ ] **Generated fixture set for the Image Information window** (§9) —
      deferred 2026-10-14: manual passes use the user's own images, so this is
      backlog. A generated folder with known header values (plain/palette/16-bit
      PNG, Exif+ICC+XMP JPEG, HDR, DXT5 DDS) so the window's rows can be checked
      against exact expected values. Generator kept at
      `scratch/make_info_fixtures.py` (PIL + numpy); it encodes the gotchas —
      Exif rationals need `PIL.TiffImagePlugin.IFDRational` (`fractions.Fraction`
      silently serialises as UNDEFINED), and a `.hdr` needs new-style RLE with
      literal-run count bytes as-is (a byte above 128 means a repeat run; the
      inverse convention fails with `Wrong length of decoded scanline`). Still
      missing: cubemap/array DDS, which want a throwaway Rust
      example built on `image_dds::ddsfile` (mirroring the in-memory builders in
      the `image_loader.rs` tests); PIL's `iptc=` kwarg did not emit an APP13
      block, so the fixture's IPTC row reads "none".

## Dependency notes

Crate picks and pins are taken from Sophia (same egui 0.34.3 line). Gotcha:
egui-ecosystem crates have offset versions; check the crate's egui req
against our lock before adding (e.g. `egui_plot 0.35.0` targets egui 0.34).
Sophia's vendored-fork pattern (`VENDOR_NOTES.md` + `[patch.crates-io]`) is
the escalation path if a picked crate needs a fix upstream lacks.

- [ ] **egui-ecosystem (remaining)**: `notify-debouncer-full 0.7` (folder
      watching, re-exports notify), `profiling 1` (+opt-in puffin/tracy),
      `egui-notify 0.22` (toasts — only if we need queued messages; house
      rule: plain text), `egui_taffy 0.12` (flexbox — only if native layout
      stops coping). **`egui_extras` adopted 2026-10-14** (TableBuilder for the
      batch window's file and operation tables). Vetted-but-inapplicable: `egui_dock`, `egui-arbor`
      (revisit for the texture sidebar), `egui_plot`, `egui_code_editor`,
      `egui_field_editor`, `ab_glyph`, `mimalloc`, `re_ui 0.33`
      (evaluated 2026-10-14: the one egui-0.34-compatible release, but it is
      Rerun's internal theme/widget crate — drags 7 `re_*` SDK crates incl.
      the entity-db/datastore layer plus ~25 others, ships Rerun's theme
      against our Dracula identity, and is frozen 4 release trains behind an
      internal API that moves at Rerun's train cadence. Its widget *shapes*
      are the catalog to crib into `ui/kit.rs`; the crate itself stays out).
      Sophia layout-crate facts (surveyed 2026-10-14): `egui_taffy 0.12` is
      the **last egui-0.34 line** (0.13→0.35, 0.14→0.36) and `egui_dock
      0.19.1` is the maintained 0.34 docking line — but both needed vendored
      forks at Sophia even on this line (dock: a `render_surface` mode for
      multi-viewport floating windows; taffy: an upstream `request_discard`
      that poisons presented frames), so adoption realistically means the
      vendored copies. `egui-arbor` upstream pins egui 0.31 — adopt via
      Sophia's verified 0.34.3 vendor copy, never from crates.io.
      Layout-crate review (2026-10-14): **`egui_flex 0.6`** is the one worth
      wanting — MIT, single dep (`egui ^0.34`), part of lucasmerlin's
      maintained hello_egui monorepo, ~33k downloads. NOT adopted now: no
      surface fights native layout (toolbar is declarative-native, forms are
      Grid per UI-DESIGN §4). It **supersedes `egui_taffy` as the flex escape
      hatch** if that changes — egui-native, no taffy engine, none of the
      vendored-fork baggage; pin 0.6 (0.7+ needs egui 0.35+).
      **`egui_alignments 0.3.8`** (compatible, MIT, 1 dep) — convenience
      wrappers over egui's own alignment APIs; native copes; crib API shapes
      into `ui/kit.rs` if a need repeats. **`panes 0.21` + `panes-egui
      0.5.1`** (compatible, MIT) — a two-crate foreign layout engine at ~90
      recent downloads and adapter/core version coupling; any dockable-pane
      future is `egui_dock`'s job. **`egui_layout_job_macro 0.1.1`** — hard
      reject: LGPL-3.0-only (conflicts with the MIT/Apache posture under
      static linking), pins `egui==0.34.3` exactly, and Photon has no
      LayoutJob/rich-text usage for it to serve.
- [x] **`egui-winit` vendored fork** (2026-10-14, superseded 2026-10-18) —
      `vendor/egui-winit` carried one hunk: Ctrl+V with no text on the
      clipboard fell through as a key event so image paste reached the app.
      egui-winit 0.37 emits `Event::PasteImage` instead, so the fork, its
      `[patch.crates-io]` entry and the note are gone; `VENDOR_NOTES.md` now
      covers the egui-phosphor vendor only.
- [ ] **Roadmap: reintroduce removed deps where they earn their keep** —
      `tokio` (async walk/IO, file watching substrate), `thiserror` (typed
      loader errors; first job: replace the `"Failed to decode"` prefix
      classification between `image_loader.rs` and `app/loader.rs`),
      `bytemuck` (GPU staging in the shader pass), `glam` (cubemap view
      math), `half` (f16/HDR), `chrono`/`jiff`
      (human-readable dates), `humansize` (file sizes). Removed as unused
      2026-10-11 except where noted. **`rayon` reintroduced 2026-10-11** (batch
      engine driver).

---

## Done

- 2026-12-05: **JXL + HDR presentation** (`JXL-HDR-scope.md`): `jxl-oxide`
  decodes `.jxl` stills (SDR -> RGBA8; PQ/HLG -> Float16 + `ColorSpace::Pq`,
  shader PQ EOTF + BT.2020->BT.709). Image Information probes JXL headers and
  Exif/XMP/ICC. `Settings -> View -> HDR output` requests an `Rgba16Float` +
  `ExtendedSrgbLinear` scRGB surface through a vendored `egui-wgpu` hook; HDR
  frames skip Reinhard, scale by the display SDR white and soft-clip at the
  reported headroom. The non-default `jxl-encode` feature adds lossless SDR and
  lossless PQ HDR save through `jxl-encoder` (AGPL; release artifacts exclude
  it). Tests: SDR/HDR JXL round trips, JXL probe, GPU linear-target and
  PQ-decode checks. Limits: JXL animation shows frame 0; batch HDR output is
  SDR; HDR selection-save is SDR. The scRGB surface was visually verified on
  Windows (Vulkan, 423-nit SDR white, 2.39 headroom) on 2026-12-05.
- 2026-12-05: **Windows scRGB luminance correction**: scRGB 1.0 is 80 nits, not
  SDR white. The UI and SDR-relative images are scaled by
  `SDRWhiteLevel / 80` (5.288 at 423 nits); linear float JXL captures
  (Steam/ReShade, `FloatSample` + `tf == Linear`) are detected as
  `ColorSpace::Scrgb` and shown at their native 80-nit reference, with a
  203-nit Reinhard fallback when HDR output is off. The HDR surface is
  opaque and Mica is disabled while active. Verified against a real SMT5V
  Steam scRGB capture. HDR mode defaults to Auto, selecting scRGB when the
  display reports headroom and falling back to SDR otherwise; On/Off remain
  as explicit overrides. The painter re-queries the display's SDR white and
  headroom at most twice a second while HDR is active, so those changes apply
  live. The surface format stays startup-fixed; an SDR surface that sees HDR
  turn on shows a restart chip.
- 2026-12-05: **JPEG XR input**: the pure-Rust `jxr` crate decodes `.jxr`
  stills. Float16/Float32 captures are scRGB (1.0 = 80 nits) and go through
  `ColorSpace::Scrgb` as Float16 for the viewer, with an SDR tonemap for
  copy/batch. Unsigned 8/16-bit sources decode to RGBA8/sRGB. JXR is included
  in the walker, magic detection, Image Information probe and HDR save source.
  Committed fixtures cover SDR and float scRGB. Limits: unsigned HDR10/PQ JXR
  is treated as SDR, the ICC profile is not applied to the canvas, and there is
  no JXR encoder.
- 2026-12-05: **JXL animation**: `JxlAnimationSource` streams displayed
  keyframes with TPS-scaled delays and the header loop count. SDR stays RGBA8,
  PQ/HLG stays `Float16`/`Pq`, linear scRGB stays `Float16`/`Scrgb`. Cached
  preloads upgrade through `jxl_has_animation`; copy/save decode the requested
  frame to SDR.
- 2026-12-05: **BT.2020 gamut mapping**: saturated PQ colours that fall outside
  BT.709 are desaturated toward their 709 luma before tonemapping, so the
  scRGB target no longer receives negative components.
- 2026-12-05: **HDR metadata probe**: Image Information reports the HDR
  transfer (PQ, HLG, scRGB or Linear) and the declared peak from the JXL
  header.
- 2026-12-05: **Tone-map selector**: float sources rendered to SDR can use
  Reinhard, ACES or Hable from Settings → HDR. The HDR target keeps the
  soft-clip path.
- 2026-12-05: **HDR batch output**: batch conversion to JPEG XL keeps a float
  source's range through the lossless PQ encoder. The operation chain runs on
  the f32 buffer, including crop, rotate, flip, resize, grayscale, negative and
  convolution. The checkbox is `Preserve HDR`.
- 2026-12-05: **HDR selections and HLG coverage**: Save Selection As crops
  the linear f32 source and encodes PQ JXL instead of clipping through RGBA8.
  An HLG JXL fixture now covers the HLG-to-PQ request path.

- 2026-10-25: **Fluent integration** (ws/fluent-vendor): edition 2024;
  fluent-egui 0.1.1 vendored trimmed (winui only, icon font kept — 173
  internal refs); System palette reads live OS colours and the UI font
  takes the OS-configured face (the KDE bug) via native-theme; the chrome
  icons moved from Phosphor to the Fluent set (egui-phosphor and its
  vendor tree deleted); Fluent widgets adopted across the chrome with a
  `ui_palette` vendor delta so every Fluent control follows the active
  palette. Verify by hand: every palette × appearance combination, the
  Preferences/Batch windows, an animation transport, a load failure, a
  batch run with pending/success/skip/fail rows.

### 2026-10-24 (live click-through fixes: sidebar cards, toolbar, theme, info bar)
- **Card resolution**: every texture-sidebar card draws its sub-image's pixel
  dimensions bottom-left (`SubImageCard.size`: mip levels and ICO pages carry
  per-entry sizes, frames/layers the image size), same small/subdued
  treatment as the top-right caption.
- **Seek no longer truncates frame cards**: the card list follows
  `animation_frame_frontier` (monotonic per target, reset with
  `cancel_streams`), not the rewindable `animation_requested_through`, so
  seeking into a still-streaming GIF keeps the cards the frontier already
  reached.
- **Startup empty state**: the Open folder… button moved to a new
  `StatusOverlay::FolderEmpty` (the emptied-folder state only); the startup
  no-folder state is a plain readout. Watcher Done-log claim corrected above.
- **Toolbar**: Save sits beside Open; the fully collapsed row's width is
  derived from the slot table (no hardcoded separator count), and
  consecutive surviving separators now collapse to exactly one.
- **Follow system on Linux**: winit 0.30 reports no OS theme on Linux (X11
  `None`, Wayland only an app-set CSD theme), so `Appearance::System` never
  reacted. A zbus watcher thread (new linux-only `zbus` dependency, already
  in the tree via accesskit) reads the XDG settings portal's
  `org.freedesktop.appearance`/`color-scheme` once and forwards every
  `SettingChanged`; the main thread drains it per frame and the portal value
  fills the report wherever winit leaves it unset. Actual system colours
  beyond dark/light remain unreachable — the System palette keeps its fixed
  Breeze presets.
- **Texture sidebar toggle**: the registry command gained its toolbar button
  (STACK icon, beside the file-list toggle, in the hide order) and gating in
  `command_enabled` — disabled, not hidden, while the displayed image has no
  sub-images. The panel itself is data-driven now
  (`texture_sidebar_visible`): no space reserved without a multi-sub-image
  family; the open flag brings it back when one loads.
- **Info bar**: no Zoom readout (or leading separator) without an image.
- Tests: seek-then-card-list, card sizes, sidebar-data gating (incl.
  `command_enabled`), toolbar order/collapse vectors, portal colour-scheme
  mapping, portal-driven follow-system. Render checks: card resolutions,
  startup-empty-without-button, toggle enabled/disabled, hidden panel,
  empty info bar. Build and clippy warning-free; PNGs read.

### 2026-10-24 (fit-window grows to the monitor; derived minimum window size)
- **Oversize images resize the window again**: `view::fit_window_target` no
  longer refuses when image + chrome exceeds the monitor on an axis — the
  per-axis clamp grows the window as far as the screen allows and the
  existing post-resize zoom (`canvas_for_window` + `fit_zoom`, reduce-only
  default) fits the whole image to the clamped canvas. Switching from a
  small image to a huge one no longer leaves the image shrunk in the old
  small window. `None` is kept for `DontFit`, non-finite images and
  degenerate monitors.
- **Derived minimum window**: the 320x240 `AlwaysResize` floor and the
  hardcoded 640x480 `min_inner_size` are replaced by a measured minimum —
  the fully collapsed toolbar row plus margins horizontally, the chrome
  height vertically (the canvas may collapse to zero; the three bars may
  not). `fit_window_size`/`fit_window_target` take it as a `min_window`
  parameter (view.rs stays pure); `PhotonApp::min_window` is recomputed
  each frame and pushed to the OS as `MinInnerSize` only when it changes
  (1 px threshold). Chrome is now measured in `main.rs` from the central
  panel (frame margin counted as chrome) so it is fresh in every state,
  overlay or image.
- **Toolbar overflow collapse**: when the row exceeds the width, buttons
  hide one per frame in `HIDE_ORDER` priority (Save Selection As, Batch
  Convert, Actual Size, Fit, Sidebar toggle, Image Information,
  Preferences, Copy, Paste — Open/Save/prev/next/mouse mode never hide),
  with hysteresis on reveal and orphaned separators collapsing with their
  group. Hidden buttons' widths are remembered for the reveal check; the
  collapsed row is measured into `toolbar_min_width` each frame. Menus and
  tooltips still reach every command. Rule written into UI-DESIGN.md §1.
- Render checks: `main_window_medium_narrow.png` (mid-collapse) and
  `main_window_min.png` (at the derived 252 pt minimum, chrome-only
  height) — read, essentials intact, no clipping. Kittest pins the narrow
  toolbar's hidden/essential sets; pure tests pin the collapse patterns,
  the parameter floor (monitor wins, non-finite = no floor) and the
  clamp-to-monitor fit semantics.

### 2026-10-24 (watcher niceties)
- **Vanished watched directory**: the watcher thread stats the watched path
  every pass (≤ 250 ms) — the debounced re-walk cannot distinguish a deleted
  folder from an emptied one. Once gone it sends `DirWatchMessage::Gone(dir)`
  and exits; the main thread drops the watcher channels (stop sender
  included) and shows `StatusOverlay::DirectoryGone(name)` — a warning
  centre overlay naming the folder. Semantics: it follows the error-overlay
  rules (navigation, paste and a folder load clear it; copy/save are gated
  by it), and a folder recreated at the same path stays gone-state because
  the watch is dead — the user opens a folder again.
- **Emptied folder**: a refresh yielding zero supported files drops the
  displayed state and the now-stale cache (the watcher stays live, so
  re-added files arrive as a normal refresh); the empty-state overlay shows
  instead of the ghost of the deleted image. That overlay gains an
  **Open folder…** button running the existing rfd directory picker
  (`open_folder` → `open_path`) — the emptied-folder state only; the startup
  no-folder state stays a plain readout (corrected 2026-10-24: the earlier
  "present at the startup empty state too" was out of spec).
- Tests: the gone transition (overlay + dropped watcher, verified through a
  disconnected stop receiver), listing refreshes still applying, the gone
  overlay clearing on a folder load, and the empty refresh clearing the
  display. Render checks: `overlay_directory_gone.png`,
  `overlay_empty_open_folder.png`, `main_window_empty.png` (read: icon +
  warning text centred, button hit-testable, empty chrome unchanged).
- Tests 362 → 367 (four loader state-machine tests + the empty-state render
  check, with the overlays loop's new case). Build and clippy warning-free.

### 2026-10-24 (content-based format detection, Roadmap §5)
- **Semantics**: `image_loader::detect_format(path)` = magic-byte sniff
  (`image`'s signature table, first 16 bytes) first, extension fallback for
  magic-less formats — TGA is the one supported format with no header magic.
  `load_image_opts` routes by the detected format: DDS content goes through
  `image_dds` whatever the extension says (the `image` crate's own DDS
  decoder is a strict subset), a lying `.dds` decodes by its real content,
  and unknown bytes keep the existing `UnsupportedFormat` classification
  (no string comparisons). The display colour space follows the sniffed
  format, so a renamed EXR keeps its HDR range. `animation_path` gates the
  animation worker by sniffed content (GIF/PNG/WebP), so a renamed GIF still
  animates and a still's true format never tries. The probe (`app/image_info.rs`)
  detects in parity. The directory walker stays an extension filter —
  byte-sniffing a whole listing on every refresh is out of scope.
- **Tests**: 362 → 373. New: lying JPEG/`.png`, content without an
  extension, TGA via its extension, unknown bytes still failing as
  unsupported, DDS content via a `.png` name, JPEG via a `.dds` name, EXR
  content keeping `Float16`/linear under a lying name, a renamed GIF still
  animating, `detect_format`/`sniff_format` mapping, probe parity, and the
  animation-gate content routing (its fixture now writes a real GIF, since
  the gate sniffs the file).
- Offering to rename the incorrect extension: explicitly out of scope
  (2026-10-24).

### 2026-10-24 (image resolution in the Image Information window, Roadmap §9)
- **DPI/resolution surfaced**: the headers-only probe (`app/image_info.rs`)
  reads the stored physical resolution — PNG pHYs (via a direct `png`
  dependency, already transitive through `image`), JFIF APP0 density (marker
  walk), TIFF IFD0 X/YResolution + ResolutionUnit (kamadak-exif, already in
  the tree), and BMP pixels-per-metre from the DIB header. Unitless headers
  (PNG unit 0, JFIF unit 0, TIFF ResolutionUnit 1) keep the aspect pair;
  zero densities and core-header BMPs count as absent. WebP/EXR/HDR/GIF/
  PNM/TGA/DDS stay "none" — no standard header field. The probe does not
  decode pixels.
- **Window row**: "Resolution:" after Dimensions — "96 × 96 dpi" for
  physical units (converted from px/m or dots/cm), "aspect only, x × y"
  when unitless, "none" when absent.
- Still open in §9: untagged-input profile, output profile, rendering-intent
  choice, 16-bit LUTs. (qcms note: `Transform::new` takes a chosen `Intent`,
  but a profile's own parsed `rendering_intent` is `pub(crate)` — no public
  Rust accessor, so *reading* the embedded intent needs an upstream change.)
- **Tests**: PNG pHYs (meter + unitless + zero), JFIF density (inch/cm +
  JFIF-less JPEG), TIFF unit variants, BMP ppm (incl. core-header branch),
  the probe formats without resolution, and the label formatting.
- **Dep added**: `png 0.18` (declared only; was already in the lockfile).

### 2026-10-24 (texture inspection sidebar, `Texture-sidebar-design.md`)
- **Panel**: toggleable via the registry command Toggle Texture Sidebar (`T`),
  View menu; docks right by default (Preferences → General), width persisted
  on drag end like the file sidebar's, open state persisted.
- **Cards**: one per sub-image — animation frames (cards grow with the decode
  frontier until the total is known), cubemap faces / array layers, DDS mip
  levels (header-only probe supplies the count), ICO/cursor pages. Caption
  top-right (`[frame] 0001`, `[cubemap orientation] -X`, `[mipmap level] 0`,
  `[array layer] 01`, `[page] 01`); card max-height = sidebar width / 2;
  sub-image centred.
- **Loading**: dedicated sidebar worker; full decode then downscale into a
  bounded LRU thumbnail buffer (never the canvas texture cache); visible
  cards request lazily, bounded in-flight, failures cached.
- **Interaction**: clicking a card seeks the frame / switches the layer /
  decodes that mip level (all layers, tile pipeline) or ICO page onto the
  canvas; the canvas's default ICO page (the decoder's best entry) stays
  highlighted until a card is clicked. Copy/save write the displayed mip or
  page with a status note (`(mipmap level N of M)` / `(page N)`).
- **ICO**: own bounds-checked directory parser + per-page decode
  (`src/ico.rs`) since `image` exposes no page iteration.
- **Tests**: ICO parser, mip decode/probe, card-list building, captions,
  downscale math, config round-trip, interaction wiring, `current_rgba`
  mip/page fallbacks; render checks for frames/faces+mips/pages/empty.

### 2026-10-19 (adaptive animation lookahead, folder-level preload policy)
- **Clarified policy**: "no ahead-of-time caching" means folder-level — only
  the playing animation is parsed past frame 0. Preloads decode frame 0 only
  and that frame is the sole animation image the texture cache holds;
  navigating to it shows frame 0 and starts the animation worker.
- **Adaptive lookahead**: the main thread keeps up to 16 frames requested
  ahead, sized from a smoothed request→arrival decode latency against the
  frame delay, so the decode thread stays saturated without over-buffering.
  Decoded successors queue and swap in at their deadlines.
- **Seek generations**: each seek bumps a generation; the worker skips
  queued requests an older generation made pointless instead of decoding to
  a position nobody wants.
- **Active loads fixed**: active animation paths now route straight to the
  animation worker (they were still taking the loader's eager whole-file
  decode).
- **Headroom visible**: the counter's tooltip reports the measured decode
  time per frame and the current lookahead.
- **Tests**: lookahead sizing, pipeline fill, buffered swap, wrap via
  frame-0 seek, cached-first-frame upgrade on the animation queue.

### 2026-10-18 (animated GIF/APNG/WebP, Roadmap §2)
- **Frame axis**: `DecodedImage.frames` / `RenderImage.frames`; stills are one
  frame, DDS one frame × N layers, an animation N frames × one layer.
  `DrawImageCallback` selects `{frame, layer}`.
- **Decode**: `GifDecoder`, `PngDecoder::apng()` and `WebPDecoder`;
  `AllFrames` for the displayed image, `FirstFrameOnly` for preloads and the
  CPU callers; 512-frame / 256 MiB cap; 16-bit APNG falls back to still;
  `.apng` added to the directory walker. Fixtures live in `src/testdata/`,
  generated by `scratch/make_animation_fixtures.py`.
- **Playback** (`app/animation.rs`): per-frame delays (0 → 100 ms, 10 ms..10 s
  clamp), finite/infinite loops, truncated lists play once, a long stall drops
  the backlog, `request_repaint_after` on the next deadline, pause when
  minimized. Info-bar transport, `animate_images` setting (default on).
- **Cache and consumers**: preloads upgrade on activation; 512 MiB animated
  cache budget; copy/readout follow the displayed frame; edits disabled for
  animations; Save names the frame; batch stays first-frame.
- **Tests**: GIF/APNG/WebP decode, playback math, cache upgrade/auto-play, GPU
  frame selection, info-bar render check.

### 2026-10-18 (display-side ICC colour management, Roadmap §9)
- **`app/icc.rs`**: `qcms` (MIT, pure Rust) builds one 33³ RGBA8 LUT (alpha
  unused) per embedded RGB profile, mapping the source's encoded values to
  sRGB in a single RGB8 transform; an `IccCache` keyed by an ICC-block hash
  serves repeated profiles from the loader thread (8 entries).
- **Settings**: `apply_icc` (default on), Preferences → View → "Apply embedded
  ICC profiles". Toggling it changes the shader uniform, so the screen updates
  without reloading.
- **Shader**: every tile bind group carries the image's `Rgba8Unorm`
  `texture_3d` at binding 2, sampled with the existing linear sampler;
  `Globals::icc` gates `rgb = lut(rgb)` after the encode/tonemap branches and
  before the tint. Images without a usable profile, BC textures, and
  linear/HDR sources bind a 2³ identity cube with the flag off.
- **Save-side stays faithful**: copy/save keep the original encoded pixels and
  the ICC profile (metadata preservation), not sRGB-converted bytes.
- Tests: sRGB profile near-identity (±2/255), gamma-1.0 profile 128 → 188 and
  a GPU draw measuring 128 → 188 with the flag on (off stays 128), plus a
  byte-identical no-profile check. Deferred: 16-bit LUTs, non-RGB profiles,
  untagged-input and output-profile choices.

### 2026-10-18 (optional metadata preservation on save, Roadmap §9)
- **`app/metadata.rs`**: byte-level injection after encode, from the source
  file's raw blocks (`image_info::probe` now hands back the full blocks instead
  of sizes). JPEG: APP1 Exif, APP1 XMP, APP13 IPTC (Photoshop 8BIM),
  APP2 ICC chunked at 65519 payload bytes. PNG: `eXIf`, `iTXt`
  (`XML:com.adobe.xmp`), `iCCP` (zlib, exact per-chunk CRCs). Other containers
  are a best-effort no-op with one debug log; duplicate segments/chunks the
  encoder already wrote are never added.
- **`preserve_metadata`** setting (default on) in Preferences → General;
  persisted and live-applied like the others. Saver and batch share it —
  `SaveOptions` carries it for the Convert path, synced from the setting each
  frame. Pasted images have no source file and write none.
- **Exif sanitisation on the copy** (source untouched): `Orientation` (0x0112)
  set to 1 because the loader already rotated the pixels; IFD0's next-IFD
  offset zeroed so a stale embedded thumbnail is never resolved; the Exif
  IFD's `PixelXDimension`/`PixelYDimension` set to the saved size. Both TIFF
  byte orders are honoured; a malformed block is left unchanged.
- Best-effort: a bad probe or an oversized block logs and the pixels still
  save. Round-trip tests cover JPEG (Exif+XMP+IPTC+ICC) and PNG
  (eXIf+iTXt+iCCP), preservation off, a metadata-free source, segment size
  limits, ICC chunking, CRC vectors, orientation in both byte orders, the
  orphaned thumbnail offset, malformed blocks, the dimension tags, and
  decodability.
### 2026-10-18 (chunked-image tiles)
- **Two vertex UVs**: each tile quad carries an image-global uv for the screen
  position and a tile-local uv for every texture sample and derivative-derived
  path (`fwidth` footprint, sharp snapping, supersampling offsets). Chunked
  images now reassemble instead of each tile showing a sub-region of itself.
  The BC path fills both attributes with the same 0..1 quad.
- **Column copy**: the tile upload source now includes
  `tx * bytes_per_pixel`; previously every tile with `tx > 0` copied the
  layer's first columns into its texture.
- GPU regression test `chunked_image_quadrants_land_in_place`: a 4x4
  four-quadrant image forced into four `chunk_grid` tiles draws every pixel in
  the right screen region.

### 2026-10-18 (egui 0.37 + wgpu 30 migration)
- egui/eframe/egui-wgpu/egui_extras/egui_kittest 0.37 and wgpu 30. The
  egui-winit fork is gone: 0.37 emits `Event::PasteImage` when Ctrl+V finds no
  text, and `input::take_pasted_image` + `paste_color_image` feed the existing
  `WorkerMessage::Paste` path (straight-RGBA conversion tested).
- `egui-phosphor 0.14` is vendored (`vendor/egui-phosphor`) with its egui
  requirement raised to 0.37; remove it when upstream supports 0.37
  (`VENDOR_NOTES.md`).
- wgpu 30 port of the canvas and GPU tests (`Some(..)` vertex buffer layouts,
  `get_mapped_range` returning `Result`,
  `RequestAdapterOptions::apply_limit_buckets`).
- 0.37 API moves: `Panel::show` (was `show_inside`), `Id::unique`, `IdSalt` for
  `Atom::custom`/`WidgetAtomResponse::rect`, `WgpuConfiguration::surface`;
  dropped files expose `DroppedFile::path()`.
- 0.37's roomier defaults are pinned back to 0.34 metrics
  (`button_padding` (4, 1), `interact_size.y` 18) so the chrome and the Batch
  Convert height budget are unchanged. Render checks build through the kittest
  builder so app fonts load before the first pass, with the accessible-name
  audit off.

### 2026-10-18 (palette families, keycaps and chips)
- **Theme model**: `Appearance` (Dark / Light / Follow system) and `Palette`
  family (Dracula / Solarized / Nord / System) are independent. Each family
  has a light and a dark variant selected by the appearance; Follow system
  re-applies when `InputState::raw.system_theme` reports a change and falls
  back to the dark variant while unknown. Dracula's light variant is the
  published Alucard palette; Nord's light variant is derived from Snow Storm.
  The System family carries KDE Breeze colours in the standard chrome.
- **Config migration**: the old `dark_mode: bool` loads as `Appearance`
  Light/Dark and is no longer written.
- **Keycaps**: menus render each shortcut part as a right-aligned cap and the
  Shortcuts page renders the binding column as caps. **Chips**: the info bar's
  colour-space and HDR readouts use token-bordered chips.
- **Contrast tests** per variant plus a token-completeness test; render checks
  cover all eight variants, per-variant menus, and Preferences → General.

### 2026-10-18 (window fit at 100%, Roadmap §3)
- **Window fit accounts for chrome**: the canvas measures
  `viewport - canvas_rect` (menu bar, toolbar, info bar, sidebar) into
  `PhotonApp::chrome` each frame, and `fit_window_size` targets image + chrome
  instead of the raw image. `AlwaysResize` now leaves a canvas equal to the
  image; `EnlargeIfSmaller` compares the canvas, so it no longer over-grows by
  the chrome. `AlwaysResize` targets are floored at 320x240 and every target
  is clamped to the monitor (the monitor wins), with non-finite inputs
  collapsing to zero.
- **Post-resize zoom from the target canvas**: the OS applies
  `InnerSize` a frame later, so `fit_window_to_image` derives the zoom from
  `canvas_for_window(target, chrome)` via `fit_zoom` instead of the stale
  `response.rect`; `needs_fit` is consumed so the same-frame fit cannot
  overwrite it. A locked zoom still wins, and `fit_mode` decides when the
  monitor clamps the image (reduce-only shows the whole image).
- **Recentring uses the target size**: `center_window_sized(ctx, target)` is
  called with the size just requested, not the old viewport rect.
- Tests: pure coverage for image + chrome targets, canvas-based enlargement,
  the floor, monitor clamping, degenerate inputs, exact 1.0/zoomed-down
  post-resize zoom, and target-size centring.

### 2026-10-18 (Batch Convert layout, Roadmap §5)
- **Add step…**: one button opens an `egui::Modal` picker (all 15 operations)
  with only that operation's parameters — Resize shows width x height (0 keeps
  that axis) and the resample filter; Add is disabled with both axes 0;
  Esc/Cancel/backdrop close without adding. The always-visible Parameters row
  is gone; the last-picked operation and values persist between openings.
- **Rename under Operations**: the mask/search/replace form, its error line and
  Apply moved below the chain table and the Add-step button, under a separator
  and a subdued sub-heading. It stays file naming, not a chain step. The file
  table's "New name" preview column is unchanged.
- **Output form rows**: all three field cells use the shared `form_field`
  wrapper, so the rows share one cell structure. Measured gaps are 6 px at
  640x560, 420x300 and 873x825; they were 2 px and 10 px at 640x560.
- **File actions below the list**: Add files… / Add current folder / Clear and
  the right-aligned "N file(s)" count moved below the table. The table is boxed
  into the remaining height minus the action row; `min_scrolled_height(0.0)`
  also stops TableBuilder's 200 pt default from overflowing that budget.
- **File table columns**: the Filename/New-name percentage columns are
  draggable again (`Column::initial(width * frac).resizable(true)`); Path is
  the non-resizable remainder absorber. The table salt includes the preview
  and rename-status flags, so each column composition keeps its own widths.
  A kittest drags the Filename|New-name divider at 420x300: the divider hit at
  x=98, the New name column moved from x=109 to x=142, and the rightmost
  column stayed inside the window.
- Render check: `batch_add_step_dialog.png` clicks "Add step…" through
  `Queryable` and snapshots the Resize form.
### 2026-10-18 (fit-window gate: resize only for a 100%-visible image)
- **No resize when the image cannot fit the screen**: `view::fit_window_target`
  returns `None` when image + chrome exceeds the monitor on either axis.
  `fit_window_to_image` then sends no `InnerSize` and no `OuterPosition`; it
  fits the image to the current canvas via `fit_zoom` + `fit_mode` (a locked
  zoom still wins) and consumes `needs_fit`. A tall image no longer widens the
  window to the monitor width. Both resizing modes share the gate; `DontFit`
  remains an early no-op.
- **Wayland**: `center_window_sized` documents that `OuterPosition` is ignored
  by compositors, so recentring works on X11/Windows/macOS only.
- Tests cover tall/wide refusals, fitting and exactly monitor-sized targets,
  the enlarge no-op, `DontFit`, the 320x240 floor, degenerate inputs, and the
  no-resize zoom using the current canvas.

### 2026-10-18 (batch overwrite prompt + rename preview, Roadmap §5)
- **Interactive overwrite (`Ask`)**: the convert worker switches to a serial
  driver (`run_batch_with_ask`) and sends `BatchMessage::Conflict { target,
  reply }`, then blocks on the reply. The Batch Convert window shows an
  `egui::Modal` prompt (input-blocking backdrop) — bold “Overwrite “name”?” headline, target path, and
  Yes / Yes to all / No / No to all / Cancel with the destructive pair
  separated. Yes-to-all/No-to-all settle the session; Cancel marks the current
  and remaining files `Skipped("cancelled")`. Closing the window drops the
  reply sender, which the worker reads as No — no deadlock. `Ask` used to
  behave as skip; `convert_file` keeps that headless behaviour, while the UI
  drives the interactive path.
- **Batch rename**: a Rename section on the Convert window expands a mask over
  the queued files — `{name}`, `{ext}`, `{size}`, `{date}`, `{time}`,
  `{width}`, `{height}`, `{bpp}`, `<start,step,digits>` (zero-padded). The
  source extension is appended unless the mask has `{ext}`; search/replace is
  literal and runs on the computed name. The preview column fills from a
  single background probe worker (headers-only `image_info::probe` + stat) and
  shows `…` until ready. Apply is explicit: every target is computed first,
  duplicate targets and targets existing outside the moving set are refused,
  then rows are staged under temporary names and moved in place (swaps work)
  with per-row status. Reorderable rules remain deferred.
- `image_info::ImageInfo` gained `bits_per_pixel` (drives `{bpp}`), and the
  local date/time formatters are shared with the batch tokens.
### 2026-10-18 (mouse-mode mapping: gesture → action presets)
- **Model** (`app/mouse_map.rs`): a gesture → action mapping per mode. Browse/
  Navigate/Select are editable presets of the whole mapping; the defaults
  reproduce the old canvas behaviour exactly (Browse: any drag pans, wheel
  zooms; Navigate: middle drag pans, wheel steps images at the 30-point
  threshold; Select: left drag selects, wheel zooms; double-click unassigned
  everywhere). Each gesture offers only its applicable actions, and
  `MousePreset::set_action` rejects the rest.
- **Persistence**: `mouse_presets` in `config.ron`. Missing presets, unknown
  action tokens and actions the gesture does not offer fall back to that
  preset's per-gesture default, so old config files load unchanged.
- **Canvas** (`app/canvas.rs`): every gesture resolves through the active
  preset to one action, then dispatches to the former per-mode code as named
  handlers (pan, selection state machine, zoom-at-cursor, wheel stepping,
  double-click via the command spine).
- **UI**: Preferences gains a **Mouse** page between View and Shortcuts — a
  preset selector bound to the active preset (switching it matches Tab), six
  gesture rows with filtered action combos, and Reset Preset. Renders checked
  at 660×430 and 470×340.
- **Tests**: default tables, per-gesture resolution validity, rejected
  assignments, preset cycling/names, config round-trip, partial presets and
  unknown/invalid fallback.
### 2026-10-18 (shader-based minification supersampling)
- `image.wgsl` supersamples minified fragments instead of taking one bilinear
  tap: the article's 2x2 rotated grid at K=2, a centred KxK grid for K=3/4
  (K from the footprint, cap 4), offsets faded out at <=1:1, and taps averaged
  in linear light before the existing tonemap/encode/tint order. No mip chain,
  no upload/texture/sampler change; the magnified sharp path is unchanged.
- GPU harness measures a 9x-minified 1px checkerboard (single-tap std 127.5 ->
  auto/K4 31.5, K3 9.5) and a striped pattern against the linear average
  (auto mean 178.3 vs single 127.5; target 187.5), and pins the magnified
  sharp path to exact texels.

### 2026-10-14 (polish pass: rendered audit of the main chrome)
- **Audit surface**: the render harness now also draws the main window (wide,
  narrow, empty), all four menus opened, and the three status overlays —
  composed the way `App::ui` composes the panels. The audit read every PNG
  against UI-DESIGN.
- **Info bar**: the right-aligned mouse readout no longer collides with the
  readouts at narrow widths — the bar uses the toolbar's pattern (right-to-left
  outer layout, mouse label first, readouts clip at its edge).
- **Menus**: items show their shortcut right-aligned from the live binding
  table (`Command::shortcut_text`); unbound items stay bare. UI-DESIGN §2
  records the rule.
- **Microcopy**: the loading labels use the ellipsis character, not "...".
- **Sidebar**: DDS gets a cube glyph and HDR/EXR a sun glyph, so mixed folders
  read at a glance (PNG/JPG keep their badges; the rest stay generic).
- Verified clean without changes: toolbar grouping/separators/enable states,
  sidebar elision/selection, menu Title Case and enable-not-hide, overlay
  colours (white icon, red error text, orange unsupported text), empty state.

### 2026-10-14 (user nitpicks: centred forms, menubar hover switching, mouse readout)
- **Preferences forms**: every page renders on one centred content column
  (460 pt max, clamped when narrow); the label column is a fixed 180 pt and the
  field column is fixed, so General/View/Shortcuts share one geometry and the
  form never moves on a page switch. The default window is 660x430 with a
  520 pt column, so the longest checkbox captions stay single-line (user's
  call, 2026-10-14); combo values truncate on one line at narrow widths. The centring needed a widget-like
  child (`allocate_ui_with_layout`) — a `with_layout` scope anchors left and
  never centred anything (found by rendering a wide pane).
- **Menubar hover switching**: egui 0.34 opens a top-level menu as a
  memory-tracked popup and switches only on click (its hover-switch code lives
  in `SubMenu`, which a bar never runs). `ui_menu_bar` now moves the open popup
  when the pointer hovers a neighbouring title; two kittest tests pin it.
- **Mouse mode** shows in the bottom bar, right-aligned ("Mouse: Browse"),
  plain like the other readouts; the toolbar keeps the cycle control.
- **Batch Convert**'s two form grids share a 120 pt label column (its own
  longest label), so their field columns line up.

### 2026-10-14 (tool-window layout pass: render-first, invisible text root-caused)
- **Render checks** (`ui/render_checks.rs`): `egui_kittest` draws the Batch
  Convert and Preferences bodies at their real window sizes under the app
  fonts and theme and writes PNGs to `target/snapshots/`
  (`cargo test --release render_`). Layout changes are accepted by reading
  those images. Renders serialize on a lock — parallel harnesses segfault the
  wgpu driver intermittently (0/5 vs 3/5 runs).
- **Why the table headers were invisible**: `ui.strong` paints in
  `Visuals::strong_text_color()` = `widgets.active.text_color()`, and the
  Dracula theme needs the active text dark over the purple pressed fill — so
  headers painted in the panel background colour all along. Headers now use an
  explicit subdued colour (`batch_window::header_label`); the loading
  overlay's uncoloured `Spinner` fell back to the same colour and is fixed
  too. Noted at the theme's `active.fg_stroke` line.
- **Stray vertical lines**: `egui_extras` paints a line at every resizable
  column boundary every frame (not only on hover); hidden at rest with a
  scoped `widgets.noninteractive.bg_stroke = Stroke::NONE`, hover/drag
  strokes untouched.
- **Batch Convert**: the file table absorbs the remaining height (internal
  scroll); the stack below floors the table at `FILE_AREA_MIN = 140`; the
  default window is now 640×560 so the whole surface (recipe included) shows
  without scrolling — smaller windows scroll the stack, the Run row pinned.
- **Preferences**: the master-detail row takes the full window height
  (`with_layout`, not `horizontal`), the detail pane is
  `auto_shrink([false, false])`, and the Shortcuts hint wraps instead of
  clipping at the right edge.

### 2026-10-14 (chainable CLI + key rebinding, Roadmap §10)
- **`--` command line** (`app/cli.rs`): `photon [--switch [arg]]... files...` —
  the op chain applies left-to-right through the same `ImageOp` text form as
  batch recipes (reskinned from `/switch:arg` so both surfaces share one
  serialisation; `to_cli`/`from_cli`/`recipe_text`/`parse_recipe` changed
  skin, not semantics). Ops land as transient viewer edits in one undo step;
  `--save <path>` writes the transformed first image to an explicit output —
  the input is never touched unless named, and parent/extension are
  pre-flighted so bad output paths exit before the GUI. `--settings`,
  `--help`/`-h`; `--` ends switches; `~`/`$VAR` expand (shellexpand). Two or
  more file arguments form a transient playlist (`load_playlist`: argument
  order, no walk/sort/watcher); one path keeps the open-with-folder
  behaviour. Bad invocations exit before the window opens (help → stdout/0,
  errors → stderr/2).
- **Key rebinding**: `shortcut_overrides` deltas in config.ron, applied over
  `default_bindings()` into `PhotonApp::bindings`; Settings → Shortcuts
  captures a key (Esc cancels; the rewritten Ctrl+C/X/V command events are
  mapped back to shortcuts), conflicts auto-unbind last-wins, Clear/Reset
  All. Menus and toolbar tooltips read the live table.
- Deviation from the plan: `--opt=value` also parses in recipe text — the CLI
  funnels both spellings through the one shared parser.

### 2026-10-14 (menu taxonomy + UI design guide + toolbar rewrite)
- **Menu taxonomy** (Roadmap §1): `MenuGroup::Image` takes the eight pixel
  edits, Copy/Paste move to Edit, section separators and the menu bar render
  entirely from the registry (`MenuGroup::ALL`/`title()`,
  `starts_menu_section`, presentation-ordered `Command::all`) with invariant
  tests. `UI-DESIGN.md` is the new interface design authority.
- **Toolbar registry rewrite**: every toolbar button is now a `Command`
  dispatched through one table-driven loop — the five toolbar-only actions
  (Settings, Sidebar, Fit, Actual Size, Save Selection As) became registry
  commands with `None` binding rows, so they also appear in the File/View
  menus. Enable states come from `command_enabled` (toolbar Save is now
  disabled without an image — was always clickable), and tooltips render
  their shortcut hint from the binding table (no more hardcoded "(Tab)"-style
  text that would silently desync when rebinding lands). The mouse-mode
  button stays hand-placed: its label is the live mode name.

### 2026-10-14 (Image Information follow-up: layout, toggle, Ctrl+V, HDR fixture)
- **Info window layout bounded** — `Window::max_width(520)` plus truncated value
  labels (file name, path, Exif values); egui shows the elided full text on
  hover. `Ctrl+I` now **toggles** the window (was open-only) and the toolbar
  gains an info button next to the Settings gear; the toggle has a regression
  test.
- **Ctrl+V on an image clipboard** never reached the app: egui-winit reads the
  clipboard as *text* and `return`s before emitting anything when that read
  fails. Fixed by **vendoring `egui-winit`** (`vendor/`, `[patch.crates-io]`,
  one hunk: fall through to the key event when there is no text) — the
  registry's raw-key fallback then fires and Photon reads the image itself.
  `VENDOR_NOTES.md` documents the hunk and the upgrade steps.
- **Manual-test fixtures**: the generated `.hdr` was invalid — new-style RLE
  literal runs use the count byte as-is (a byte above 128 is a repeat run), not
  `128 + n`; regenerated and verified through the loader's exact decode path.
  The generator stays at `scratch/make_info_fixtures.py`.

### 2026-10-13 (Image Information + Exif panel, Roadmap §9)
- **`app/image_info.rs`**: a headers-only probe — one decoder parse yields
  format, colour depth (incl. sub-8-bit/indexed layouts), alpha, and the raw
  Exif/ICC/XMP/IPTC blocks; `.dds` goes through `image_dds` (the `image` crate
  cannot read BC4/5/7) for dimensions + compression family. `jiff` dates,
  `humansize` sizes.
- **`ui/info_window.rs`**: File/Image/Metadata rows, cubemap/array frame counts,
  colour space + HDR, and the Exif tag table; probes on a background thread and
  re-probes when the target changes. Opened by `Command::ImageInformation`
  (File menu, `Cmd/Ctrl+I`).
- **`app/exif.rs`**: kamadak-exif wrapped into IFD/tag/value rows (IFD named via
  `tag.context()`), capped at 200, malformed blocks yield none. Dep added:
  `kamadak-exif 0.6.1` (packaged as `exif`).
- Tests: 153 → 165. Still open in §9: Exif/IPTC/XMP preservation on save, ICC
  colour management, DPI (unavailable in `image` 0.25).

### 2026-10-13 (registry spine: ImageOp + recipe text, Roadmap §1/§5)
- **One operation vocabulary**: `app/image_op.rs` holds `ImageOp` (directional
  rotates, flips, grayscale/negative, `Resize{w,h,filter}`, convolution filters,
  crop-as-margins), `apply()`, and the moved `ResampleFilter`/`FilterKind`/
  `convolve`. The duplicated `batch::Operation`/`apply_operations` and
  `edit::EditOp` are gone — transforms have the single `edit::Rgba`
  implementation, resize/filter stay on `imageops`/`convolve`. The editor and
  the registry dispatch `ImageOp`s directly (crop-from-selection builds
  margins); batch gains crop at the engine level.
- **The Appendix-B text form**: `to_cli`/`from_cli`/`recipe_text`/`parse_recipe`
  — the serialisation the CLI (§10) and rebinding will reuse. Documented
  superset: `/resize:(W,H[,filter])` (Appendix B has no filter slot); `%` and
  free rotation are rejected with clear errors.
- **Batch recipe import/export** (§5's remaining item): the Convert window shows
  the chain's recipe text (per-step switch tooltips), copies it to the clipboard
  and imports from it. No TextEdit, deliberately — `input.rs` takes Ctrl+C/V at
  the app layer. A failed import reports an error and leaves the chain intact.
- Tests: 145 → 153 (round-trips, Appendix-B parsing, crop/chain application).
- Deviation from the plan: the recipe UI landed with the spine instead of via a
  subagent — it is the parse side's only consumer, and landing it separately
  would have meant a warning-bearing intermediate commit.

### 2026-10-13 (shader M4: HDR + tonemap)
- **Float/HDR path**: EXR/HDR decode via `into_rgba32f()` (was clamped through
  `to_rgba8`) and float/BC6H DDS via `SurfaceRgba32Float`, packed to
  `DecodedFormat::Float16` (LE `f16`) and uploaded as `Rgba16Float` — filterable
  in core WebGPU with no device feature, so no capability branch (chose half
  over `Rgba32Float`+`float32_filterable` for exactly that reason; halves VRAM
  for big cubemaps).
- **Tonemap**: `Globals` gained `hdr_source`/`exposure` (the struct stays 64
  bytes); the shader applies exposure (EV, persisted setting + Settings slider)
  then Reinhard, then the M3 display encode. 8-bit linear sources still get
  gamma-encode only; sRGB sources still pass through.
- Info bar shows `Linear`/`sRGB` plus an `HDR` chip. Smoke-verified: a 4×
  gradient EXR renders tonemapped (not clipped), logged as
  `Float16`/`Linear`. GPU test asserts the tonemapped byte (231) and that +1 EV
  brightens it (242). Tests: 139 → 145.
- Known limit (open): copy/save of an HDR image still re-decode to 8-bit; the
  tonemap operator is fixed to Reinhard.

### 2026-10-12 (UI polish + cleanup pass)
- **Dracula theme fixed** — it was only half-applied. egui buttons and
  checkboxes read `weak_bg_fill`/`bg_fill` per widget state, and the theme
  set only `bg_fill`, so button backgrounds fell back to egui's default grey
  and the `hovered.bg_fill = purple` override was dead; selected items
  (sidebar row, layer buttons, combo entries) used egui's default blue
  `selection`. Now both fills are set per state (rest `#44475a`, hover
  `#6272a4`, pressed/selected accent `#bd93f9`), `selection.bg_fill` is the
  accent with dark text, `fg_stroke` is Dracula foreground so labels are not
  default grey, and `extreme_bg_color` matches. Palette lives as `pub(crate)`
  consts in `app/theme.rs`, shared with the sidebar and overlay.
- **Light theme gets the font size** — the font-size slider only re-applied in
  dark mode, so it was a no-op in light mode. Both themes now go through
  `PhotonApp::apply_theme(dark, size)` (startup, font-size change, theme
  toggle).
- **Toolbar**: the sidebar toggle no longer shares the prev/next caret icons
  (`SIDEBAR_SIMPLE`), and the mouse-mode button, gear, sidebar and prev/next
  carry hover text.
- **Comment cleanup**: removed narration comments in `ui/overlay.rs`; the
  Settings sharp-scaling comment claimed the toggle "has no effect until then"
  — sharp scaling has been live since M1/M2, so that was stale. Overlay icon
  spacing unified (8px).
- **Window**: minimum inner size 640×480.
- No logic changes; 139 tests still green, build and clippy warning-free.

### 2026-10-12 (shader M3: native BCn upload + colour-space model)
- **Native BC upload** (Roadmap §5b, shader M3): a BC1–BC7 DDS uploads its
  compressed mip-0 surfaces straight to VRAM when the device supports
  `TEXTURE_COMPRESSION_BC` and the image fits one texture — no CPU decode.
  `DecodedFormat { Rgba8, Bc(BcKind) }` + `DecodeOptions { allow_bc, max_dim }`
  + `load_image_opts`; `load_image` still returns RGBA8 for batch/clipboard/save.
  The render path is format-aware: RGBA8 keeps chunked tiling, a BC layer is one
  non-sRGB BC texture (`bytes_per_row = block_copy_size * ceil(width/4)`).
  Fallbacks: no feature, Bc6h/float, uncompressed, oversize → CPU decode.
  No new pipeline or WGSL sampler change (a pipeline doesn't depend on the
  sampled texture's format).
- **Colour-space model**: `ColorSpace { Srgb, Linear }` on `DecodedImage`,
  carried to `RenderImage` and `PhotonApp::current_color_space` (info-bar
  readout). Verified the pass is display/gamma-space (egui prefers a non-sRGB
  surface and emits sRGB-encoded values), so an sRGB image is stored in a
  **non-sRGB** texture and passed through, and a **linear** source (EXR/HDR,
  non-sRGB DDS) is encoded to display in `image.wgsl` (`gamma_from_linear_rgb`
  + the `Globals::linear_source` flag) before tint. Existing appearance is
  unchanged for PNG/JPEG/legacy-DXT (sRGB); non-sRGB-flagged DDS and EXR now
  render correctly (they were previously shown linear-as-if-encoded).
- GPU test uploads a hand-built BC1 texture and reads back the sampled pixel
  (skips without the BC feature). Tests: 131 → 139.
- Deviation from the plan: no `*UnormSrgb` texture variants — in a gamma-space
  pass they would hardware-linearise and show wrong; the flag drives a shader
  encode instead. The colour-space field is the substrate for §9 ICC and M4 HDR.

### 2026-10-12 (editing + viewing polish + batch polish)
- **Interactive editing wired** (Roadmap §4): `apply_edit`/`undo_edit`/`redo_edit`
  apply rotate/flip/crop/grayscale/negative to the displayed image and re-upload
  it built on the main thread — deliberately *not* through the loader worker and
  kept out of the LRU cache, so the cache holds only unmodified disk images and a
  cache-hit copy/save always matches the screen. Undo history cleared on target
  change / paste. Eight edit commands + Undo (Cmd+Z) / Redo (Cmd+Shift+Z) added to
  the registry. The temp `#[allow(dead_code)]` on `mod edit` is gone.
- **Fit window / centre / zoom-to-desktop + `ZoomLock`** (Roadmap §3): `FitWindow`
  (don't / enlarge-if-smaller / always) with monitor clamping, `centered_window_pos`,
  `zoom_to_desktop`, a persisted `fit_window` setting + Settings combo, and View-menu
  actions. `ZoomLock` wired: persisted `lock_zoom` + Settings checkbox + View toggle,
  overriding the navigation reset policy. The `#[allow(dead_code)]` on `mod view` is gone.
- **Registry-driven menu bar**: File/Edit/View menus built from `Command::all()` +
  `menu_group()` + `command_enabled()`, so the registry's name surface is live and a
  new command joins a menu by declaring its group. Removes the `impl Command` allow.
- **Batch polish** (Roadmap §5/§5b): the seven convolution filters as the retained CPU
  path (Appendix A kernels), `SaveOptions` (JPEG quality + PNG compression) threaded
  through encode/convert_file/run_batch, and a determinate progress bar
  (`run_batch_with_progress` + `BatchMessage::Progress`).
- Tests: 103 → 128.
- Deviation from the plan: edits are re-uploaded on the main thread rather than through
  a new `WorkerMessage::Replace`, to avoid caching an edited texture under the original
  path (which would desync copy/save from the display).
- Not done (still open): the interactive `OverwritePolicy::Ask` dialog; WebP/TIFF save
  options (unavailable in `image` 0.25).

### 2026-10-11 (render fixes)
- Canvas drew nothing: `callback_resources` (TypeId-keyed) had `Arc<ImageRendererState>`
  inserted but looked up as `ImageRendererState` → both callback hooks bailed
  silently. Now via `insert_into`/`from_resources`.
- Wrong scale / zoom-in clamped to the viewport: egui-wgpu sets the callback
  viewport to rect∩clip. Absolute-pixel coords + a full-target viewport override
  in `paint` (scissor does the clipping). Tile quads carry their sub-rect, so
  oversized tiling places tiles.
- Removed the nearest sampler; sharp scaling snaps the sample coord to the texel
  centre in `image.wgsl` over the one linear sampler.
- New headless offscreen draw test (103 tests).

### 2026-10-11 (batch 4: GPU harness, batch UI, editing core)
- **GPU test harness** (`render.rs` `gpu_tests`): headless adapter; the real
  render pipeline is asserted to build on the GPU and a compute pass round-trips
  — both skip with no adapter. AGENTS' "don't unit-test wgpu" rule replaced.
- **Batch Convert window** (`ui/batch_window.rs`): file list, format/quality/
  folder, operation chain, non-blocking `rayon` run, per-file status.
- **Editing core** (`app/edit.rs`): rotate/flip/crop/grayscale/negative +
  bounded whole-image undo (canvas wiring pending).
- 102 unit tests; build and clippy warning-free.

### 2026-10-11 (batch 3: viewing + batch engine)
- **Concern split** — `AppSettings`/`SortMode`/`ZoomReset` moved to
  `app/settings.rs` (re-exported) to cut `app.rs` contention.
- **Pixel readout + tile-repeat view** (Roadmap §3).
- **Batch conversion engine core** — `app/batch.rs` (Roadmap §5; `rayon`
  `par_iter`).
- 80 unit tests; build and clippy warning-free.

### 2026-10-11 (batch 2: viewing/extras)
- **Exif auto-rotate on load** — orientation applied at decode in
  `image_loader.rs` (image crate API; dims swap for 90/270).
- **Fit-mode setting + `Fit`/`100%` toolbar buttons** — `AppSettings.fit_mode`
  drives the canvas fit; buttons re-fit / reset to 100%.
- **Codecs** — `image` features tga/pnm/ico/hdr enabled (in-crate, no new
  deps); `dir_walker::SUPPORTED_EXTENSIONS` is now the single source of truth
  and the Open dialog reuses it.
- 60 unit tests; build and clippy warning-free.

### 2026-10-11 (roadmap intake + first parallel workstreams)
- Docs: `Roadmap.md` added (forward feature map; scope fixed by a scoping
  review — see its §0/§12). `Todo.md` re-pointed at it.
- **Concern split** (mechanical): `src/main.rs` reduced to bootstrap;
  panel bodies moved to `ui/{toolbar,info_bar,sidebar,settings_window,overlay}.rs`,
  the shortcut scanner to `input.rs`. 29 tests stayed green.
- **Command registry** (`Roadmap.md` §1, step 1): `Command` enum +
  `default_bindings()` + `PhotonApp::run_command()`; `take_commands()` scans
  the table; `main.rs` dispatches through it. Registry is now the single
  key→action source. CLI/params/menus/rebinding are the follow-ups.
- **Typed `DecodeError`** (`Roadmap.md` §8): replaces the string-prefix
  classification.
- **`app/view.rs`** (`Roadmap.md` §3): pure `FitMode` / `fit_zoom` /
  `zoom_to_fill` / `ZoomLock` geometry (wiring pending).
- 51 unit tests; build and clippy warning-free.

### 2026-10-11 (shader pass)
- Image canvas renders through a custom wgpu pipeline (WGSL, M1/M2):
  shader-based sharp scaling (nearest when magnified, per `use_sharp_scaling`),
  per-frame uniform viewport/tint transform.
- Chunked viewing: oversized images split at the GPU's max texture dimension
  and reassembled in image space; the oversized-image rejection is gone.
- Texture lifecycle simplified to wgpu refcounting (`Arc<RenderImage>`);
  manual free bookkeeping deleted. Ctrl+C copies the error message text
  while the error overlay is up.

### 2026-10-11 (review-fix pass)
- Sampler-based sharp scaling reverted (samplers stay linear; the feature is
  shader-pass work — the dual-sampler approach wasn't the design).
- Fullscreen on F11 instead of Enter.
- Global no-selectable-text rule (fixes offset selection cursor on overlay
  text and the sidebar jump on modifier presses — same root cause).
- Copy / save-selection / save-as no-op while the error overlay is up.
- GPU texture limit raised to 16384 (clamped per adapter); tiling of truly
  oversized images remains a shader-pass item.

### 2026-10-11 (quick-wins pass)
- `use_sharp_scaling` wired (was dead since introduction): every layer
  registered with linear + nearest samplers, live toggle in Settings.
- Neighbor-pixel intermediate display removed: while loading, the previous
  image stays under the spinner until the target arrives.
- Drag-and-drop open (files and folders, via `open_path`) and Enter →
  fullscreen toggle (Plan.md input parity).
- Folder watching via `notify-debouncer-full`: debounced re-walk on changes;
  the displayed image stays selected and is not reloaded unless its mtime
  changed on disk; vanished files land on the nearest entry.

### 2026-10-11 (follow-up passes)
- Ctrl+C/V shortcuts fixed (egui-winit rewrites them into
  `Event::Copy`/`Paste`; dispatch listens for the command events with key
  fallbacks; synthetic-input tests).
- egui-ecosystem adoptions: `egui-phosphor 0.12` icons, `log`+`env_logger`
  (filter `photon=info,warn`), `rfd 0.17`, `lru 0.18.5`.
- Config via serde + RON (`config.ron`, `directories` crate,
  `PHOTON_CONFIG_DIR` override); `ZoomReset` setting (always /
  dimension_change / never); GUI-vs-config parity for `dark_mode`.
- All DDS layers viewable: per-face textures, bottom-bar face/layer
  selector, copy/save follow the displayed layer (cap 64 layers).
- Oversized-texture guard in the worker (max_texture_dimension_2d +
  zero-extent), error overlay instead of async wgpu failure.
- Zoom resets only on dimension change by default (`ZoomReset`).
- Copy/save reuse the loader's decoded bytes (`active_rgba`), re-decode only
  as fallback.
- Save results surface as transient bottom-bar text (plain, per house rule).
- Open-dialog filter includes dds/exr. Unused deps removed.
- Warning-free build; egui 0.34 panel API migration.

### Earlier passes
- Save / Save Selection As (background encode, format picker).
- Loader errors surfaced in the UI (`StatusOverlay::Error`/`UnsupportedFormat`).
- DDS decode via image_dds (BC1–BC7, DX10).
- Sidebar sorting UI; keep-zoom option (superseded by `ZoomReset`).

---

## Out of scope / reference only

- `examples~/`, `gemini/`, `iced.md`, `Plan.md`, `scratch/`, `agents/all.txt` —
  AI scratch and historical design docs. Not part of the product. (`Plan.md` is
  the original design vision and predates the shader pass; trust `src/` over it.)
- `Roadmap.md` — the forward feature map (tracked, unlike the files above).
  Long-horizon plan; this file pulls the near-term items out of it.
- `DDS-investigation.md` — investigation record; its short-term mitigations
  shipped (size guard + per-layer decode). `/tmp/ddstest` is obsolete.
- GUI framework decision: **stay on egui** (reviewed 2026-10-11 against
  iced/Slint/gpui — `PaintCallback` is the sanctioned shader hook; Slint is
  GPL-licensed; iced's Shader widget is the only credible alternative if
  egui's callback path ever proves fighty).
