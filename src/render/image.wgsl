// Image canvas shader: one tile per draw, tinted while loading.
//
// Minification uses shader-based supersampling (no mip chain): several bilinear
// taps spread over the fragment's texel footprint are averaged. The tap layout,
// the 1:1 fade guard and the linear-space average follow bgolus, "Sharper
// Mipmapping using Shader Based Supersampling".

struct Globals {
    viewport_px: vec2<f32>,
    viewport_size_px: vec2<f32>,
    screen_size_px: vec2<f32>,
    supersample: f32, // test-only: 0 = single tap, 1 = supersample
    tap_k: f32,       // test-only: 0 = auto K, 2..4 = forced K
    tint: vec4<f32>,
    sharp: f32,         // > 0.5 = pixel-sharp
    linear_source: f32, // > 0.5 = linear-light source
    hdr_source: f32,    // > 0.5 = float/HDR source, tonemap
    exposure: f32,      // exposure in EV (only when hdr_source)
    icc: f32,           // > 0.5 = map through the profile LUT
    alpha_opaque: f32,  // > 0.5 = force the drawn alpha to 1.0
    _pad0: f32,         // pad the uniform struct to 16 bytes
    _pad1: f32,
};

@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var icc_lut: texture_3d<f32>;

@group(1) @binding(0) var<uniform> globals: Globals;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    // Tile-local 0..1. Every sample and derivative uses this coordinate:
    // tile textures are tile-sized, so an image-global uv would sample each
    // chunk at a fraction of itself.
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(
    @location(0) image_uv: vec2<f32>,
    @location(1) tile_uv: vec2<f32>,
) -> VsOut {
    // Absolute pixels -> NDC; `paint` overrides the viewport to the full target.
    // The screen position spans the whole image; the sample uv is tile-local.
    let px = globals.viewport_px + image_uv * globals.viewport_size_px;
    let ndc = vec2<f32>(
        2.0 * px.x / globals.screen_size_px.x - 1.0,
        1.0 - 2.0 * px.y / globals.screen_size_px.y,
    );
    return VsOut(vec4<f32>(ndc, 0.0, 1.0), tile_uv);
}

// Snaps the sample to the texel centre; box from fwidth so it holds at any zoom.
fn sharp_sample_uv(uv: vec2<f32>) -> vec2<f32> {
    let tex_size = vec2<f32>(textureDimensions(tex)); // (w, h)
    let inv_size = 1.0 / tex_size;                    // (1/w, 1/h)
    // This fragment's footprint in source pixels, clamped to (0, 1].
    let box = clamp(fwidth(uv) * tex_size, vec2<f32>(1e-5), vec2<f32>(1.0));
    let coord = uv * tex_size - 0.5 * box;
    let tx_offset = smoothstep(vec2<f32>(1.0) - box, vec2<f32>(1.0), fract(coord));
    return (floor(coord) + vec2<f32>(0.5) + tx_offset) * inv_size;
}

// Display sRGB -> linear-light. Inverse of gamma_from_linear_rgb.
fn linear_from_gamma_rgb(rgb: vec3<f32>) -> vec3<f32> {
    let hi = pow((max(rgb, vec3<f32>(0.0)) + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    let lo = rgb / 12.92;
    return select(hi, lo, rgb <= vec3<f32>(0.04045));
}

// Linear-light -> display sRGB encode, mirroring egui's gamma_from_linear_rgb.
// max() guards pow() because both select arms evaluate.
fn gamma_from_linear_rgb(rgb: vec3<f32>) -> vec3<f32> {
    let hi = 1.055 * pow(max(rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    let lo = rgb * 12.92;
    return select(hi, lo, rgb <= vec3<f32>(0.0031308));
}

// One tap, converted to linear light. sRGB bytes are de-gamma'd because the
// average must happen in linear space; linear and HDR sources are already
// linear. Alpha is always linear.
fn linear_tap(uv: vec2<f32>) -> vec4<f32> {
    let s = textureSampleLevel(tex, linear_sampler, uv, 0.0);
    if (globals.linear_source > 0.5 || globals.hdr_source > 0.5) {
        return s;
    }
    return vec4<f32>(linear_from_gamma_rgb(s.rgb), s.a);
}

// Average `k*k` bilinear taps spread over the pixel footprint. K=2 uses the
// article's rotated grid (0.125, 0.375); larger K uses a centred KxK grid.
// Each bilinear tap covers 2x2 texels, so K taps span ~2K texels.
fn supersample(
    uv: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
    k: i32,
) -> vec4<f32> {
    var acc = vec4<f32>(0.0);
    if (k == 2) {
        let ox = vec2<f32>(0.125, 0.375);
        acc += linear_tap(uv + ox.x * dx + ox.y * dy);
        acc += linear_tap(uv - ox.x * dx - ox.y * dy);
        acc += linear_tap(uv + ox.y * dx - ox.x * dy);
        acc += linear_tap(uv - ox.y * dx + ox.x * dy);
        return acc * 0.25;
    }
    let n = f32(k);
    for (var j = 0; j < k; j = j + 1) {
        for (var i = 0; i < k; i = i + 1) {
            let ox = (f32(i) + 0.5) / n - 0.5;
            let oy = (f32(j) + 0.5) / n - 0.5;
            acc += linear_tap(uv + ox * dx + oy * dy);
        }
    }
    return acc / (n * n);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    // `select` evaluates both arms, so the derivative in `sharp_sample_uv`
    // always runs in uniform control flow.
    let uv = select(in.uv, sharp_sample_uv(in.uv), globals.sharp > 0.5);

    // Derivatives stay unconditional: they need uniform control flow.
    let tex_res = vec2<f32>(textureDimensions(tex));
    let ddx_tex = dpdx(in.uv) * tex_res;
    let ddy_tex = dpdy(in.uv) * tex_res;

    // "Blurring at 1:1 Scaling": fade the offsets out at or below 1:1, so a
    // magnified or 1:1 image keeps the sharp/exact-texel behaviour. The factor
    // ramps 0..1 over a 1x..2x footprint.
    let fade_x = clamp(0.5 * log2(dot(ddx_tex, ddx_tex)), 0.0, 1.0);
    let fade_y = clamp(0.5 * log2(dot(ddy_tex, ddy_tex)), 0.0, 1.0);
    let dx = dpdx(in.uv) * fade_x;
    let dy = dpdy(in.uv) * fade_y;

    let footprint = max(length(ddx_tex), length(ddy_tex));
    var sampled: vec4<f32>;
    if (footprint > 1.0 && globals.supersample > 0.5) {
        // Four taps handle up to ~4x; deeper minification needs K=3/4 to keep
        // the taps spread over the footprint. Cap at 4 (16 taps).
        var k = i32(clamp(ceil(footprint * 0.5), 2.0, 4.0));
        let forced_k = i32(globals.tap_k + 0.5);
        if (forced_k >= 2) {
            k = forced_k;
        }
        sampled = supersample(in.uv, dx, dy, k);
        if (globals.linear_source < 0.5 && globals.hdr_source < 0.5) {
            // The pass writes display-encoded values; re-encode the average.
            sampled = vec4<f32>(gamma_from_linear_rgb(sampled.rgb), sampled.a);
        }
    } else {
        // One mip level, so an explicit level-0 sample is identical to an
        // implicit-LOD sample and legal in non-uniform control flow.
        sampled = textureSampleLevel(tex, linear_sampler, uv, 0.0);
    }

    // HDR: scale by exposure, then Reinhard; display-encode a linear source;
    // tint stays in display space to match egui's gamma-space pass. Alpha is
    // neither tonemapped nor encoded.
    var rgb = sampled.rgb;
    if (globals.hdr_source > 0.5) {
        let scaled = max(rgb, vec3<f32>(0.0)) * exp2(globals.exposure);
        rgb = scaled / (vec3<f32>(1.0) + scaled);
    }
    if (globals.linear_source > 0.5) {
        rgb = gamma_from_linear_rgb(rgb);
    }
    // Display-side ICC: the LUT maps the source profile's encoded values to
    // sRGB-encoded values. It only runs for 8-bit sRGB sources (the loader
    // leaves the flag off otherwise) and sits before the display-space tint.
    if (globals.icc > 0.5) {
        rgb = clamp(
            textureSampleLevel(icc_lut, linear_sampler, rgb, 0.0).rgb,
            vec3<f32>(0.0),
            vec3<f32>(1.0),
        );
    }
    // Transparency is ignored when the View toggle asks for it: the drawn
    // alpha is forced to 1.0 so the canvas shows no background through it.
    let alpha = select(sampled.a * globals.tint.a, 1.0, globals.alpha_opaque > 0.5);
    return vec4<f32>(rgb * globals.tint.rgb, alpha);
}
