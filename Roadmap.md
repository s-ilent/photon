# Roadmap — Photon

Forward-looking feature map. `Todo.md` is the near-term, moving worklist; this
file is the long horizon — *our* scope, grouped by capability, with the
concrete behaviours and algorithms worth copying and an explicit list of what
we are **not** building.

**Provenance.** Distilled from a study of a mature, long-running reference
image viewer/toolkit used as a feature benchmark. Clean-room: we copy what the
tool does and how it is wired, never its code, artwork, or translated strings.

**Scope was fixed by a scoping review on 2026-10-11.** The decisions below are
the product's ceiling — a feature that is out of scope stays out unless the
scope itself is revisited. Checkboxes: `[x]` shipped, `[ ]` planned.

---

## 0. What Photon is — and is not

**Photon is:** a fast, zero-latency viewer for huge folders; a texture/HDR
inspector (DDS mips/arrays/faces, EXR); a full thumbnail browser; and a set of
batch tools. It reads far more than it writes.

**Photon is not:** a general image editor, a media/presentation suite, or a
shell-integration layer for the OS it happens to run on.

| Area | Decision |
| --- | --- |
| Core | Viewer + inspector + full browser + batch tools |
| Interactive editing | **Light only** — rotate, flip, crop, grayscale, negative |
| Batch processing | **Rich** — format conversion, resize, filters, and the light edits as chain steps |
| Formats/codecs | **Broad** — all four tiers below, plus legacy raster |
| Browser | **Full** — views, sorting, filters, tree, preview pane, disk-cached thumbnails |
| Metadata | Exif panel, ICC, Image Info. *Not* IPTC/GPS panels |
| Scripting | Chainable CLI **and** per-command/key/mouse rebinding |
| Desktop | `.desktop` file, MIME associations, thumbnailer. *Not* wallpaper setter |
| Presentation | Fullscreen + manual paging only. *No* slide-show tool |
| Platform vestiges | Dropped — see §12 |

---

## 1. The architectural spine: a command registry

The most valuable idea in the reference is a **central command registry**: every
user-visible operation is one entry.

| Field | Meaning |
| --- | --- |
| command id | stable integer (menus, config, batch files) |
| handler | one function that does *everything* for that command |
| enable predicate | when the command is available (image loaded, animation, selection…) |
| name | human label |
| cli name | the switch that names it in the scripting language |

Menus, shortcuts, mouse modes, the CLI and the batch list all dispatch through
this table — which is why one rebinding system can reach every feature and why
CLI and batch recipes are the same thing.

**Handler contract.** `handler(target, command_id, params, flags)`: in
*interactive* mode it opens the command's options dialog, collects params, then
dispatches execute-with-these-params; in *replay* mode (silent flag, params
pre-filled) it applies directly. One handler, two modes, no duplicated code.

This is *the* prerequisite: key-rebinding (§10), the CLI (§10) and batch (§5)
are all just this registry driven from different sources. Build it first.

- [x] The command registry — a fieldless `enum Command`, the `default_bindings()` key table, `command_enabled()` gating and a single `run_command()` dispatch (`PhotonApp`) — not a struct row with an `id`/`enable` field, and there is no `AppState` type. *(2026-10-11: `Command` + `default_bindings` + `run_command`; 2026-10-12: `MenuGroup`/`command_enabled` driving the menu bar.)*
- [x] Menu presentation layer: File/Edit/Image/View taxonomy with section
      separators, all registry-driven; `UI-DESIGN.md` is the interface design
      authority (layout, menu placement rules, controls, dialogs,
      immediate-mode discipline). *(2026-10-14: `MenuGroup::Image`, Copy/Paste
      → Edit, `starts_menu_section`, `MenuGroup::ALL`/`title()`.)*
- [ ] Route menu, shortcuts, CLI and batch through the registry. *(Menu, shortcuts, toolbar and mouse gestures are routed; neither the CLI nor the batch window is.)*
- [x] Per-command params as a serialisable struct with `to_cli()` / `from_cli()` —
      the one text form shared by config, batch recipes and the CLI. *(2026-10-13:
      `app/image_op.rs` — one `ImageOp` vocabulary replacing the duplicated
      `batch::Operation`/`edit::EditOp`, with the Appendix-B text form shared by
      the CLI and the batch recipes. Config stores settings and shortcut
      overrides only — it does not carry `ImageOp`s.)*

## 2. Image model: frames over layers, and undo

Photon already models **layers** (DDS mip/array/cubemap). Add the orthogonal
**frame/page** axis (animated GIF/WebP, multipage TIFF, ICO/DCX). Edits walk the
whole frame list — duplicate, process, swap in, push one undo entry — so they
are frame-aware and undoable by construction.

- [x] Frame/page list per image: animated GIF/APNG/WebP decode into the frame
      axis, with play/pause, next/prev and an `N/M` counter in the info bar.
      Small animations stay fully resident; large ones keep a bounded window
      and fetch frames on demand (frame 0 displays immediately).
      *(2026-10-18. Extract current/all, a dedicated page-navigator strip, and
      multipage TIFF/ICO remain open; see Todo.md.)*
- [ ] Frame-aware pixel edits: walk the whole frame list. Edits are disabled
      while an animation is displayed for now.
- [ ] **Undo/redo stack** for edits as whole-frame-list swaps (needed at minimum
      for crop and rotate). *Command-history dialog is out of scope.*
- [ ] Pixel-format normalisation step on load so every operation sees a known
      format regardless of source depth/palette.

## 3. Viewing (all extras in scope)

Already in Photon: zoom-at-cursor, pan, next/prev, fullscreen, mouse-mode
cycling, DDS layer/face selection, shader sharp scaling, chunked oversized
images.

- [x] **Fit modes**: don't-fit / reduce-only-if-larger / always-fit; **fit
      window per axis** (don't / enlarge-if-smaller / always-resize) sizing to
      image + chrome so the canvas shows the image at 100%, and *centre
      window*. (A separate free "fit bigger image to window" toggle
      remains open.)
- [x] **Exif auto-rotate on load** — orient *before* fit/scrollbar math so the
      window sizes correctly; also in thumbnails.
- [x] **Zoom set**: 100 %, **zoom-to-desktop**, **lock zoom** across navigation.
- [x] **Tile-repeat ("seamless texture") view** — repeat the texture in a grid.
      *Distinct from Photon's chunked viewing* (which splits one oversized image
      at the GPU limit); this multiplies a small one. A tile-grid uniform.
- [x] **Status-bar pixel readout** — RGB / alpha / HTML hex (click to copy).
- [ ] **Alpha mask view** + transparency backdrop modes (checkerboard / solid /
      pattern).
- [ ] **Display-while-loading** low-res preview, with no resize on arrival.
- [ ] **Antialiasing toggle** (once the shader pass owns sampling).

## 4. Interactive editing (light)

The registry (§1) and frame model (§2) come first. This is the *entire*
interactive edit set — nothing else gets a menu item.

- [x] **Rotate**: left / right / 180. (Free rotate with a background colour for
      the exposed corners is still open.)
- [x] **Flip** horizontal / vertical.
- [x] **Crop** — undoable. (Transparency-aware / multi-frame refinements remain
      with the frame model, §2.)
- [x] **Grayscale** (integer luma) + **negative**.

**Note on the asymmetry.** Resize and the convolution filters are in the
registry (§1) because the batch chain needs them (§5), but they are *not*
surfaced interactively. If that feels wrong later, exposing them is a small
change — flagging it rather than deciding silently. **Colour depth/palette
conversion and dithering are out of scope**: format codecs handle their own
depth internally. **Filters are compute-shader work** — see §5b.

## 5. Batch tools

- [x] **Batch conversion**: output folder (auto-created), target format + its
      *save options*, per-file **status** rows, overwrite policy
      *ask / yes-to-all / skip*, continue-on-error, live progress, UI pumped
      between files. `rayon` `par_iter` underneath for the non-interactive
      policies; `Ask` runs serially and prompts per conflict. *(Done:
      folder/format/status/save-options (JPEG quality + PNG compression)/
      continue-on-error/live progress, plus the interactive prompt landed
      2026-10-18.)*
- [ ] **Batch operation chain** — the operations the chain can apply before
      saving:
      - [x] format conversion + per-format save options (the core; WebP quality
            and TIFF compression are unavailable in `image` 0.25);
      - [x] **resize** (explicit pixels; percent is rejected by the chain
            parser) with the resample-filter set (Appendix A);
      - [x] **rotate / flip / grayscale / negative**;
      - [x] **convolution filters** — blur, soften, sharpen, Gaussian 3×3/5×5,
            emboss, edge (Appendix A). *(CPU path landed 2026-10-12; the compute
            shader of §5b remains the target accelerator.)*
- [x] **Recipe import/export** as CLI text — landed 2026-10-13 on the §1 spine
      (`image_op::recipe_text`/`parse_recipe`): the Convert window shows the
      chain's switches, copies them out and imports from the clipboard.
- [x] **Batch rename**: mask with insertable tokens — file name/ext/size/date/
      time, image width/height/bpp, and `<Counter.start,step,digits>`
      (zero-padded); search-and-replace; live preview. Landed 2026-10-18 on
      the staged file list, with a background probe for the image attributes
      and conflict-checked two-phase in-place renames. **Deferred:** the
      reorderable rules list (order matters for counters) — the mask is one
      expression for now.

## 5b. Filters: compute shader (future), CPU fallback retained

**Direction (2026-10-11): image filters should move to a `wgpu` compute pass**
(input texture → output texture) — faster than CPU loops, especially for
convolution. This is a *future* direction, not a now-mandate:

- **Keep the CPU implementations as the fallback path.** Core functions must
  work without a GPU (headless, no adapter, exotic formats); today's
  `app/batch.rs` operations and the Appendix-A kernels are that fallback. Do
  **not** delete them when the compute path lands — the compute pass is an
  accelerator, not a replacement.
- **Resampling (resize) stays CPU** for now (decided 2026-10-11).
- Convolution and future effect filters are the compute-shader target; the
  Appendix-A kernels are their specs.

Consequence: the CPU batch engine keeps the cheap chain steps (format, resize,
rotate/flip, grayscale/negative); when a filter step is added before the
compute path exists, it runs on the retained CPU path. Later, filters gain a
GPU path sharing kernels with any interactive preview.

**GPU test harness — shipped 2026-10-11.** `#[cfg(test)] mod gpu_tests` in
`src/render.rs` — an in-crate test module, not a `tests/` integration test.
`headless_device()` acquires a headless adapter (Vulkan is available on this
machine, `None` when no adapter exists, so the tests skip cleanly), and a
trivial compute pass anchors the harness as the substrate for the
compute-filter work and the existing render pass. AGENTS.md's old
"don't unit-test wgpu" rule was replaced with "use this harness".

**Native-format upload (shader M3) — shipped 2026-10-12.** BC1–BC7 DDS bytes now
upload straight to VRAM (no CPU decode) where the device supports
`TEXTURE_COMPRESSION_BC` and the image fits one texture; the CPU decode is the
fallback. This introduced the **colour-space model** (`ColorSpace` on the image:
`Srgb`/`Linear`) because the canvas is a display/gamma-space pass — the field is
what EXR/HDR/RAW and the ICC output profile (§9) key off.

**HDR + tonemap (shader M4) — shipped 2026-10-13.** EXR/HDR and float/BC6H DDS
decode to half-float (`Rgba16Float` textures, no device feature needed) so
values above 1.0 survive; the shader applies exposure (EV, persisted setting)
then Reinhard before the display encode. Open: a tonemap-operator selector
(ACES etc.), wide-gamut SDR, and HDR copy. HDR save writes lossless PQ JXL when
`jxl-encode` is on; the SDR fallback stays 8-bit. A scRGB HDR surface is
available through the vendored `egui-wgpu` hook (`Settings -> View -> HDR
output`, Auto by default, restart to apply); Windows scRGB uses the 80-nit
reference and scales SDR content by the reported SDR white level.

## 6. Panorama creator

- [ ] Horizontal / vertical stitch by **concatenation** (no feature matching:
      images are scaled and placed), with width/height methods *fit-to-largest /
      smallest / first / custom*.

## 7. Browser (full)

A real thumbnail/files browser — treat as its own arc.

- [ ] Views: thumbnails, icons, small icons, list, details; sortable,
      drag-rearrangeable columns.
- [ ] Sort by name / extension / **dimensions** / size / date, descending toggle.
- [ ] Filters: supported-only, show folders, show hidden files.
- [ ] **Persistent thumbnail cache** — on/off, max size, custom directory
      (survives sessions); Exif-aware thumbnail rotation.
- [ ] Folder tree, folder history bar, preview pane (with splitter).
- [ ] Archive icons; browse *into* archives (see §8).
- [ ] File ops: new folder, copy, move, delete, rename, properties;
      drag-and-drop everywhere. **Delete is permanent with a confirmation**
      (trash-spec integration is out of scope, §12).

## 8. Codecs & formats (broad)

Photon ships the `image` crate formats, DDS (`image_dds`) and EXR. Add:

- [ ] **Quick wins** (mostly `image` crate already): QOI, Radiance HDR, TGA,
      PCX, ICO, PBM/PGM/PPM.
- [x] **JXL** decode (`jxl-oxide`; SDR and PQ/HLG), plus optional JXL output
      behind the non-default `jxl-encode` feature (`jxl-encoder`, AGPL).
      **SVG/SVGZ** raster (`resvg`) remains.
- [ ] **Lossless JPEG transform** — rotate/flip/90/180/270 without re-encode,
      marker policy keep-all / keep-comment / strip (`turbojpeg` transforms);
      also exposed as a shortcut-level *lossless rotate*.
- [ ] **Archive browsing** — images inside CBZ/zip (`zip`), CBR/rar (`unrar`),
      CB7/7z (`sevenz-rust`); treat an archive as a folder to page through.
- [ ] **Heavy formats** (larger deps): HEIF/HEIC (`libheif-rs`), AVIF, JPEG2000
      (`jpeg2k`), RAW (`rawler`/`rawloader`).
- [ ] **Legacy raster kept**: TGA, SGI, PIC/CEL, PDN, PSP, CDR, MBM, WPG, LBM,
      MAC, SPR, ANI, XCF, XPM… (carry what the `image`/dedicated crates give us;
      no bespoke work).
- [x] **Dropped**: WMF/EMF vector metafiles (Windows-only).

Cross-cutting:

- [ ] **Decode-error enum** — the fixed vocabulary (no error, unsupported type,
      unknown, out of memory, colour not supported, read error, write error,
      invalid data, file not found, aborted, grayscale only, other components
      required, size not supported, can't get information). Replaces the brittle
      `"Failed to decode"` string-prefix classification; pair with the
      `thiserror` reintroduction in `Todo.md`.
- [x] **Content-based format detection** — sniff bytes, honour them when the
      extension lies. DONE 2026-10-24:
      decode, probe and the animation gate route by sniffed magic bytes
      (`image_loader::detect_format`, extension fallback for TGA) — see the
      Todo.md Done log. The rename offer is explicitly out of scope
      (2026-10-24).

## 9. Metadata & colour

- [x] **Exif panel** (~90 tags: camera, exposure, flash, WB, metering) — landed
      2026-10-13 (`app/exif.rs` + the Image Information window's tag table:
      every tag kamadak-exif reports, grouped by IFD).
- [x] **Preserve metadata on save** (optional; Preferences → General, default
      on) — landed 2026-10-18 (`app/metadata.rs`): byte-level injection after
      encode, from the source file's raw blocks. JPEG: APP1 Exif, APP1 XMP,
      APP13 IPTC, APP2 ICC (chunked at 65519 payload bytes). PNG: `eXIf`,
      `iTXt` (XML:com.adobe.xmp), `iCCP` (zlib, exact CRCs). WebP/TIFF/GIF/BMP/
      TGA/PNM are a best-effort no-op. Saver and batch share the setting;
      pasted images write none, and existing segments are never duplicated.
      The copied Exif block is sanitised before it is written: IFD0
      `Orientation` becomes 1 (the loader already rotated the pixels), IFD0's
      next-IFD offset becomes 0 so the stale embedded thumbnail is never
      resolved, and the Exif IFD's `PixelXDimension`/`PixelYDimension` become
      the saved image size. A malformed block is left untouched.
- [ ] **Image Information** — dimensions, colour depth/palette, frames, pages,
      compression, transparency method, file size/date, DPI (+ original size
      from DPI), progressive/interlaced, ICC profile button.
- [x] **ICC colour management (display side)** — landed 2026-10-18
      (`app/icc.rs` + `image.wgsl`): for an 8-bit sRGB source the loader thread
      reads the embedded RGB block (`image_info::read_blocks`), builds a 33³
      RGBA8 LUT to sRGB with one `qcms` transform (cached per ICC-block hash),
      and uploads it as a `texture_3d`; every tile binds it at binding 2 and
      samples it with the existing linear sampler. `Globals::icc` gates the
      mapping, and Preferences → View → "Apply embedded ICC profiles"
      (default on) toggles it live. No-profile, BC, and linear/HDR images bind
      a 2³ identity cube and the flag stays off. **Save-side stays faithful by
      design**: copy/save keep the original encoded pixels and the ICC profile
      (metadata preservation), not sRGB-converted bytes. Still open: input
      profile for *untagged* images, output profile (display / sRGB / custom),
      rendering-intent choice, 16-bit LUTs, non-RGB profiles.
- **Out of scope:** IPTC and GPS *editing panels* and GPS→map URLs. (IPTC/XMP
  are still *preserved* on save, per the line above.)

## 10. Config, rebinding & scripting

Photon persists `config.ron` (serde + RON). Extend it, and build both faces of
the registry on top.

- [x] **Per-command rebinding (keyboard)**: `shortcut_overrides` deltas in
      `config.ron`, applied over the defaults into `PhotonApp::bindings`; the
      Settings Shortcuts section captures a key (Esc cancels; the rewritten
      Ctrl+C/X/V command events map back to shortcuts), conflicts auto-unbind
      last-wins, Clear/Reset All. Menus and tooltips read the live table.
      (2026-10-14)
- [x] **Mouse-mode mapping**: gesture → action, presets by mode. Left/middle/
      right drag, wheel up/down and double-click each resolve through the
      active preset (Browse/Navigate/Select) to one action; the defaults
      reproduce the old per-mode behaviour exactly. Settings → Mouse edits the
      active preset (per-gesture combos, Reset Preset); `mouse_presets`
      persists in `config.ron` with per-gesture fallback for missing, unknown
      or disallowed entries. (2026-10-18)
- [x] **Chainable CLI**: `photon [--switch [arg]]… files…`, executed
      left-to-right, the same serialisation as batch recipes (Appendix B —
      reskinned to `--` arguments 2026-10-14; POSIX paths start with `/`).
      Per-image pipeline switches (`--crop --filter --flip --grayscale
      --mirror --negative --resize --rotate`) and application switches
      (`--save <path>`, `--settings`, `--help`). Environment variables expand.
      Ops are transient viewer edits; `--save` writes an explicit output and
      never touches the input unless named. Two or more file arguments form a
      transient playlist. (2026-10-14) **`/slide`, `/wallpaper`, `/print` are
      out**, as are `--browse` (until §7) and the `--save` quality flags
      (reserved).
- [ ] Config key inventory to grow: **View** (fit modes, AA, display-while-
      loading, centre, zoom, page navigator); **Scrolling** (smooth scroll,
      step); **Misc** (use-undo, ignore-errors, ask-to-overwrite,
      ask-to-save-at-exit, loop-dir + notify, single-instance,
      save/restore-position, rename-incorrect-extension); **Full screen**
      (hide cursor/scrollbars, show filename); **Toolbar** (button size, wrap,
      flat style).

## 11. Desktop integration

- [ ] A **`.desktop` file**, **MIME associations**, and a **thumbnailer**, so
      Photon slots into the file manager and "Open with".
- **Out of scope:** "set as desktop wallpaper" (per-DE tools) and freedesktop
  trash-spec integration.

## 12. Out of scope (decided — do not re-add without revisiting scope)

Vestiges of the reference's Windows-era surface, plus a few features that don't
fit a read-mostly viewer:

- **TWAIN / scanner acquisition** — ancient Windows API; SANE not wanted either.
- **Shell extension / context-menu handler** — replaced by §11.
- **Total Commander Lister/Packer plugins** — drop.
- **Slide-show EXE/SCR export; registration/donation code** — drop.
- **WMF/EMF** metafiles — Windows-only.
- **Slide-show tool** (file list, transitions, auto-advance, randomise) — full
  screen stays manual paging.
- **Screen-capture tool**; **animation editor**; **multipage-image creator**;
  **print**.
- **IPTC / GPS editing panels**; GPS→map URL.
- **Colour-depth / palette conversion, palette edit/import/export, dithering.**
- **Set-as-wallpaper**; **move-to-trash**.
- **Command-history dialog.**

## 13. Suggested build order

Mapped onto the existing arcs (`Todo.md`: shader milestones M1–M5).

1. **Command registry + params serialisation** (§1) — prerequisite for §5, §10. *(Done 2026-10-13.)*
2. **Near-term viewing polish** (§3): fit modes, zoom set, Exif auto-rotate,
   pixel readout, tile-repeat view. Small, high-visibility.
3. **Batch conversion + chain**, and **batch rename** (§5). The chain's filter
   steps wait on the compute path (§5b); resampling stays CPU.
4. **Editing core** (§4): rotate / flip / crop, grayscale / negative, undo.
5. **Metadata** (§9): Exif panel + Image Info; ICC when the shader pass is ready.
6. **Browser** (§7) with the persistent thumbnail cache; then **desktop
   integration** (§11).
7. **Panorama** (§6).
8. **CLI + rebinding** (§10) — done 2026-10-14 (mouse-mode mapping remains).
9. **Broad codec expansion** (§8) — JXL, SVG, archives, lossless JPEG, RAW.

The shader arc (`M3` BCn, `M4` HDR/tonemap, `M5` cubemap view, the **GPU test
harness** and the future **compute filter pass** of §5b) runs in parallel and is
orthogonal; it just has to be kept, not bolted on.

---

## Appendix A — algorithm & pixel-behaviour reference

Standard definitions; verified from the reference.

**Grayscale luma (integer):** `gray = (77·R + 150·G + 29·B) >> 8`
(weights sum to 256).

**Convolution filters** (one generic routine; each supplies kernel, divisor,
bias, amount). In scope for the batch chain (§5):

| Filter | Kernel (3×3 unless noted) | Divisor / bias |
| --- | --- | --- |
| Blur | all 1s | ÷9 |
| Soften | 1 1 1 / 1 **8** 1 / 1 1 1 | ÷16 |
| Sharpen | −1 −1 −1 / −1 **15** −1 / −1 −1 −1 | ÷7 |
| Gaussian 3×3 | 1 2 1 / 2 4 2 / 1 2 1 | ÷16 |
| Gaussian 5×5 | 0 1 2 1 0 / 1 3 4 3 1 / 2 4 8 4 2 / 1 3 4 3 1 / 0 1 2 1 0 | ÷52 |
| Emboss | 0 0 −1 / 0 0 0 / 1 0 0 | bias +127 |
| Edge | −1 −1 −1 / −1 **8** −1 / −1 −1 −1 | bias per record (unconfirmed) |
| Tint | not a kernel filter | *unconfirmed* — likely out |

**Resample filters** (kernel + support radius). In scope for batch resize (§5):

| Filter | Definition | Support |
| --- | --- | --- |
| Box | box | 1.0 |
| Bilinear | triangle | 1.0 |
| Bicubic | Mitchell–Netravali, B = C = ⅓ | 2.0 |
| B-Spline | cubic B-spline | 2.0 |
| Catmull-Rom | Catmull-Rom | 2.0 |
| Lanczos3 | sinc, a = 3 | 3.0 |
| Blackman | windowed, 0.42 / 0.5 / 0.08 | — |

**Batch status vocabulary:** *Success / Skipped / Aborted / Failure*, with
overwrite policy *Yes / Yes-to-all / No / Cancel*.

## Appendix B — parameter text grammar

One text form shared by the command line and batch import/export, serialised
through `image_op::to_cli`/`from_cli` (the `ImageOp` vocabulary). Decided
2026-10-14: the skin is `--` arguments, not the reference's `/switch:arg` —
POSIX absolute paths start with `/`, and `--` is the platform convention. The
command line additionally takes `--opt value` as well as `--opt=value`.

Implemented, case-insensitive:

- `--rotate left|right|180`; `--flip` (vertical); `--mirror` (horizontal);
  `--grayscale`; `--negative`.
- `--resize WxH[:FILTER]` — `1280x0` keeps the aspect; `0x0` is an error; a
  trailing `%` is rejected. FILTER: `lanczos3` (default), `nearest`,
  `triangle`, `catmullrom`, `gaussian`.
- `--filter blur|soften|sharpen|gaussian3|gaussian5|emboss|edge`.
- `--crop L,T,R,B` — margins trimmed from the edges, clamped.

Command-line application switches (`app/cli.rs`):

- `--save <path>` — writes the transformed first image to an explicit output,
  format from the extension (png/jpeg/jpg/webp/bmp/tiff). The input is never
  written unless it is named as the output. Decided 2026-10-14, superseding
  the reference's flag-only `/save`; quality flags stay reserved.
- `--settings`; `--help` / `-h`. `--` ends switch parsing.

Reserved (in the reference's grammar, not implemented): percent resize, free
rotation with an angle + background colour, `/depth:(bits,dither)`,
`/swapcol`, `/jpegtran`, `/panorama`, `/save --quality:N` style flags.
Out of scope: `/slide`, `/wallpaper`, `/print` (§12).

## Open questions (resolve by using the reference, not by guessing)

- Default keyboard / mouse bindings (read from a running copy's settings).
- Exact `Edge` bias; whether `Tint` is wanted at all.
- Format-detection order; thumbnail-cache file format.
- How Fit-image and Fit-window interact at the edges.
- Exact parameter-blob layout for commands not covered by Appendix B.
