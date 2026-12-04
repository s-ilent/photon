# JXL and HDR support: scope

Status: implemented 2026-12-05. This is the design record; implementation
deviations are noted in §4 (HDR save is lossless PQ u16, not lossy f32).

Decision recorded 2026-12-04: **HDR presentation is in scope.** It is sequenced
before JXL decode because it can be validated against the EXR, Radiance HDR and
float DDS sources Photon already reads, which de-risks the `egui-wgpu` fork before
codec work lands.

Encoder decision 2026-12-04: **`jxl-encoder` behind a non-default `jxl-encode`
feature.** Official binaries do not link it and stay MIT/Apache.

This document scopes three separable capabilities that the phrase "HDR output and
input, i.e. JXL files" can mean:

1. **JXL input.** Decode `.jxl` stills and animations, SDR and HDR, into Photon's
   existing `DecodedImage` / `RenderImage` pipeline.
2. **JXL output.** Encode `.jxl` from Save As, Save Selection As and Batch
   Convert, preserving HDR where the source has it. Today every save path is
   RGBA8.
3. **HDR presentation.** Present wide-range pixels to an HDR display instead of
   Reinhard-tonemapping them to SDR. This is independent of the file format and
   would also benefit EXR, Radiance HDR and float DDS.

They share a pixel model but have very different costs. Decode is contained.
Encode is pure Rust but AGPL, so it lives behind a non-default feature and never
enters official binaries. Presentation is gated by a vendored `egui-wgpu` patch
and per-platform display bring-up.

## 1. What Photon does today (verified in this tree)

| Layer | Current behaviour |
| --- | --- |
| Recognition | `dir_walker::SUPPORTED_EXTENSIONS` has no `jxl`. `image_loader::detect_format` returns `image::ImageFormat`, which has no JXL variant. |
| HDR decode | EXR, Radiance HDR and float/BC6H DDS decode through `image` to f32, then pack to `f16` (`DecodedFormat::Float16`) with `ColorSpace::Linear`. Values above 1.0 survive. |
| HDR display | `image.wgsl` multiplies by `exp2(exposure)` and applies Reinhard, then gamma-encodes into the 8-bit SDR surface. Nothing is ever presented above SDR white. |
| File output | `OutputFormat` is PNG, JPEG, GIF, BMP, TIFF, WebP, TGA. `encode()` takes `&[u8]` RGBA8. Batch re-decodes through `load_image` to RGBA8. |
| Copy/save source | `current_rgba` returns `(Vec<u8>, u32, u32)` and re-decodes HDR sources to 8-bit. This is a known open item in `Roadmap.md` §5b. |
| Colour spaces | `ColorSpace::{Srgb, Linear}` only. `ColorSpace::Linear` is produced by `color_space_for_format`, which keys off the detected `image::ImageFormat`. |
| Surface | eframe/egui-wgpu pick a non-sRGB 8-bit format (`Rgba8Unorm`/`Bgra8Unorm`). egui's shader emits gamma-space values. Photon's shader matches. |
| Metadata | `app/image_info.rs` probes through `image` plus a DDS branch. `app/metadata.rs` splices into JPEG and PNG only. |

## 2. Codec landscape and the license trap

The obvious crates are the wrong ones for this project.

| Crate | Version checked | License | Verdict |
| --- | --- | --- | --- |
| `jxl-oxide` | 0.12.6 | MIT OR Apache-2.0 | Decoder. Pure Rust, mature, permissive. |
| `jpegxl-rs` | 0.17.0 | GPL-3.0-or-later | Rejected. Wrapper is GPL even though libjxl is BSD. |
| `jpegxl-sys` | 0.14.0 | GPL-3.0-or-later | Rejected for the same reason. Also bindgen. |
| `jxl-encoder` | 0.3.4 | AGPL-3.0-only OR commercial | **Chosen encoder**, behind a non-default feature. Pure Rust, lossy and lossless, f32 linear input, PQ/HLG signalling, metadata, animation. |
| `zenjxl` | 0.2.1 | AGPL-3.0-only OR commercial | Rejected. Wraps `jxl-encoder` with no benefit here. |
| `gamut-jxl` | 0.5.0 | MIT OR Apache-2.0 | Alternative if `jxl-encoder` fails the HDR correctness gate. Permissive, but adds cmake and has no f32 input. |
| `gamut-jxl-sys` | 0.1.1 | MIT OR Apache-2.0 | Hand-written FFI, no bindgen. |
| `jpegxl-src` | 0.12.0 | BSD-3-Clause | Vendors libjxl 0.12.0 and drives cmake. |
| `libjxl-sys` | 0.7.2 | ISC | Works, but bindgen and a 4-year-old libjxl 0.7.0. |
| `kettle-jxl` | 0.1.0 | MIT OR Apache-2.0 | Runtime system-libjxl binding. Useful for dev, not for shipping. |

There is no permissive, pure-Rust JXL encoder. The pure-Rust encoder is AGPL or
commercial. A permissive encoder means linking libjxl, which costs a C++
toolchain in every build that carries it.

### 2.1 Source license versus binary license

Photon's source files can remain MIT OR Apache-2.0 while the dependency graph
contains a GPL or AGPL crate. A distributed binary that links that crate cannot
remain MIT-only.

Linking forms a combined work under the standard FSF reading, whether the link is
static or dynamic. Conveying that combined work carries the GPL or AGPL
obligations for the whole binary, including Photon's code inside it. MIT is
compatible in the inbound direction only: MIT code may be combined into a GPL
work, not the other way around. The MIT notice on Photon's files survives, but it
does not limit the recipients' GPL rights to the binary.

Consequences:

- Local builds and private use carry no obligations. The copyleft triggers on
  distribution.
- An official binary built with the dependency is GPLv3 or AGPLv3, not MIT. The
  release notes, README and about box must say so, and the Corresponding Source
  must be offered.
- AGPL's network clause is dormant for a local viewer. It activates if Photon ever
  serves images to remote users.
- A non-default Cargo feature that release builds never enable keeps release
  artifacts permissive. Users who build with the flag take the copyleft.
- A separate helper executable invoked over files or a CLI is commonly treated as
  a separate work. Photon stays MIT, but the shipped helper is GPL or AGPL and its
  source must be offered.
- A commercial `jxl-encoder` license removes the copyleft and keeps the pure-Rust
  build.

This is the standard community reading, not legal advice.

Decision recorded 2026-12-04: use `jxl-encoder` behind the non-default
`jxl-encode` feature. Official artifacts do not link it and stay MIT/Apache.
Feature-enabled builds are AGPL-3.0 and are not release artifacts. The $1
startup commercial license is the route to enabling it by default later.

`jxl-encoder` is young, but its failure mode is contained. It is pure Rust, with
no native build, and its bitstreams are checked against jxl-rs, jxl-oxide and
libjxl's `djxl`. The phase-0 HDR round trip is the gate. If that fails
irreparably, `gamut-jxl` remains a permissive fallback, at the cost of the cmake
toolchain and no f32 input.

## 3. Decode design (jxl-oxide)

### 3.1 Format model

`image::ImageFormat` cannot represent JXL, so the first change is a Photon-local
format type. `image_loader` has about 67 `ImageFormat` references and 21
`detect_format` / `sniff_format` / `format_for` call sites. The shape:

```rust
enum PhotonFormat {
    Image(image::ImageFormat), // existing path
    Dds,
    Jxl,                       // bare codestream or ISO BMFF container
}
```

JXL magic is `FF 0A` for a bare codestream, and `00 00 00 0C 4A 58 4C 20 0D 0A
87 0A` for the container. `detect_format` sniffs those before falling back to
`image` and the extension. The `image` crate has no JXL support, so `reader_for`
and `load_generic` must branch before they are reached.

### 3.2 Decode path

`jxl-oxide` drives itself:

```rust
let image = JxlImage::builder().open(path)?;   // reads the whole stream
image.image_header()                            // size, bit depth, orientation
image.pixel_format()                            // Gray/RGB/RGBA/CMYK
image.hdr_type()                                // None | Pq | Hlg
image.aux_boxes().first_exif() / first_xml()    // metadata
let render = image.render_frame(0)?;            // f32 interleaved buffer
render.stream().write_to_buffer::<u8>(&mut buf) // or f32 / u16
```

Facts that matter for Photon:

- `render_frame` returns f32 samples. The buffer is `FrameBuffer`, exposed as
  `buf() -> &[f32]` and `buf_grouped::<N>()`.
- Orientation is applied by the renderer through `Render::orientation`.
- `open()` reads to end of stream, so the whole file is parsed before decode.
  That conflicts with Photon's "preloads decode frame 0 only" policy only for
  multi-frame JXL. Stills are fine.
- `hdr_type()` reports PQ or HLG. There is no "SDR" variant, which makes the
  branch explicit.

### 3.3 Colour handling, the important subtlety

`jxl-color` tone-maps HDR to SDR when the **requested** target encoding is not
HDR and the source `intensity_target` is above 255 nits. The check is in
`jxl-color-0.11.0/src/convert.rs`:

```rust
if intensity_target > 255.0 && !target_encoding.is_hdr() {
    ops.push(ColorTransformOp::ToneMapRec2408 { .. });
}
```

Consequences:

- Asking jxl-oxide for **linear sRGB** output of a PQ image gets a Rec.2408
  tonemap to 255 nits. That is exactly what we do not want for HDR support.
- Asking for **PQ** output keeps the full range. The output is PQ-encoded values
  in BT.2020 primaries, 0.0..1.0, where encoded luminance maps to 0..10000 nits.
  The request is `image.request_color_encoding(EnumColourEncoding::bt2100_pq(
  RenderingIntent::Perceptual))`.
- Asking for **HLG** keeps HLG. HLG is relative and needs its own OOTF. PQ is the
  cleaner internal target because it is absolute.

So the decode policy is:

| Source | Requested | Stored as |
| --- | --- | --- |
| SDR sRGB | native (no request) | RGBA8, `ColorSpace::Srgb` |
| SDR wide gamut (P3) | sRGB | RGBA8, `ColorSpace::Srgb`, gamut conversion inside jxl-oxide |
| PQ or HLG | PQ | f16 RGBA, `ColorSpace::Pq` |
| Linear float (scRGB game capture) | linear sRGB | f16 RGBA, `ColorSpace::Scrgb`, 1.0 = 80 nits |
| CMYK with ICC | sRGB through CMS | RGBA8 |

`hdr_type()` reports only PQ and HLG, so a **linear float** JXL looks like SDR
to that check. Steam and ReShade HDR captures are float16 linear sRGB with
1.0 = 80 nits, often with the default `intensity_target` of 255. Detect them by
`bit_depth == FloatSample` plus `tf == Linear` and request linear sRGB, not
sRGB; otherwise the linear values are displayed as gamma and look far too
bright.

This adds `ColorSpace::Pq`. The shader decodes PQ to linear nits with the ST 2084
EOTF and converts BT.2020 primaries to BT.709 for the scRGB output. That is two
small WGSL functions, not a colour-management subsystem.

For SDR wide-gamut JXL, output stays 8-bit sRGB. Wide-gamut SDR on an HDR display
is a later refinement, not a v1 requirement.

### 3.4 CMS

`jxl-oxide` has `lcms2` (C) and `moxcms` (pure Rust, BSD/Apache) features, plus a
pluggable `ColorManagementSystem` trait. Photon already ships `qcms`. For v1,
enable `moxcms` and keep the default CMS path. Bridging Photon's `qcms` into
`jxl-oxide` is possible through the trait but adds work for no v1 benefit.

### 3.5 Animation

Implemented. `AnimationStream` has a `JxlAnimationSource` backend that keeps
the parsed `JxlImage`, a list of displayed keyframes (reference and LF
keyframes are skipped) and the TPS from the animation header. `Render::duration`
is in ticks, so the delay is `duration * tps_denominator / tps_numerator`.
Frames are packed as RGBA8 for SDR, or half-float for PQ/HLG (`Pq`) and linear
scRGB (`Scrgb`), so HDR animation uses the same shader path as a still.

The `animation_path` gate checks the JXL header only, so still JXL files stay on
the image-loader queue. A preload of an animated JXL is its still frame 0; the
cache-hit path calls `jxl_has_animation` and starts the active animation load.
The JXL stream parses the whole file to enumerate frames, which is the accepted
exception to the "only the playing animation is parsed past frame 0" folder
policy (documented in `AGENTS.md`).

### 3.6 Metadata and probing

- `image_info::probe` gains a JXL branch using `image_header()` and the aux
  boxes. No pixel decode.
- `image_info::read_blocks` returns `MetadataBlocks { exif, xmp, iptc, icc }`.
  JXL supplies Exif and XMP boxes and an ICC profile. IPTC is absent.
- `app/exif.rs` already parses raw TIFF blocks, so the Exif panel works if the
  block is passed through unchanged.
- The `image` crate's `ImageFormat` names leak into the info window's rows. Those
  become `PhotonFormat`-driven strings.

### 3.7 Decoder tuning

- Enable the `rayon` feature. jxl-oxide parallelises inside one decode, which is
  good for the active image and bad if several preloads decode at once. The
  loader already serialises image requests, so this is acceptable.
- Set an allocation limit via the builder's alloc tracker. A hostile 100k x 100k
  JXL must fail as `DecodeError::SizeNotSupported`, not OOM the process.
- Map `jxl_oxide::Error` onto the existing `DecodeError` variants. Do not
  reintroduce string comparison. The `is_format_error` classification must stay
  correct for the unsupported-format overlay.

## 4. Encode design (jxl-encoder)

### 4.1 Why this crate

`jxl-encoder` 0.3.4 is pure Rust, `#![forbid(unsafe_code)]` unless an opt-in fast
path is enabled, and needs no C toolchain. It covers lossy VarDCT and lossless
Modular, 8/16-bit and linear f32 layouts, explicit PQ/HLG/BT.2100 colour encoding,
ICC/Exif/XMP metadata, animation, and JPEG re-encoding. Its published comparison
puts quality at parity with cjxl effort 7 on CID22. This removes the cmake, MSVC
and aarch64 release risks of the libjxl path.

The license is AGPL-3.0-only or commercial. The dependency is behind a
non-default `jxl-encode` feature, so official artifacts do not link it and stay
MIT/Apache. A binary built with the feature is AGPL-3.0 and must not be published
as MIT. The commercial startup license is $1 for companies under $1M revenue with
fewer than five employees, which is worth checking before publishing a
feature-enabled build.

### 4.2 API fit

```rust
// `pq_samples` are 16-bit PQ codes in BT.2020, quantised from linear light.
let meta = ImageMetadata::new().with_intensity_target(1000.0);
let jxl = LosslessConfig::new()
    .encode_request(width, height, PixelLayout::Rgb16)
    .with_color_encoding(ColorEncoding {
        primaries: Primaries::Bt2100,
        transfer_function: TransferFunction::Pq,
        ..ColorEncoding::srgb()
    })
    .with_metadata(&meta)
    .encode(bytemuck::cast_slice(&pq_samples))?;
```

- `PixelLayout` covers `Rgb8`, `Rgba8`, `Rgb16`, `Rgba16`, `RgbLinearF32`,
  `RgbaLinearF32` and the gray variants. Lossy accepts all. Lossless accepts the
  8/16-bit integer layouts only. The linear f32 layouts are lossy-only in 0.3.4.
- `ColorEncoding` is public. It carries `Primaries::{Srgb, Bt2100, P3}`,
  `TransferFunction::{Srgb, Linear, Pq, Hlg}`, rendering intent and ICC intent.
- `ImageMetadata` carries ICC, Exif, XMP, `intensity_target`, `min_nits` and
  intrinsic size. `AnimationParams`/`AnimationFrame` carry duration and loop
  count. Frames are raw byte buffers.
- `with_source_gamma` linearises u8/u16 with a power curve. It is not used for
  HDR. For f32 input the encoder assumes linear light.

### 4.3 HDR output model

The implemented HDR path is **lossless 16-bit PQ**:

1. Hold the source as linear f32. JXL PQ sources decode through the PQ EOTF;
   EXR/HDR/float DDS are BT.709 linear at 203 nits white.
2. Convert BT.709 linear to BT.2020 linear with a 3x3 matrix. The gamuts nest,
   so this is a re-expression, not a clip. Normalise so 1.0 is the chosen peak.
3. Quantise to PQ u16: `code = PQ_OETF(linear * peak / 10000)`.
4. Encode with `Rgb16`/`Rgba16`, `LosslessConfig`, BT.2100/PQ, and
   `intensity_target = peak`.

Signalling BT.2100 while feeding BT.709 pixels would make the encoder treat them
as BT.2100, which shifts every colour. The matrix in step 2 is mandatory.

Lossless modular stores the quantised samples exactly, so the JXL round trip has
no generation loss. The conventional lossy route would be linear f32 + VarDCT,
but 0.3.4's XYB transform omits the `intensity_target` premultiply while the
decoder applies `255/intensity_target`. A 2x2 round trip with 0.18 and 0.9
linear came back as 0.18 and 0.497, so lossy HDR is not shipped. Revisit when the
crate fixes that scaling.

A linear-light alternative (`ColorEncoding::linear_srgb`, 16-bit samples) is
valid but wastes precision in the shadows. PQ is the default.

### 4.4 Output policy

| Source | Output |
| --- | --- |
| SDR 8-bit | 8-bit JXL, lossless, sRGB |
| HDR float (EXR/HDR/DDS/JXL) | lossless PQ u16, BT.2100/PQ, intensity target |
| 16-bit SDR | not in v1 (the save source is RGBA8) |
| JPEG recompression | not in v1 (crate feature exists, no UI) |

### 4.5 Pixel source for save

`current_rgba` returns RGBA8 and serves Save, Save Selection As, copy and batch.
HDR output needs a parallel accessor:

```rust
fn current_rgba_f32(app: &PhotonApp) -> Option<(Vec<f32>, u32, u32)>;
```

Float sources already hold f16 bytes in the loader. SDR sources widen RGBA8 and
linearise. The saver chooses:
- SDR lossless 8-bit: the existing `current_rgba` bytes, bit exact.
- HDR: the f32 accessor, PQ-quantised and lossless-encoded.

Pixel edits are the wrinkle. `app/edit.rs` and `app/image_op.rs` are RGBA8-only
(`Rgba`, `CropRect`). v1 disables HDR editing implicitly by saving the unedited
frame: `save_image_as` takes the HDR path before `current_rgba`, so no edit
buffer is consulted. HDR selections crop the linear f32 source and encode PQ
through the same path; there is no HDR pixel editing yet.

### 4.6 Metadata

- Exif: pass the raw TIFF block. Strip the `Exif\0\0` APP1 marker first. Verify
  against a round trip.
- XMP: pass the packet bytes.
- ICC: only for sources that stay in their original space. Do not copy an ICC
  profile onto pixels converted to PQ. The colour encoding is the metadata.
- Set `intensity_target` for every HDR file. It is what a decoder uses to decide
  whether to tone-map.

### 4.7 Feature and release cost

- `jxl-encoder` is pure Rust. No cmake, no C++ toolchain, no cross build for
  aarch64.
- `jxl-encode` is non-default. Release artifacts stay MIT/Apache and exclude it.
- Enabling it adds pure-Rust code to the binary. The size and build-time cost are
  small compared with the native libjxl path.
- CI adds one `cargo build --features jxl-encode` job and an encode/decode
  fixture test, so the feature cannot rot. cargo-dist continues to build without
  it.
- The feature-enabled binary is AGPL-3.0. A commercial license removes that.
  Until then, do not attach a feature-enabled binary to a release.

## 5. HDR presentation design

### 5.1 What wgpu 30 already gives us

wgpu 30.0.1 has first-class HDR surfaces:

- `SurfaceConfiguration::color_space: SurfaceColorSpace`.
- `SurfaceColorSpace::{ExtendedSrgbLinear, ExtendedSrgb, DisplayP3, Bt2100Pq,
  Bt2100Hlg}`.
- DX12 advertises `Rgba16Float` with `EXTENDED_SRGB_LINEAR` unconditionally and
  implements `IDXGISwapChain3::SetColorSpace1`. Windows always composites in
  scRGB, so presenting scRGB works whether or not HDR is currently on. Whether it
  is visible is a separate live question.
- Vulkan maps `ExtendedSrgbLinear` to `VK_COLOR_SPACE_EXTENDED_SRGB_LINEAR_EXT`.
- `Surface::display_hdr_info(&adapter)` returns live peak nits, SDR-white nits and
  headroom via `tone_map_headroom()`.

So the platform capability is there. The blocker is above wgpu.

### 5.2 The egui-wgpu blocker

`egui-wgpu` 0.37:

- `SurfaceConfig` exposes only `present_mode` and `desired_maximum_frame_latency`.
  There is no format or colour-space hook.
- `preferred_framebuffer_format` prefers `Rgba8Unorm`/`Bgra8Unorm`.
- `RenderState::create` builds `SurfaceConfiguration` from
  `get_default_config`, which leaves `color_space` at `Auto`, i.e. SDR.
- The renderer chooses `fs_main_linear_framebuffer` only when the target format
  `is_srgb()`. `Rgba16Float` is not, so it would choose the gamma entry point and
  write gamma values into a linear scRGB surface. That is wrong, and egui's own
  text and chrome would be visibly wrong.

All five points need a patched `egui-wgpu`. The patch is small:

1. Add `format: Option<TextureFormat>` and `color_space: Option<SurfaceColorSpace>`
   to `SurfaceConfig` (defaults preserve today's behaviour).
2. In `RenderState::create`, when an HDR format is requested, pick
   `Rgba16Float` from `format_capabilities` and set the colour space.
3. Pass a `linear_framebuffer` flag into `Renderer::new` and select
   `fs_main_linear_framebuffer` for it.
4. In `winit.rs`, set `color_space` on the `SurfaceConfiguration`.
5. Convert the render pass clear colour to linear when the target is linear.
   eframe passes a gamma-space `[f32; 4]` and `winit.rs` clears with it directly,
   so the background would be visibly wrong otherwise.

That is roughly 80 to 120 lines against a crate the repo already depends on. The
cost is maintenance: every egui upgrade needs the patch rebased. The clean
long-term answer is upstreaming it. The repo already vendors two crates, so the
mechanism is familiar.

Alternative considered and rejected: a second wgpu surface on a separate window
that presents the image without egui. It avoids the egui patch but duplicates the
render state, loses the UI, and needs its own event-loop plumbing. It is more
code and a worse product.

### 5.3 Shader changes

Target: linear scRGB (`Rgba16Float`, `ExtendedSrgbLinear`), where 1.0 is SDR
white.

`Globals` gains:

- `pq_source: f32` to decode PQ to linear nits.
- `linear_target: f32` to write linear instead of gamma.
- `sdr_white_nits: f32` from `display_hdr_info`.
- `hdr_headroom: f32` for the highlight rolloff.
- `linear_white_scale: f32`: SDR-white-relative linear to surface units.
- `scrgb_source: f32`: the source is linear scRGB (1.0 = 80 nits).

The fragment path becomes:

1. Sample (existing linear sampler, no change).
2. If `linear_target` and the source is sRGB-encoded, decode sRGB to linear.
3. If `pq_source`, apply the PQ EOTF and the BT.2020 to BT.709 matrix.
4. Apply exposure in EV.
5. If `linear_target`, map linear nits to scRGB (`nits / sdr_white`) and soft-clip
   above the display headroom. Otherwise apply the existing Reinhard and gamma
   encode. In scRGB 1.0 is SDR reference white, not 80 nits, so the division is
   the whole conversion on Windows; `tone_map_headroom()` supplies the clip
   point, and its absence falls back to a conservative 1.0.

The ICC LUT branch stays SDR-only, as it is today. The identity cube remains
bound.

**Reference white.** On Windows, scRGB 1.0 is 80 nits, while the OS reports the
current SDR white level (423 nits in the test machine). SDR-white-relative
output is therefore multiplied by `sdr_white_nits / 80` before presentation.
Linear scRGB sources (Steam/ReShade captures) already use the 80-nit reference,
so their image scale is 1.0, not the SDR scale. PQ is decoded to nits and
divided by `sdr_white_nits`, so the same scale yields `nits / 80`, which is the
absolute scRGB value. The UI always uses the SDR scale so it tracks other
desktop applications. The surface is presented opaque and the Mica backdrop is
disabled while HDR output is active.

The `Globals` struct is currently 80 bytes with explicit padding, and `render.rs`
asserts its size and offsets. Adding four floats takes it to 96 bytes. That test
must be updated deliberately, not by relaxing it.

Important: the minification supersampling path currently averages values and
re-encodes them. In linear-target mode the average is already linear, so the
re-encode must be skipped. That is a one-line branch but easy to miss, and a GPU
test should cover it.

### 5.4 UI and settings

- `Settings -> View`: "HDR output" (Off / Auto / On) and "Tone map"
  (Reinhard / ACES / Hable) are implemented. A manual SDR-white nits field
  remains open; the display value is read live. Image Information reports the
  source transfer and declared peak; the info-bar chip still lacks the peak.
- Exposure semantics do not change. It stays an EV offset applied before the
  display transform.
- Toggle lifetime: changing surface format means recreating the renderer and all
  egui textures. For v1 the setting should apply at startup with an "Apply and
  restart" affordance. Live switching is a later refinement.
- Startup ordering: `main.rs` creates the surface before `PhotonApp::new()` and
  `load_config()` run. The HDR preference must be read once before `run_native`
  and fed into `WgpuConfiguration`, then `load_config()` runs again inside the app
  as it does today. Do not duplicate the parse into two divergent code paths.

### 5.5 Platform realities

- **Windows**: scRGB works regardless of the OS HDR switch, because DWM
  tone-maps when HDR is off. wgpu selected Vulkan on the test machine and its
  `VK_EXT_swapchain_colorspace` path presented `Rgba16Float` +
  `ExtendedSrgbLinear`; DX12 advertises the same pair. scRGB 1.0 is 80 nits,
  and the reported SDR white was 423 nits, so the SDR scale is 5.288. The HDR
  surface is presented opaque and the Mica backdrop is disabled while HDR is
  active; the panels use their theme fills. The painter re-queries
  `display_hdr_info` at most twice a second while the linear surface is
  active, so SDR-white and headroom changes update the UI and images live. The
  surface format is still fixed at startup; an SDR surface that sees HDR turn
  on flags a restart instead of changing format.
- **Linux/Wayland**: `VK_EXT_swapchain_colorspace` plus compositor colour
  management. KWin and recent GNOME can do it. Whether the surface advertises
  `EXTENDED_SRGB_LINEAR_EXT` depends on driver and compositor. This is the least
  predictable target and needs manual verification on the CachyOS machine.
- **Linux/X11**: no practical HDR path. Fall back to SDR.
- **macOS**: Metal EDR via `ExtendedSrgbLinear`. Should work on XDR displays.
  Untested here.

The fallback rule: the **capability** decides whether HDR output is offered. If
`format_capabilities` does not offer `Rgba16Float` with `ExtendedSrgbLinear`, stay
on the SDR path. `display_hdr_info` then decides how far above SDR white the
shader may go, and its absence is not a reason to disable HDR, only to clip
conservatively. No HDR10/PQ swapchain path in v1. Adding it means composing the
whole egui UI in PQ, which is not worth it.

### 5.6 Phase 1 work breakdown

Ordered so each step is independently verifiable:

1. Vendor `egui-wgpu` 0.37 into `vendor/egui-wgpu` with `[patch.crates-io]`.
   Confirm the unmodified tree still builds and the SDR canvas is pixel-identical.
2. Add `format` and `color_space` to `SurfaceConfig`, defaulting to today's
   behaviour. Plumb them through `RenderState::create` and `winit.rs`.
3. Add the `linear_framebuffer` renderer flag, select
   `fs_main_linear_framebuffer`, and linearise the clear colour.
4. Choose the format from `format_capabilities` and the colour space from the
   setting. Log the chosen format, colour space and `tone_map_headroom`.
5. Read the HDR preference in `main.rs` before `run_native`.
6. Extend `Globals` and `image.wgsl` with `linear_target`, `sdr_white_nits`,
   `hdr_headroom` and `pq_source`. Skip Reinhard in linear mode and leave
   `pq_source` at 0 until phase 2 fills it, so the uniform layout changes once.
7. Settings row, restart affordance, and an info-bar readout of the active
   output mode.
8. Extend the GPU harness to read back an `Rgba16Float` target. Assert a 4.0
   linear source writes above 1.0 in linear mode and the same draw to an 8-bit
   target is unchanged from today.
9. Manual matrix: Windows HDR on and off, CachyOS Wayland HDR on and off. Record
   the capability probe output and screenshots.

## 6. Change map

| Area | File | Work |
| --- | --- | --- |
| Deps | `Cargo.toml` | `jxl-oxide` (with `rayon`, `moxcms`) always, `jxl-encoder` optional behind `jxl-encode`. |
| Recognition | `dir_walker.rs` | Add `jxl`. |
| Recogniser | `image_loader.rs` | `PhotonFormat`, JXL magic, `load_jxl`, `ColorSpace::Pq`, animation stream, `DecodeError` mapping, icc/moxcms setup. |
| Upload | `app/loader.rs` | f16 PQ upload, `RenderImage.hdr`/`ColorSpace::Pq`, ICC bypass. |
| Shader | `render/image.wgsl`, `render.rs` | PQ EOTF, BT.2020 to BT.709, linear-target output, headroom, Globals layout, GPU tests. |
| Settings | `app/settings.rs`, `app/config.rs`, `ui/settings_window.rs` | HDR output mode, white level, tonemap, JXL encode defaults. |
| Save | `app/saver.rs` | JXL encode path behind the feature, f32 accessor, PQ signalling, metadata. |
| Batch | `app/batch.rs`, `ui/batch_window.rs` | `OutputFormat::Jxl`, encode options, HDR batch. |
| Metadata | `app/metadata.rs`, `app/image_info.rs` | JXL probe and preservation. |
| Surface | `main.rs`, `vendor/egui-wgpu` | Pre-load the HDR preference before `run_native`, request the scRGB surface, patch `SurfaceConfig`, the linear renderer entry and the clear colour. |
| UI | `ui/info_bar.rs`, `ui/toolbar.rs` | HDR/peak chips, save format labels. |
| Tests | `image_loader.rs`, `render.rs`, `src/testdata` | Fixtures, golden pixels, GPU HDR target test. |

## 7. Phases and gates

Sizes are focused engineering effort for one developer, including tests, excluding
review churn. They are estimates, not commitments.

| Phase | Content | Size | Gate |
| --- | --- | --- | --- |
| 0 | Spikes | 1 to 2 d | The patched `egui-wgpu` presents an scRGB surface on Windows and on CachyOS Wayland, or Wayland is confirmed unavailable and the SDR fallback is clean. jxl-oxide benchmarked. Encode a PQ u16 gradient, decode it with jxl-oxide, and confirm the values match. |
| 1 | HDR presentation | 5 to 7 d | A startup setting switches to `Rgba16Float` + `ExtendedSrgbLinear`. EXR/HDR/float DDS pixels above SDR white render without Reinhard. SDR output is bit-identical when the setting is off. UI, checkerboard and selection remain legible. |
| 2 | JXL decode, stills, SDR and HDR | 4 to 6 d | Fixtures decode with expected dimensions, orientation, alpha and colour space. PQ/HLG sources reach the shader as `ColorSpace::Pq`. |
| 3 | JXL encode, Save and Batch | 4 to 6 d | 8-bit lossless is bit-exact. Lossless PQ HDR is exact. Exif/XMP preserved. `cargo build --features jxl-encode` is green on all five targets. |
| 4 | Extras | each 2 to 4 d | Animation (done), JPEG recompression, gain maps, wide-gamut SDR. |

Recommended order: 0, 1, 2, 3, 4. Presentation first because it is the riskiest
integration, it has the only ongoing maintenance tail, and it can be proven with
formats that already decode. JXL decode follows and adds the PQ source. Encode is
last because it is optional, feature-gated, and no other capability depends on it.

## 8. Risks

1. **HDR f32 to PQ correctness.** The encoder writes the header but its f32 path
   has not been round-tripped against a PQ decoder. Mitigation: phase-0 gate.
   Fallback: linear-sRGB HDR output, which is valid but less conventional.
2. **`jxl-encoder` maturity.** 0.3.4 is a young crate. Mitigation: cross-decode
   every output with jxl-oxide and, where available, `djxl`. Keep `gamut-jxl` as a
   fallback behind the same internal encode trait if a blocker appears.
3. **Feature bit-rot.** A non-default feature that CI never builds will decay.
   Mitigation: a CI job builds and round-trips it on every change.
4. **AGPL in feature builds.** Mitigation: release artifacts never enable it.
   Document that feature-enabled binaries are AGPL. The $1 commercial license
   removes the issue.
5. **egui-wgpu fork drift.** Mitigation: upstream the patch, keep the diff small
   and documented in `VENDOR_NOTES.md`.
6. **Wayland HDR availability.** Mitigation: capability probe and SDR fallback.
   Do not promise HDR on Linux until it is seen working on the target machine.
7. **Mica/transparency conflict.** Mitigation: re-check Mica in HDR mode and
   disable the backdrop only if compositing actually breaks.
8. **JXL decode speed.** jxl-oxide is not libjxl. A 50 MP VarDCT image may take
   noticeably longer than an equivalent JPEG. Mitigation: measure before
   committing, and consider progressive preview only if the numbers demand it.
9. **Whole-file parse for animation.** Documented exception to the folder policy.
10. **Metadata mismatch.** Exif offset prefixes and ICC ownership are the two
    places where a round trip can silently corrupt metadata. Test both.

## 9. Open decisions

Decided 2026-12-04: HDR presentation is in scope. `jxl-encoder` behind the
non-default `jxl-encode` feature is the encoder path.
Decided 2026-12-05: JXL animation ships with decode, through the
`JxlAnimationSource` backend.

Remaining:

1. Lossy HDR: should save gain a lossy mode? Recommendation: wait for
   `jxl-encoder`'s f32 XYB scaling fix. Lossless PQ is the v1 output.
2. Do HDR sources need pixel editing in v1? Recommendation: no.

## 10. Verification plan

- **Fixtures**: a tiny sRGB JXL, a lossless modular JXL, a VarDCT JXL, a PQ
  HDR JXL, an HLG JXL, an animated JXL, a JXL with Exif and XMP, a JXL with an
  embedded ICC profile, a bare-codestream JXL, and a container JXL. Generate the
  decode fixtures with `cjxl`/libjxl, not with `jxl-encoder`, so the decoder is
  tested against an independent encoder.
- **Unit tests**: format sniffing, orientation, colour-space mapping, PQ
  encode/decode round trip, BT.2020 matrix, `DecodeError` classification,
  metadata block extraction.
- **GPU tests**: reuse the `gpu_tests` harness. Add a PQ source that renders
  brighter than SDR white only when the linear target is on, a linear-target
  draw that round-trips known values, and a check that SDR output is unchanged
  when HDR mode is off.
- **Save round trips**: 8-bit lossless is bit-exact. Lossless PQ is exact. Lossy
  HDR is compared in linear light against the f32 source with a stated
  distance-dependent tolerance. Exif/XMP byte-identical where the container
  allows.
- **Encoder cross-check**: every encoded fixture decodes with jxl-oxide and with
  `djxl` when available. A file that only our own pair accepts is not trusted.
- **Manual**: visual check on Windows HDR (on and off) and CachyOS Wayland
  (HDR on and off), including UI legibility, checkerboard, selection overlay and
  fullscreen. Screenshots for the record.

## References

- jxl-oxide: <https://crates.io/crates/jxl-oxide>, <https://github.com/tirr-c/jxl-oxide>
- jxl-encoder: <https://crates.io/crates/jxl-encoder>, <https://github.com/imazen/jxl-encoder>
- gamut (fallback): <https://crates.io/crates/gamut-jxl>, <https://github.com/justin13888/gamut>
- jpegxl-src (vendored libjxl): <https://crates.io/crates/jpegxl-src>
- libjxl: <https://github.com/libjxl/libjxl>
- wgpu 30 API: <https://docs.rs/wgpu/30.0.1/wgpu/>

