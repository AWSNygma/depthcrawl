// Bloom (dual-filter downsample / tent upsample) and the final composite.

struct Post {
    texel: vec4<f32>,       // source texel size xy, dest texel size zw
    params: vec4<f32>,      // x = bloom strength, y = exposure, z = edge fade (fraction), w = time
    tint: vec4<f32>,        // damage / screen flash rgb, w = amount
    misc: vec4<f32>,        // x = fade to black, y = desaturate, z = threshold, w = vignette
};

@group(0) @binding(0) var<uniform> post: Post;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;

struct FsIn {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FsIn {
    let x = f32((vi << 1u) & 2u);
    let y = f32(vi & 2u);
    var o: FsIn;
    o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}

fn s(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(src, samp, uv, 0.0).rgb;
}

fn down13(uv: vec2<f32>) -> vec3<f32> {
    let t = post.texel.xy;
    let a = s(uv + t * vec2<f32>(-2.0, -2.0));
    let b = s(uv + t * vec2<f32>(0.0, -2.0));
    let c = s(uv + t * vec2<f32>(2.0, -2.0));
    let d = s(uv + t * vec2<f32>(-2.0, 0.0));
    let e = s(uv);
    let f = s(uv + t * vec2<f32>(2.0, 0.0));
    let gg = s(uv + t * vec2<f32>(-2.0, 2.0));
    let h = s(uv + t * vec2<f32>(0.0, 2.0));
    let i = s(uv + t * vec2<f32>(2.0, 2.0));
    let j = s(uv + t * vec2<f32>(-1.0, -1.0));
    let k = s(uv + t * vec2<f32>(1.0, -1.0));
    let l = s(uv + t * vec2<f32>(-1.0, 1.0));
    let m = s(uv + t * vec2<f32>(1.0, 1.0));
    return e * 0.125 + (a + c + gg + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
}

@fragment
fn fs_down_first(in: FsIn) -> @location(0) vec4<f32> {
    let c = down13(in.uv);
    // Soft threshold so only bright, emissive things bloom.
    let br = max(c.r, max(c.g, c.b));
    let th = post.misc.z;
    let knee = th * 0.5;
    var soft = clamp(br - th + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee + 1e-4);
    let w = max(soft, br - th) / max(br, 1e-4);
    // Clamp fireflies.
    return vec4<f32>(min(c * w, vec3<f32>(40.0)), 1.0);
}

@fragment
fn fs_down(in: FsIn) -> @location(0) vec4<f32> {
    return vec4<f32>(down13(in.uv), 1.0);
}

@fragment
fn fs_up(in: FsIn) -> @location(0) vec4<f32> {
    let t = post.texel.xy;
    var c = s(in.uv) * 4.0;
    c += (s(in.uv + vec2<f32>(-t.x, 0.0)) + s(in.uv + vec2<f32>(t.x, 0.0)) + s(in.uv + vec2<f32>(0.0, -t.y)) + s(in.uv + vec2<f32>(0.0, t.y))) * 2.0;
    c += s(in.uv + vec2<f32>(-t.x, -t.y)) + s(in.uv + vec2<f32>(t.x, -t.y)) + s(in.uv + vec2<f32>(-t.x, t.y)) + s(in.uv + vec2<f32>(t.x, t.y));
    return vec4<f32>(c / 16.0, 1.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_composite(in: FsIn) -> @location(0) vec4<f32> {
    let hdr = textureSampleLevel(src, samp, in.uv, 0.0).rgb;
    let bloom = textureSampleLevel(bloom_tex, samp, in.uv, 0.0).rgb;
    var c = (hdr + bloom * post.params.x) * post.params.y;
    // Screen flash (damage taken, level up).
    c = c + post.tint.rgb * post.tint.a * 0.25;
    var m = aces(c);
    let lum = dot(m, vec3<f32>(0.2126, 0.7152, 0.0722));
    m = mix(m, vec3<f32>(lum) * vec3<f32>(1.0, 0.85, 0.8), post.misc.y);
    // Damage vignette tint.
    let centred = in.uv * 2.0 - 1.0;
    let aspect = post.texel.w / post.texel.z;
    let rv = length(centred * vec2<f32>(1.0, 1.0 / aspect));
    m = mix(m, m * vec3<f32>(1.0, 0.2, 0.15) + vec3<f32>(0.25, 0.0, 0.0) * smoothstep(0.6, 1.3, rv), post.tint.a * smoothstep(0.4, 1.2, rv) * select(0.0, 1.0, post.tint.r > post.tint.g * 2.0));
    // Vignette, plus a fade to black at the window border so things that stand
    // out in front of the glass are not cut off by a hard edge.
    m *= mix(1.0, smoothstep(1.55, 0.55, rv), post.misc.w);
    let ef = post.params.z;
    if (ef > 0.0) {
        let edge = min(min(in.uv.x, 1.0 - in.uv.x) * aspect, min(in.uv.y, 1.0 - in.uv.y));
        m *= smoothstep(0.0, ef, edge);
    }
    m *= 1.0 - post.misc.x;
    // Dither to hide banding in the dark gradients.
    let n = fract(sin(dot(in.pos.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
    return vec4<f32>(to_srgb(m) + n / 255.0, 1.0);
}
