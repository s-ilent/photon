# Texture inspection sidebar — design

Spec agreed with the user 2026-10-24. This file is the implementation brief;
the user's answers below are decisions, not suggestions. Items marked OPEN are
left to the implementer within the stated constraints.

## Panel

- **Toggleable, manual only.** A registry command (with a menu placement and
  shortcut per the registry rules) opens/closes it; it never auto-appears.
- **Position: opposite the file list — the right side by default.**
  Configurable in settings (Preferences). Its width persists like the file
  sidebar's does (committed on drag end, clamped, `#[serde(default)]`).
- OPEN: exact Preferences page/placement and default width — follow
  UI-DESIGN.md and the sidebar-width persistence pattern.

## Cards

- One card per sub-image. Cards stack vertically, scrollable.
- The sub-image is **centred** in its card.
- Top-right corner of each card carries a text caption identifying it:
  `[frame] 0001`, `[cubemap orientation] -X`, `[mipmap level] 0` (analogous
  wording for texture-array layers and ICO pages).
- **Card max-height = sidebar width / 2.**

## Sub-image families

- Animation frames (GIF/APNG/WebP) — the frame axis.
- Cubemap faces and texture-array layers — the existing layer axis.
- Mipmap levels (DDS) — today only mip 0 is decoded
  (`decode_layers_mipmaps_dds(.., 0..1)`); the header knows the mip count
  without decoding, so cards for unloaded mips can exist before their pixels
  do.
- **ICO/cursor pages — in scope.** `image` 0.25 exposes no ICO page iteration,
  so this workstream adds our own ICO directory parser for the page list +
  per-entry decode (this supersedes the deferred "Multipage TIFF / ICO pages"
  item for ICO only; TIFF stays deferred).

## Loading

- **Lazy:** scrolling a card into view loads it if unloaded, on the
  background workers, into a **separate thumbnail buffer** — the card pixels
  never enter the canvas texture cache.
- **Thumbnails: full decode, then downscale.** Decode the sub-image fully on
  the background thread and downscale to the bounded card size (user's
  choice; a RAM spike for a huge mip 0 is accepted).

## Interaction

- **Clicking a card displays that sub-image in the canvas**: seeking that
  animation frame, switching cubemap face / array layer, viewing that mip
  level (decoded and uploaded on demand). The selection drives copy/save,
  consistent with how the face/layer selector already follows the displayed
  layer.
- OPEN: copy/save of a selected non-zero mip writes that mip's pixels —
  confirm the status-note wording when implementing.

## OPEN (implementer judgement, within the above)

- Card visual design per UI-DESIGN.md (no selectable text, theme tokens).
- The mip-level display path: whether a displayed mip reuses the tile
  pipeline with a per-mip `RenderImage` or a simpler direct upload.
- Unload policy for scrolled-out thumbnails (bounded LRU is expected).
