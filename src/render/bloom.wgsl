// Bloom and the final composite. Every pass is one fullscreen triangle that
// reads `src` and writes the bound target. See bloom.rs for the pass order.

// Only light brighter than this blooms (1.0 = brighter than the screen can
// show), so lit surfaces stay crisp and emissive strength above 1 glows.
const THRESHOLD: f32 = 1.0;
// Width of the soft fade-in below the threshold, so bloom doesn't pop in.
const KNEE: f32 = 0.5;
// How much of the blurred light is added back over the scene.
const STRENGTH: f32 = 0.1;
// Tonemapping: colors up to here are left as they are (the dark scene keeps
// its look); above it they roll off smoothly toward 1 instead of clipping.
const SHOULDER: f32 = 0.8;

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
// composite only: the finished bloom
@group(0) @binding(2) var bloom: texture_2d<f32>;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOutput {
    // (-1,-1), (3,-1), (-1,3): covers the [-1,1] square
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    let ndc = uv * 2.0 - 1.0;
    // texture v grows downward, ndc y upward
    return VertexOutput(vec4(ndc, 0.0, 1.0), vec2(uv.x, 1.0 - uv.y));
}

// A non-finite HDR sample must not propagate through the bloom pyramid.
fn finite_color(c: vec3<f32>) -> vec3<f32> {
    let exponent = bitcast<vec3<u32>>(c) & vec3<u32>(0x7f800000u);
    return select(c, vec3(0.0), exponent == vec3<u32>(0x7f800000u));
}

fn sample_at(uv: vec2<f32>, texel: vec2<f32>, x: f32, y: f32) -> vec3<f32> {
    return finite_color(textureSampleLevel(src, src_sampler, uv + vec2(x, y) * texel, 0.0).rgb);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Weights a group of samples by 1 / (1 + brightness): a single very bright
// pixel (a flashlight glint) can't dominate its area, which would make the
// bloom flicker as it moves across pixels.
fn karis(c: vec3<f32>) -> f32 {
    return 1.0 / (1.0 + luma(c));
}

// Keeps only the light above THRESHOLD, with a soft knee below it.
fn threshold(c: vec3<f32>) -> vec3<f32> {
    let brightness = max(c.r, max(c.g, c.b));
    var soft = clamp(brightness - THRESHOLD + KNEE, 0.0, 2.0 * KNEE);
    soft = soft * soft / (4.0 * KNEE + 1e-5);
    let contribution = max(soft, brightness - THRESHOLD) / max(brightness, 1e-5);
    return c * contribution;
}

// 13-tap downsample (Jimenez, "Next Generation Post Processing in Call of
// Duty: Advanced Warfare"): five overlapping 2x2 boxes, which halves the
// resolution without the shimmering a plain 2x2 average gives.
struct Taps {
    center: vec3<f32>,       // e: the middle box (j k l m), weight 0.5
    top_left: vec3<f32>,     // a b d e
    top_right: vec3<f32>,    // b c e f
    bottom_left: vec3<f32>,  // d e g h
    bottom_right: vec3<f32>, // e f h i
}

fn taps(uv: vec2<f32>) -> Taps {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    let a = sample_at(uv, texel, -2.0, -2.0);
    let b = sample_at(uv, texel, 0.0, -2.0);
    let c = sample_at(uv, texel, 2.0, -2.0);
    let d = sample_at(uv, texel, -2.0, 0.0);
    let e = sample_at(uv, texel, 0.0, 0.0);
    let f = sample_at(uv, texel, 2.0, 0.0);
    let g = sample_at(uv, texel, -2.0, 2.0);
    let h = sample_at(uv, texel, 0.0, 2.0);
    let i = sample_at(uv, texel, 2.0, 2.0);
    let j = sample_at(uv, texel, -1.0, -1.0);
    let k = sample_at(uv, texel, 1.0, -1.0);
    let l = sample_at(uv, texel, -1.0, 1.0);
    let m = sample_at(uv, texel, 1.0, 1.0);
    return Taps(
        (j + k + l + m) * 0.25,
        (a + b + d + e) * 0.25,
        (b + c + e + f) * 0.25,
        (d + e + g + h) * 0.25,
        (e + f + h + i) * 0.25,
    );
}

// First downsample: from the HDR scene, keeping only what's above the
// threshold, with the anti-flicker weighting.
@fragment
fn fs_prefilter(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = taps(in.uv);
    let w0 = 0.5 * karis(t.center);
    let w1 = 0.125 * karis(t.top_left);
    let w2 = 0.125 * karis(t.top_right);
    let w3 = 0.125 * karis(t.bottom_left);
    let w4 = 0.125 * karis(t.bottom_right);
    let color = (t.center * w0 + t.top_left * w1 + t.top_right * w2 + t.bottom_left * w3
        + t.bottom_right * w4) / (w0 + w1 + w2 + w3 + w4);
    return vec4(threshold(color), 1.0);
}

@fragment
fn fs_downsample(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = taps(in.uv);
    let color = t.center * 0.5
        + (t.top_left + t.top_right + t.bottom_left + t.bottom_right) * 0.125;
    return vec4(color, 1.0);
}

// 3x3 tent filter on the smaller mip; the pipeline adds the result onto the
// larger one, so each level ends up holding itself plus all smaller ones.
@fragment
fn fs_upsample(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    var color = sample_at(in.uv, texel, 0.0, 0.0) * 4.0;
    color += (sample_at(in.uv, texel, -1.0, 0.0) + sample_at(in.uv, texel, 1.0, 0.0)
        + sample_at(in.uv, texel, 0.0, -1.0) + sample_at(in.uv, texel, 0.0, 1.0)) * 2.0;
    color += sample_at(in.uv, texel, -1.0, -1.0) + sample_at(in.uv, texel, 1.0, -1.0)
        + sample_at(in.uv, texel, -1.0, 1.0) + sample_at(in.uv, texel, 1.0, 1.0);
    return vec4(color / 16.0, 1.0);
}

// Identity up to SHOULDER, then an exponential roll-off that approaches 1
// with a matching slope, so there's no visible seam.
fn tonemap(c: vec3<f32>) -> vec3<f32> {
    let range = 1.0 - SHOULDER;
    let rolled = SHOULDER + range * (1.0 - exp(-(c - SHOULDER) / range));
    return select(rolled, c, c <= vec3(SHOULDER));
}

struct Overlay {
    button: vec4<f32>,
    caption: vec4<f32>,
    effects: vec4<f32>, // button row, caption row, exposure, time
    menu: vec4<f32>, // second button row, second button y, backdrop brightness, prompt row
}
@group(0) @binding(3) var labels: texture_2d<f32>;
@group(0) @binding(4) var<uniform> overlay: Overlay;

fn label(color: vec3<f32>, pixel: vec2<f32>, rect: vec4<f32>, row: f32) -> vec3<f32> {
    let uv = (pixel - rect.xy) / rect.zw;
    if row < 0.0 || any(uv < vec2(0.0)) || any(uv >= vec2(1.0)) { return color; }
    let rows = f32(textureDimensions(labels).y) / 64.0;
    let ink = textureSampleLevel(labels, src_sampler, vec2(uv.x, (row + uv.y) / rows), 0.0);
    return mix(color, ink.rgb, ink.a);
}

@fragment
fn fs_composite(in: VertexOutput) -> @location(0) vec4<f32> {
    let scene = finite_color(textureSampleLevel(src, src_sampler, in.uv, 0.0).rgb);
    let glow = textureSampleLevel(bloom, src_sampler, in.uv, 0.0).rgb;
    // the surface is sRGB: the hardware applies the gamma curve
    let p = in.clip_position.xy;
    let seed = dot(p, vec2(0.06711056, 0.00583715)) + fract(overlay.effects.w * 17.13);
    let grain = fract(52.9829189 * fract(seed));
    var color = mix(tonemap(scene + glow * STRENGTH), vec3(grain * grain), overlay.effects.z);
    color *= overlay.menu.z;
    color = label(color, p, overlay.button, overlay.effects.x);
    let second_button = vec4(overlay.button.x, overlay.menu.y, overlay.button.zw);
    color = label(color, p, second_button, overlay.menu.x);
    color = label(color, p, overlay.caption, overlay.effects.y);
    let prompt_y = f32(textureDimensions(src).y) - 1.6 * overlay.button.w;
    let prompt = vec4(overlay.button.x, prompt_y, overlay.button.zw);
    color = label(color, p, prompt, overlay.menu.w);
    return vec4(color, 1.0);
}
