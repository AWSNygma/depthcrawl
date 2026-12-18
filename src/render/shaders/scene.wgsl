// Forward-lit scene: opaque meshes, additive glow meshes, the lantern shadow pass.

struct Globals {
    view_proj: mat4x4<f32>,
    shadow_vp: mat4x4<f32>,
    eye: vec4<f32>,            // world-space eye, w = time (s)
    lantern: vec4<f32>,        // lantern position, w = radius
    lantern_color: vec4<f32>,  // rgb * intensity, w = number of point lights
    ambient: vec4<f32>,        // hemisphere ambient rgb, w = ambient ground factor
    fog: vec4<f32>,            // darkness colour, w = fog start (m from focus)
    focus: vec4<f32>,          // hero chest, w = cutaway radius
    key_dir: vec4<f32>,        // direction toward the key light, w = rim strength
    key_color: vec4<f32>,      // rgb, w = fog end (m)
    cam_up: vec4<f32>,         // glass "up" in world space, w = shadow on/off
    cam_right: vec4<f32>,      // glass "right" in world space, w = unused
};

struct Light {
    pos_radius: vec4<f32>,
    color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> lights: array<Light>;
@group(0) @binding(2) var shadow_map: texture_depth_2d;
@group(0) @binding(3) var shadow_sampler: sampler_comparison;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) tint: vec4<f32>,
    @location(8) extra: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) tint: vec4<f32>,
    @location(4) extra: vec4<f32>,
    @location(5) local: vec3<f32>,
};

@vertex
fn vs_main(v: VIn) -> VOut {
    let m = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    let w = m * vec4<f32>(v.pos, 1.0);
    var o: VOut;
    o.clip = g.view_proj * w;
    o.world = w.xyz;
    let nm = mat3x3<f32>(v.m0.xyz, v.m1.xyz, v.m2.xyz);
    o.normal = nm * v.normal;
    o.color = v.color;
    o.tint = v.tint;
    o.extra = v.extra;
    o.local = v.pos;
    return o;
}

@vertex
fn vs_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    let m = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    return g.shadow_vp * (m * vec4<f32>(v.pos, 1.0));
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn hash31(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        s += a * vnoise(q);
        q = q * 2.03 + vec2<f32>(1.7, 9.2);
        a *= 0.5;
    }
    return s;
}

fn bayer4(p: vec2<f32>) -> f32 {
    let x = u32(p.x) % 4u;
    let y = u32(p.y) % 4u;
    let m = array<f32, 16>(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
    return (m[y * 4u + x] + 0.5) / 16.0;
}

fn shadow_at(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (g.cam_up.w < 0.5) {
        return 1.0;
    }
    let to_l = normalize(g.lantern.xyz - world);
    let p = g.shadow_vp * vec4<f32>(world + n * 0.04 + to_l * 0.02, 1.0);
    if (p.w <= 0.0) {
        return 1.0;
    }
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || ndc.z > 1.0) {
        return 1.0;
    }
    let texel = 1.0 / 2048.0;
    var s = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            s += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * texel * 1.5, ndc.z - 0.0004);
        }
    }
    return s / 9.0;
}

fn atten(d: f32, r: f32) -> f32 {
    let x = clamp(d / r, 0.0, 1.0);
    let w = 1.0 - x * x * x * x;
    return w * w / (1.0 + d * d * 0.35);
}

struct Lit {
    diffuse: vec3<f32>,
    spec: vec3<f32>,
};

fn light_one(world: vec3<f32>, n: vec3<f32>, v: vec3<f32>, lp: vec3<f32>, r: f32, col: vec3<f32>, gloss: f32) -> Lit {
    var o: Lit;
    let l = lp - world;
    let d = length(l);
    if (d > r) {
        o.diffuse = vec3<f32>(0.0);
        o.spec = vec3<f32>(0.0);
        return o;
    }
    let ld = l / max(d, 1e-4);
    let a = atten(d, r);
    // Half-Lambert wrap keeps unlit sides from going pitch black.
    let ndl = max(dot(n, ld), 0.0);
    let wrap = max((dot(n, ld) + 0.25) / 1.25, 0.0);
    o.diffuse = col * a * mix(ndl, wrap, 0.35);
    let h = normalize(ld + v);
    o.spec = col * a * pow(max(dot(n, h), 0.0), gloss) * ndl * 0.35;
    return o;
}

fn lava(p: vec2<f32>, t: f32) -> vec3<f32> {
    let flow = vec2<f32>(t * 0.15, t * 0.07);
    let n = fbm(p * 0.9 + flow) * 0.65 + fbm(p * 2.7 - flow * 1.7) * 0.35;
    let crust = smoothstep(0.42, 0.62, n);
    let hot = mix(vec3<f32>(3.5, 0.9, 0.12), vec3<f32>(7.0, 3.2, 0.6), smoothstep(0.55, 0.85, n));
    return mix(vec3<f32>(0.25, 0.03, 0.01), hot, crust);
}

fn starfield(p: vec2<f32>, t: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    for (var i = 0; i < 3; i++) {
        let s = 1.5 + f32(i) * 1.7;
        let q = p * s + vec2<f32>(f32(i) * 13.1, f32(i) * 7.7);
        let cell = floor(q);
        let f = fract(q) - 0.5;
        let h = hash21(cell);
        if (h > 0.86) {
            let tw = 0.6 + 0.4 * sin(t * (1.0 + h * 3.0) + h * 40.0);
            let d = length(f - (vec2<f32>(hash21(cell + 3.1), hash21(cell + 7.3)) - 0.5) * 0.6);
            c += mix(vec3<f32>(0.6, 0.5, 1.4), vec3<f32>(1.4, 1.1, 1.6), h) * smoothstep(0.08, 0.0, d) * tw * 3.0;
        }
    }
    let neb = fbm(p * 0.12 + vec2<f32>(t * 0.01, 0.0));
    c += vec3<f32>(0.10, 0.02, 0.22) * smoothstep(0.35, 0.8, neb) * 1.5;
    return c;
}

@fragment
fn fs_main(in: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let frag = in.clip;
    let t = g.eye.w;
    let flags = u32(in.extra.w + 0.5);
    // Walls between the eye and the hero dissolve so you can always see yourself.
    if ((flags & 1u) != 0u) {
        let e = g.eye.xyz;
        let p = g.focus.xyz;
        let ep = p - e;
        let s = dot(in.world - e, ep) / dot(ep, ep);
        if (s < 0.985) {
            let closest = e + ep * s;
            let r = g.focus.w * clamp(s, 0.35, 1.0);
            let d = length(in.world - closest);
            let k = smoothstep(r, r * 0.55, d) * 0.92;
            if (k > bayer4(frag.xy)) {
                discard;
            }
        }
    }
    // Dissolve (deaths, spawning).
    var dissolve_glow = 0.0;
    if (in.extra.z > 0.001) {
        let nz = hash31(floor(in.world * 14.0)) * 0.6 + vnoise(in.world.xz * 5.0 + in.world.y * 3.0) * 0.4;
        if (nz < in.extra.z) {
            discard;
        }
        dissolve_glow = smoothstep(in.extra.z + 0.08, in.extra.z, nz);
    }

    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let v = normalize(g.eye.xyz - in.world);
    var albedo = in.color.rgb * in.tint.rgb;
    var emissive = in.color.rgb * in.color.a * in.tint.rgb;
    var gloss = 24.0;
    let mode = u32(in.extra.y + 0.5);

    if (mode == 1u) {
        // Lava.
        emissive = lava(in.world.xz, t);
        albedo = vec3<f32>(0.05, 0.02, 0.01);
    } else if (mode == 2u) {
        // Dark water with moving glints.
        let ripple = fbm(in.world.xz * 1.3 + vec2<f32>(t * 0.2, -t * 0.13));
        n = normalize(vec3<f32>((ripple - 0.5) * 0.5, 1.0, (fbm(in.world.zx * 1.4 - t * 0.17) - 0.5) * 0.5));
        albedo = vec3<f32>(0.02, 0.05, 0.07);
        emissive = vec3<f32>(0.0, 0.06, 0.08) * ripple;
        gloss = 90.0;
    } else if (mode == 3u) {
        // The abyss far below: stars and nebula.
        emissive = starfield(in.world.xz, t);
        albedo = vec3<f32>(0.0);
    } else if (mode == 4u) {
        // Pulsing runes.
        let pulse = 0.55 + 0.45 * sin(t * 2.2 + in.world.x * 0.7 + in.world.z * 0.5);
        emissive *= pulse;
    } else if (mode == 5u) {
        // Glowing veins in stone (hellforge walls).
        let vein = smoothstep(0.47, 0.5, fbm(in.local.xz * 2.0 + in.local.yy * 1.5 + in.world.xz * 0.3)) * smoothstep(0.56, 0.5, fbm(in.local.xz * 2.0 + in.local.yy * 1.5 + in.world.xz * 0.3));
        emissive += vec3<f32>(3.0, 0.6, 0.1) * vein * (0.7 + 0.3 * sin(t * 1.5 + in.world.x));
    }

    let shadow = shadow_at(in.world, n);
    var diffuse = vec3<f32>(0.0);
    var spec = vec3<f32>(0.0);
    let lan = light_one(in.world, n, v, g.lantern.xyz, g.lantern.w, g.lantern_color.rgb, gloss);
    diffuse += lan.diffuse * shadow;
    spec += lan.spec * shadow;
    let count = u32(g.lantern_color.w);
    for (var i = 0u; i < count; i++) {
        let L = lights[i];
        let li = light_one(in.world, n, v, L.pos_radius.xyz, L.pos_radius.w, L.color.rgb, gloss);
        diffuse += li.diffuse;
        spec += li.spec;
    }
    let key = max(dot(n, normalize(g.key_dir.xyz)), 0.0) * g.key_color.rgb;
    let hemi = g.ambient.rgb * mix(g.ambient.w, 1.0, n.y * 0.5 + 0.5);
    // Rim light from the viewer's side separates silhouettes from the floor.
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * g.key_dir.w;
    let near_hero = atten(length(in.world - g.lantern.xyz), g.lantern.w * 1.2);
    var c = albedo * (diffuse + key + hemi) + spec + emissive + g.lantern_color.rgb * rim * near_hero * 0.6 * albedo * 2.0;
    c += vec3<f32>(2.5, 0.6, 0.15) * dissolve_glow * 2.0;
    // Hit flash.
    c = mix(c, vec3<f32>(2.0, 1.9, 1.8), in.extra.x);

    // Darkness beyond the light radius.
    let dist = length(in.world.xz - g.focus.xz);
    let fogk = smoothstep(g.fog.w, g.key_color.w, dist);
    let lum_e = max(emissive.r, max(emissive.g, emissive.b));
    c = mix(c, g.fog.rgb, fogk * (1.0 - 0.6 * clamp(lum_e, 0.0, 1.0)));
    return vec4<f32>(c, 1.0);
}

// Additive glow geometry: beams, shock rings, telegraphs, spell shells.
// tint.rgb = colour, tint.a = intensity, extra.y = fresnel (>0 edges glow, <0 centre glows),
// extra.z = scrolling stripes speed, extra.x = fade.
@fragment
fn fs_additive(in: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let v = normalize(g.eye.xyz - in.world);
    let ndv = abs(dot(n, v));
    var k = 1.0;
    if (in.extra.y > 0.0) {
        k = mix(1.0, pow(1.0 - ndv, 2.0), in.extra.y);
    } else if (in.extra.y < 0.0) {
        k = mix(1.0, pow(ndv, 2.0), -in.extra.y);
    }
    if (abs(in.extra.z) > 0.0) {
        k *= 0.65 + 0.35 * sin(in.world.y * 9.0 - g.eye.w * in.extra.z);
    }
    let c = in.color.rgb * in.tint.rgb * in.tint.a * k * (1.0 - in.extra.x) * max(in.color.a, 1.0);
    return vec4<f32>(c, 0.0);
}

// Billboard particles.
struct PIn {
    @builtin(vertex_index) vi: u32,
    @location(0) pos: vec3<f32>,
    @location(1) size: f32,
    @location(2) color: vec4<f32>,
    @location(3) vel: vec3<f32>,
    @location(4) kind: f32,
};

struct POut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) kind: f32,
};

@vertex
fn vs_particle(p: PIn) -> POut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[p.vi % 6u];
    let to_eye = normalize(g.eye.xyz - p.pos);
    var world: vec3<f32>;
    if (p.kind > 0.5 && p.kind < 1.5) {
        // Spark: a streak along its velocity.
        var axis = p.vel - to_eye * dot(p.vel, to_eye);
        let speed = length(axis);
        if (speed < 1e-3) {
            axis = g.cam_up.xyz;
        } else {
            axis = axis / speed;
        }
        let side = normalize(cross(axis, to_eye));
        let len = p.size + speed * 0.035;
        world = p.pos + axis * c.y * len + side * c.x * p.size * 0.35;
    } else {
        let right = normalize(cross(g.cam_up.xyz, to_eye));
        let up = cross(to_eye, right);
        world = p.pos + (right * c.x + up * c.y) * p.size;
    }
    var o: POut;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.uv = c;
    o.color = p.color;
    o.kind = p.kind;
    return o;
}

@fragment
fn fs_particle(in: POut) -> @location(0) vec4<f32> {
    let r2 = dot(in.uv, in.uv);
    if (r2 > 1.0) {
        discard;
    }
    var a: f32;
    if (in.kind > 1.5 && in.kind < 2.5) {
        // Hard-cored ember / star.
        a = exp(-r2 * 9.0) * 1.6 + exp(-r2 * 2.5) * 0.25;
    } else if (in.kind > 2.5) {
        // Ring (shockwave puff).
        let r = sqrt(r2);
        a = smoothstep(0.55, 0.8, r) * smoothstep(1.0, 0.85, r);
    } else {
        a = exp(-r2 * 4.0) * (1.0 - r2);
    }
    return vec4<f32>(in.color.rgb * in.color.a * a, 0.0);
}
