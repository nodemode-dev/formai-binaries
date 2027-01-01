struct Object {
    model: mat4x4<f32>,
    normal: mat4x4<f32>,
    base: vec4<f32>,
    surface: vec4<f32>,
    emissive: vec4<f32>,
    highlight: vec4<f32>,
    pick: vec4<u32>,
    look0: vec4<f32>,
    look1: vec4<f32>,
    look2: vec4<f32>,
};

@group(1) @binding(0) var<uniform> object: Object;
@group(2) @binding(0) var look_lut: texture_2d<f32>;
@group(2) @binding(1) var look_tex: texture_2d<f32>;
@group(2) @binding(2) var look_sampler: sampler;
@group(2) @binding(3) var base_map: texture_2d<f32>;
@group(2) @binding(4) var normal_map: texture_2d<f32>;
@group(2) @binding(5) var rough_map: texture_2d<f32>;
@group(2) @binding(6) var hollow_map: texture_2d<f32>;
@group(2) @binding(7) var glow_map: texture_2d<f32>;
@group(2) @binding(8) var map_sampler: sampler;

const BASE_MAP: u32 = 1u;
const NORMAL_MAP: u32 = 2u;
const ROUGH_MAP: u32 = 4u;
const HOLLOW_MAP: u32 = 8u;
const GLOW_MAP: u32 = 16u;
const CUTOFF: u32 = 32u;
const BLEND: u32 = 64u;

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) params: vec4<f32>,
    @location(5) local: vec3<f32>,
};

@vertex
fn vs_mesh(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) color: vec4<f32>, @location(4) params: vec4<f32>) -> MeshOut {
    var out: MeshOut;
    let w = object.model * vec4<f32>(p, 1.0);
    out.clip = frame.view_proj * w;
    out.world = w.xyz;
    out.normal = (object.normal * vec4<f32>(n, 0.0)).xyz;
    out.uv = uv;
    out.color = color;
    out.params = params;
    out.local = p;
    return out;
}

struct CastOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) height: f32,
};

@vertex
fn vs_cast(@location(0) p: vec3<f32>) -> @builtin(position) vec4<f32> {
    return frame.view_proj * (object.model * vec4<f32>(p, 1.0));
}

@vertex
fn vs_cast_cut(@location(0) p: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) color: vec4<f32>) -> CastOut {
    var out: CastOut;
    let w = object.model * vec4<f32>(p, 1.0);
    out.clip = frame.view_proj * w;
    out.uv = uv;
    out.alpha = color.a;
    out.height = w.y;
    return out;
}

fn opacity(uv: vec2<f32>, alpha: f32) -> f32 {
    let maps = object.pick.z;
    var a = 1.0;
    if ((maps & (CUTOFF | BLEND)) != 0u) {
        a = alpha;
        if ((maps & BASE_MAP) != 0u) {
            a = a * textureSample(base_map, map_sampler, uv).a;
        }
    }
    return a;
}

fn least_opacity() -> f32 {
    return select(0.5, object.look2.y, (object.pick.z & CUTOFF) != 0u);
}

@fragment
fn fs_cast_cut(in: CastOut) {
    if (opacity(in.uv, in.alpha) < least_opacity()) {
        discard;
    }
}

@fragment
fn fs_touch(in: CastOut) -> @location(0) vec4<f32> {
    let a = opacity(in.uv, in.alpha);
    let near = 1.0 - clamp((in.height - frame.area.z) / max(frame.area.w, 1e-4), 0.0, 1.0);
    return vec4<f32>(select(0.0, near, a >= least_opacity()));
}

@fragment
fn fs_near(in: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (opacity(in.uv, in.color.a) < least_opacity()) {
        discard;
    }
    let n = normalize(in.normal) * select(-1.0, 1.0, front);
    let depth = dot(in.world - frame.eye.xyz, frame.forward.xyz) / frame.area.w;
    return vec4<f32>(fold(n), floor(depth), fract(depth));
}

const PI: f32 = 3.14159265;

fn ggx(nh: f32, a2: f32) -> f32 {
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn smith(nv: f32, nl: f32, a2: f32) -> f32 {
    let gv = nl * sqrt(nv * nv * (1.0 - a2) + a2);
    let gl = nv * sqrt(nl * nl * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

fn schlick(f0: vec3<f32>, vh: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vh, 5.0);
}

fn direct(n: vec3<f32>, v: vec3<f32>, l_in: vec3<f32>, radiance: vec3<f32>, diffuse: vec3<f32>, f0: vec3<f32>, a2: f32) -> vec3<f32> {
    let l = normalize(l_in);
    let nl = dot(n, l);
    if (nl <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(v + l);
    let nv = max(dot(n, v), 1e-4);
    let f = schlick(f0, max(dot(v, h), 0.0));
    let spec = f * ggx(max(dot(n, h), 0.0), a2) * smith(nv, nl, a2);
    let kd = (vec3<f32>(1.0) - f) * diffuse / PI;
    return (kd + spec) * radiance * nl;
}

fn env_brdf(f0: vec3<f32>, roughness: f32, nv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

fn checker(uv: vec2<f32>) -> f32 {
    let c = floor(uv * 8.0);
    return fract((c.x + c.y) * 0.5) * 2.0;
}

fn skin_delta(nl: f32, k: f32) -> vec3<f32> {
    let uv = vec2<f32>(clamp(nl * 0.5 + 0.5, 0.0, 1.0), clamp(k / max(object.look1.x, 1e-4), 0.0, 1.0));
    let s = textureSampleLevel(look_lut, look_sampler, uv, 0.0).rgb;
    return (s - vec3<f32>(0.5)) * 2.0 * object.look1.y;
}

fn skin_light(n: vec3<f32>, v: vec3<f32>, l_in: vec3<f32>, radiance: vec3<f32>, albedo: vec3<f32>, k: f32, f0: f32, a2b: f32, a2o: f32, oil: f32) -> vec3<f32> {
    let l = normalize(l_in);
    let nl = dot(n, l);
    let diff = max(vec3<f32>(max(nl, 0.0)) + skin_delta(nl, k), vec3<f32>(0.0));
    var spec = 0.0;
    var fres = f0;
    if (nl > 0.0) {
        let h = normalize(v + l);
        let nv = max(dot(n, v), 1e-4);
        let nh = max(dot(n, h), 0.0);
        fres = f0 + (1.0 - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
        spec = fres * (ggx(nh, a2b) * smith(nv, nl, a2b) + oil * ggx(nh, a2o) * smith(nv, nl, a2o)) * nl;
    }
    return (diff * albedo / PI * (1.0 - fres) + vec3<f32>(spec)) * radiance;
}

fn flag_shadow(p: vec3<f32>, q: vec3<f32>) -> f32 {
    let count = i32(frame.area.y);
    for (var i = 0; i < count; i = i + 1) {
        let c = frame.flags[i * 3].xyz;
        let u = frame.flags[i * 3 + 1];
        let w = frame.flags[i * 3 + 2];
        let nrm = cross(u.xyz, w.xyz);
        let d = q - p;
        let den = dot(d, nrm);
        if (abs(den) > 1e-6) {
            let t = dot(c - p, nrm) / den;
            if (t > 0.0 && t < 1.0) {
                let h = p + d * t - c;
                if (abs(dot(h, u.xyz)) < u.w && abs(dot(h, w.xyz)) < w.w) {
                    return 0.0;
                }
            }
        }
    }
    return 1.0;
}

fn area_light(i: i32, p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, f0: vec3<f32>, a2: f32, skin: bool, k: f32) -> vec3<f32> {
    let c = frame.lights[i * 4];
    let u = frame.lights[i * 4 + 1];
    let w = frame.lights[i * 4 + 2];
    let radiance = frame.lights[i * 4 + 3].rgb;
    let ln = cross(u.xyz, w.xyz);
    let disk = c.w > 0.5;
    let area = select(4.0 * u.w * w.w, PI * u.w * w.w, disk);
    var diff = vec3<f32>(0.0);
    for (var sx = 0; sx < 3; sx = sx + 1) {
        for (var sy = 0; sy < 3; sy = sy + 1) {
            let fa = (f32(sx) + 0.5) / 3.0;
            let fb = (f32(sy) + 0.5) / 3.0;
            var off = u.xyz * (fa * 2.0 - 1.0) * u.w + w.xyz * (fb * 2.0 - 1.0) * w.w;
            if (disk) {
                let r = sqrt(fa);
                let ang = fb * 6.2831853 + fa * 2.1;
                off = u.xyz * r * cos(ang) * u.w + w.xyz * r * sin(ang) * w.w;
            }
            let s = c.xyz + off;
            let lv = s - p;
            let d2 = max(dot(lv, lv), 1e-6);
            let l = lv / sqrt(d2);
            let cosl = max(dot(-l, ln), 0.0);
            let nl = dot(n, l);
            let g = cosl * (area / 9.0) / d2 * flag_shadow(p, s);
            if (skin) {
                diff += max(vec3<f32>(max(nl, 0.0)) + skin_delta(nl, k), vec3<f32>(0.0)) * g;
            } else {
                diff += vec3<f32>(max(nl, 0.0) * g);
            }
        }
    }
    var spec = vec3<f32>(0.0);
    let r = reflect(-v, n);
    let rd = dot(r, ln);
    if (rd < -1e-4) {
        let t = dot(c.xyz - p, ln) / rd;
        if (t > 0.0) {
            let local = p + r * t - c.xyz;
            var cu = clamp(dot(local, u.xyz), -u.w, u.w);
            var cv = clamp(dot(local, w.xyz), -w.w, w.w);
            if (disk) {
                let len = length(vec2<f32>(cu / u.w, cv / w.w));
                if (len > 1.0) {
                    cu = cu / len;
                    cv = cv / len;
                }
            }
            let sp = c.xyz + u.xyz * cu + w.xyz * cv;
            let lv = sp - p;
            let d2 = max(dot(lv, lv), 1e-6);
            let l = lv / sqrt(d2);
            let nl = dot(n, l);
            if (nl > 0.0) {
                let h = normalize(v + l);
                let nv = max(dot(n, v), 1e-4);
                let alpha = sqrt(sqrt(a2));
                let widened = clamp(alpha + sqrt(area / PI) / (2.0 * sqrt(d2)), 0.0, 1.0);
                let a2w = max(widened * widened * widened * widened, 1e-6);
                let f = schlick(f0, max(dot(v, h), 0.0));
                let cosl = max(dot(-l, ln), 0.0);
                spec = f * ggx(max(dot(n, h), 0.0), a2w) * smith(nv, nl, a2w) * nl * (a2 / a2w) * area * cosl / d2 * flag_shadow(p, sp);
            }
        }
    }
    return (diff * albedo / PI + spec) * radiance;
}

fn area_lights(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, f0: vec3<f32>, a2: f32, skin: bool, k: f32, first: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let count = i32(frame.area.x);
    for (var i = 0; i < count; i = i + 1) {
        sum += area_light(i, p, n, v, albedo, f0, a2, skin, k) * select(vec3<f32>(1.0), first, i == 0);
    }
    return sum;
}

fn eye_uv(d: vec3<f32>) -> vec2<f32> {
    let theta = acos(clamp(d.z, -1.0, 1.0));
    let xy = d.xy;
    let len = length(xy);
    if (len < 1e-6) {
        return vec2<f32>(0.5, 0.5);
    }
    return vec2<f32>(0.5, 0.5) + vec2<f32>(xy.x, -xy.y) / len * min(theta / PI, 0.5);
}

struct Tiled {
    color: vec3<f32>,
    roughness: f32,
    metallic: f32,
    normal: vec3<f32>,
};

fn tiled_side(n: vec3<f32>, wx: vec3<f32>, wy: vec3<f32>, side: vec2<f32>, sx: vec2<f32>, sy: vec2<f32>) -> Tiled {
    let k = object.look0.xy;
    let uv = side * k;
    let ux = sx * k;
    let uy = sy * k;
    var out: Tiled;
    out.color = textureSampleGrad(look_tex, look_sampler, uv, ux, uy).rgb;
    let s = textureSampleGrad(look_lut, look_sampler, uv, ux, uy);
    out.roughness = s.b;
    out.metallic = s.a;
    let bump = (s.rg * 2.0 - vec2<f32>(1.0)) * object.look0.z;
    let a = cross(wy, n);
    let b = cross(n, wx);
    let t = a * ux.x + b * uy.x;
    let w = a * ux.y + b * uy.y;
    let scale = inverseSqrt(max(max(dot(t, t), dot(w, w)), 1e-24));
    let up = sqrt(max(1.0 - dot(bump, bump), 0.04));
    let bent = t * scale * bump.x - w * scale * bump.y + n * up * sign(dot(cross(wx, wy), n) + 1e-20);
    out.normal = bent * sign(dot(bent, n) + 1e-20);
    return out;
}

fn tiled(n: vec3<f32>, world: vec3<f32>, q: vec3<f32>, wx: vec3<f32>, wy: vec3<f32>, qx: vec3<f32>, qy: vec3<f32>, shares: vec2<f32>) -> Tiled {
    let w = vec3<f32>(shares, max(1.0 - shares.x - shares.y, 0.0));
    var out: Tiled;
    out.color = vec3<f32>(0.0);
    out.roughness = 0.0;
    out.metallic = 0.0;
    out.normal = vec3<f32>(0.0);
    var sum = 0.0;
    for (var i = 0; i < 3; i = i + 1) {
        let share = w[i];
        if (share < 0.02) {
            continue;
        }
        var m: Tiled;
        if (i == 0) {
            m = tiled_side(n, wx, wy, vec2<f32>(q.z, -q.y), vec2<f32>(qx.z, -qx.y), vec2<f32>(qy.z, -qy.y));
        } else if (i == 1) {
            m = tiled_side(n, wx, wy, q.xz, qx.xz, qy.xz);
        } else {
            m = tiled_side(n, wx, wy, vec2<f32>(q.x, -q.y), vec2<f32>(qx.x, -qx.y), vec2<f32>(qy.x, -qy.y));
        }
        out.color += m.color * share;
        out.roughness += m.roughness * share;
        out.metallic += m.metallic * share;
        out.normal += m.normal * share;
        sum += share;
    }
    let k = 1.0 / max(sum, 1e-4);
    out.color *= k;
    out.roughness *= k;
    out.metallic *= k;
    out.normal = normalize(out.normal + n * 1e-4);
    return out;
}

fn bent(n: vec3<f32>, world: vec3<f32>, uv: vec2<f32>, texel: vec3<f32>) -> vec3<f32> {
    let wx = dpdx(world);
    let wy = dpdy(world);
    let ux = dpdx(uv);
    let uy = dpdy(uv);
    let bump = (texel.xy * 2.0 - 1.0) * object.look2.x;
    let up = max(texel.z * 2.0 - 1.0, 0.05);
    let a = cross(wy, n);
    let b = cross(n, wx);
    let t = a * ux.x + b * uy.x;
    let w = a * ux.y + b * uy.y;
    let scale = inverseSqrt(max(max(dot(t, t), dot(w, w)), 1e-24));
    let out = (t * bump.x - w * bump.y) * scale + n * up * sign(dot(cross(wx, wy), n) + 1e-20);
    return normalize(out * sign(dot(out, n) + 1e-20));
}

struct Coat {
    light: vec3<f32>,
    keep: f32,
};

const COAT_ROUGH: f32 = 0.16;
const COAT_ROOM: f32 = 2.6;

fn coated(p: vec3<f32>, n: vec3<f32>, v: vec3<f32>, amount: f32, key: f32, area: f32, open: f32) -> Coat {
    var out: Coat;
    let a = COAT_ROUGH * COAT_ROUGH;
    let a2 = a * a;
    let f0 = vec3<f32>(0.04);
    let none = vec3<f32>(0.0);
    let f = (0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0)) * amount;
    var c = direct(n, v, frame.key_dir.xyz, frame.key_col.rgb, none, f0, a2) * key;
    c += direct(n, v, frame.fill_dir.xyz, frame.fill_col.rgb, none, f0, a2) * open;
    c += direct(n, v, frame.rim_dir.xyz, frame.rim_col.rgb, none, f0, a2) * open;
    c += area_lights(p, n, v, none, f0, a2, false, 0.0, vec3<f32>(area));
    c = c * amount;
    let r = reflect(-v, n);
    if (light_set.view.y > 0.5) {
        let seen = room(r, n, 0.01);
        c += (seen.sky * frame.sky.w * open + (seen.key * mix(key, 1.0, 0.25) + seen.others * open) * COAT_ROOM) * f;
    } else {
        c += environment(r) * frame.sky.w * open * f;
    }
    out.light = c;
    out.keep = 1.0 - f;
    return out;
}

fn shade(in: MeshOut, front: bool) -> vec4<f32> {
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let plain = n;
    let maps = object.pick.z;
    let curvature = length(fwidth(in.normal)) / max(length(fwidth(in.world)), 1e-7) * 0.001;
    let mode = object.pick.y;
    let v = view_dir(in.world);
    var base = object.base.rgb * in.color.rgb;
    let check = object.surface.w;
    if (check > 0.0) {
        base = base * mix(1.0, mix(0.35, 1.0, checker(in.uv)), check);
    }
    var metallic = clamp(object.base.w, 0.0, 1.0);
    var gloss = clamp(in.color.a, 0.0, 1.0);
    var alpha = 1.0;
    if ((maps & (CUTOFF | BLEND)) != 0u) {
        alpha = gloss;
        gloss = 1.0;
    }
    var roughness = clamp(mix(1.0, object.surface.x, gloss), 0.045, 1.0);
    var reflectance = object.surface.y * gloss;
    var hollow = 1.0;
    var glow = vec3<f32>(1.0);
    if ((maps & BASE_MAP) != 0u) {
        let s = textureSample(base_map, map_sampler, in.uv);
        base = base * s.rgb;
        if ((maps & (CUTOFF | BLEND)) != 0u) {
            alpha = alpha * s.a;
        }
    }
    if ((maps & ROUGH_MAP) != 0u) {
        let s = textureSample(rough_map, map_sampler, in.uv);
        roughness = clamp(roughness * s.g, 0.045, 1.0);
        metallic = metallic * s.b;
    }
    if ((maps & NORMAL_MAP) != 0u) {
        let s = textureSample(normal_map, map_sampler, in.uv).xyz;
        n = bent(n, in.world, in.uv, s);
        let long = clamp(length(s * 2.0 - 1.0), 0.3, 1.0);
        let spread = (1.0 - long) / long * object.look2.x * object.look2.x;
        roughness = min(pow(pow(roughness, 4.0) + 0.5 * spread, 0.25), 1.0);
    }
    if ((maps & HOLLOW_MAP) != 0u) {
        hollow = textureSample(hollow_map, map_sampler, in.uv).r;
    }
    if ((maps & GLOW_MAP) != 0u) {
        glow = textureSample(glow_map, map_sampler, in.uv).rgb;
    }
    var spec_n = n;
    if (mode == 2u) {
        let radius = max(object.look0.x, 1e-6);
        let limbus = object.look0.y;
        let inv = transpose(mat3x3<f32>(object.normal[0].xyz, object.normal[1].xyz, object.normal[2].xyz));
        let d = normalize(in.local / radius);
        let vl = normalize(inv * v);
        var albedo = textureSampleLevel(look_tex, look_sampler, eye_uv(d), 0.0).rgb;
        let r_uv = acos(clamp(d.z, -1.0, 1.0)) / PI;
        let inside = 1.0 - smoothstep(limbus * 0.92, limbus * 1.08, r_uv);
        if (inside > 0.0) {
            let nc = normalize(d + vec3<f32>(0.0, 0.0, object.look1.x));
            let t = refract(-vl, nc, 1.0 / max(object.look0.z, 1.0));
            let plane = cos(limbus * PI) - object.look0.w;
            let s = (plane - d.z) / min(t.z, -1e-3);
            let h = d + t * max(s, 0.0);
            let rho = min(length(h.xy), sin(limbus * PI));
            let dir = select(vec2<f32>(0.0, 0.0), h.xy / max(length(h.xy), 1e-6), length(h.xy) > 1e-6);
            let uv2 = vec2<f32>(0.5, 0.5) + vec2<f32>(dir.x, -dir.y) * asin(rho) / PI;
            let iris = textureSampleLevel(look_tex, look_sampler, uv2, 0.0).rgb;
            albedo = mix(albedo, iris, inside);
            spec_n = normalize((object.normal * vec4<f32>(nc, 0.0)).xyz);
        }
        base = albedo;
        roughness = mix(0.25, 0.04, inside);
        reflectance = 0.45;
    }
    if (mode == 4u) {
        let q = in.params.xyz;
        let m = tiled(n, in.world, q, dpdx(in.world), dpdy(in.world), dpdx(q), dpdy(q), in.uv);
        base = base * m.color;
        roughness = clamp(m.roughness, 0.045, 1.0);
        metallic = clamp(m.metallic, 0.0, 1.0);
        reflectance = object.look0.w;
        n = m.normal;
        spec_n = n;
    }
    n = normalize(n - v * min(dot(n, v), 0.0));
    let a = roughness * roughness;
    let a2 = a * a;
    let f0 = mix(vec3<f32>(0.16 * reflectance * reflectance), base, metallic);
    let diffuse = base * (1.0 - metallic);
    var color = vec3<f32>(0.0);
    let nv = max(dot(n, v), 1e-4);
    var shadow = 1.0;
    if (light_set.casts.x + light_set.casts.y > 0.5) {
        let toward = dot(plain, light_set.key.xyz);
        if (toward > -0.15) {
            shadow = key_shadow(in.world, plain, in.clip.xy, light_set.casts.w > 0.5, SOFT, 0.9);
        } else {
            shadow = 0.0;
        }
    }
    let key_open = select(1.0, shadow, light_set.casts.x > 0.5);
    let area_open = select(1.0, shadow, light_set.casts.y > 0.5);
    var open = hollow;
    if (light_set.view.x > 0.5) {
        open = open * near_occlusion(in.clip.xy, dot(in.world - frame.eye.xyz, frame.forward.xyz));
    }
    let across = cross(dpdx(in.world), dpdy(in.world));
    let face = across * sign(dot(across, v)) / max(length(across), 1e-20);
    let above = clamp(1.25 + 1.6 * dot(reflect(-v, n), face), 0.0, 1.0);
    let sheen_open = clamp(pow(nv + open, exp2(-16.0 * roughness - 1.0)) - 1.0 + open, 0.0, 1.0) * above * above;
    if (mode == 3u) {
        let t = (dot(n, normalize(frame.key_dir.xyz)) * 0.5 + 0.5) * mix(0.45, 1.0, key_open);
        let bands = max(object.look0.x, 1.0);
        let q = clamp(floor(t * bands) / max(bands - 1.0, 1.0), 0.0, 1.0);
        var toon = mix(object.look1.rgb * base, base, q);
        toon += base * object.look0.y * smoothstep(0.62, 0.78, 1.0 - nv);
        var shown_t = clamp(toon, vec3<f32>(0.0), vec3<f32>(1.0));
        let lit_t = object.highlight.w;
        if (lit_t > 0.0) {
            shown_t = mix(shown_t, object.highlight.rgb, clamp(lit_t * 0.3, 0.0, 1.0));
        }
        return vec4<f32>(present(shown_t) * select(1.0, alpha, (maps & BLEND) != 0u), alpha);
    }
    if (mode == 1u) {
        let ior = object.look0.x;
        let f0s = pow((ior - 1.0) / (ior + 1.0), 2.0) * gloss;
        let ab = object.look0.y * object.look0.y;
        let wet = in.params.y;
        let sleek = mix(0.25 + 0.7 * object.look0.z, 0.08, wet);
        let ao = sleek * sleek;
        let oil = clamp(object.look0.w + in.params.x + wet, 0.0, 1.0) * 0.5;
        color = skin_light(n, v, frame.key_dir.xyz, frame.key_col.rgb, base, curvature, f0s, ab * ab, ao * ao, oil) * bled(key_open);
        color += skin_light(n, v, frame.fill_dir.xyz, frame.fill_col.rgb, base, curvature, f0s, ab * ab, ao * ao, oil) * bled(open);
        color += skin_light(n, v, frame.rim_dir.xyz, frame.rim_col.rgb * 0.6, base, curvature, f0s, max(ab * ab, 0.25), ao * ao, 0.0) * bled(open * open);
        color += area_lights(in.world, n, v, base, vec3<f32>(f0s), ab * ab, true, curvature, bled(area_open));
        color += base * in.params.z * 0.25 * pow(1.0 - nv, 4.0) * frame.key_col.rgb * key_open;
        let r = reflect(-v, n);
        let rs = object.look0.y;
        if (light_set.view.y > 0.5) {
            let seen = room(r, n, rs * rs);
            let panels = seen.key * mix(key_open, 1.0, 0.25) + seen.others * open;
            color += base * dome(n.y) * frame.sky.w * bled(open) + (seen.sky * frame.sky.w + panels) * env_brdf(vec3<f32>(f0s), rs, nv) * sheen_open;
        } else {
            color += (base * environment(n) * bled(open) + mix(environment(r), environment(n), rs * rs) * env_brdf(vec3<f32>(f0s), rs, nv) * sheen_open) * frame.sky.w;
        }
    } else {
        color = direct(n, v, frame.key_dir.xyz, frame.key_col.rgb, diffuse, f0, a2) * key_open;
        color += direct(n, v, frame.fill_dir.xyz, frame.fill_col.rgb, diffuse, f0, a2) * open;
        color += direct(n, v, frame.rim_dir.xyz, frame.rim_col.rgb, diffuse, f0, a2) * open * open;
        color += area_lights(in.world, n, v, diffuse, f0, a2, false, 0.0, vec3<f32>(area_open));
        if (mode == 2u) {
            let sa = 0.04 * 0.04;
            color += direct(spec_n, v, frame.key_dir.xyz, frame.key_col.rgb, vec3<f32>(0.0), vec3<f32>(0.025), sa * sa) * key_open;
        }
        let r = reflect(-v, spec_n);
        if (light_set.view.y > 0.5) {
            let seen = room(r, n, a);
            let panels = seen.key * mix(key_open, 1.0, 0.25) + seen.others * open;
            color += diffuse * dome(n.y) * frame.sky.w * open + (seen.sky * frame.sky.w + panels) * env_brdf(f0, roughness, nv) * sheen_open;
        } else {
            let irradiance = environment(n);
            let prefiltered = mix(environment(r), irradiance, a);
            color += (diffuse * irradiance * open + prefiltered * env_brdf(f0, roughness, nv) * sheen_open) * frame.sky.w;
        }
    }
    color += object.emissive.rgb * glow;
    var film = vec3<f32>(0.0);
    let coat = clamp(object.look2.z, 0.0, 1.0);
    if (coat > 0.0) {
        let over = coated(in.world, select(plain, spec_n, mode == 2u), v, coat, key_open, area_open, open);
        if ((maps & BLEND) != 0u) {
            film = over.light;
            color = color * over.keep;
        } else {
            color = color * over.keep + over.light;
        }
    }
    var shown = tonemap(color);
    let lit = object.highlight.w;
    if (lit > 0.0) {
        let rim = pow(1.0 - nv, 3.0);
        shown = mix(shown, object.highlight.rgb, clamp(lit * (0.1 + 0.55 * rim), 0.0, 1.0));
    }
    if ((maps & BLEND) != 0u) {
        let shine = tonemap(film);
        let cover = max(alpha, max(shine.r, max(shine.g, shine.b)));
        return vec4<f32>(min(present(shown) * alpha + present(shine), vec3<f32>(1.0)), cover);
    }
    return vec4<f32>(present(shown), alpha);
}

fn bled(open: f32) -> vec3<f32> {
    return pow(vec3<f32>(max(open, 0.0)), vec3<f32>(0.82, 1.1, 1.2));
}

@fragment
fn fs_mesh(in: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return shade(in, front);
}

@fragment
fn fs_cutout(in: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let c = shade(in, front);
    let sharp = clamp((c.a - object.look2.y) / max(fwidth(c.a), 1e-3) + 0.5, 0.0, 1.0);
    if (sharp <= 0.0) {
        discard;
    }
    return vec4<f32>(c.rgb, sharp);
}

@fragment
fn fs_cutout_hard(in: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let c = shade(in, front);
    if (c.a < object.look2.y) {
        discard;
    }
    return vec4<f32>(c.rgb, 1.0);
}

@vertex
fn vs_outline(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>) -> @builtin(position) vec4<f32> {
    var clip = frame.view_proj * (object.model * vec4<f32>(p, 1.0));
    let nw = (object.normal * vec4<f32>(n, 0.0)).xyz;
    let nc = (frame.view_proj * vec4<f32>(nw, 0.0)).xy * frame.viewport.xy;
    let len = length(nc);
    if (len > 1e-6) {
        clip = vec4<f32>(clip.xy + nc / len * object.surface.z * 2.0 / frame.viewport.xy * clip.w, clip.zw);
    }
    return clip;
}

@fragment
fn fs_outline() -> @location(0) vec4<f32> {
    return vec4<f32>(present(object.highlight.rgb), 1.0);
}

@fragment
fn fs_pick(in: MeshOut) -> @location(0) vec2<u32> {
    if (opacity(in.uv, in.color.a) < min(least_opacity(), 0.5)) {
        discard;
    }
    let d = in.world - frame.eye.xyz;
    let distance = select(length(d), dot(d, frame.forward.xyz), frame.viewport.z > 0.5);
    return vec2<u32>(object.pick.x, bitcast<u32>(distance));
}
