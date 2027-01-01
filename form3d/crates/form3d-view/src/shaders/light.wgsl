struct Light {
    shadow: mat4x4<f32>,
    key: vec4<f32>,
    casts: vec4<f32>,
    view: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    near: vec4<f32>,
    contact: vec4<f32>,
    dome: array<vec4<f32>, 3>,
};

@group(3) @binding(0) var<uniform> light_set: Light;
@group(3) @binding(1) var shadow_map: texture_depth_2d;
@group(3) @binding(2) var hair_map: texture_depth_2d;
@group(3) @binding(3) var shadow_sampler: sampler_comparison;
@group(3) @binding(4) var occlusion_map: texture_2d<f32>;
@group(3) @binding(5) var contact_map: texture_2d<f32>;
@group(3) @binding(6) var contact_sampler: sampler;

const TAPS: i32 = 16;
const SOFT: f32 = 7.0;
const SOFT_FLOOR: f32 = 16.0;
const HAIR_COVER: f32 = 0.8;

fn speckle(at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(at), vec2<f32>(0.06711056, 0.00583715))));
}

fn fold(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    let over = (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    return select(over, p, n.z >= 0.0);
}

fn unfold(p: vec2<f32>) -> vec3<f32> {
    let z = 1.0 - abs(p.x) - abs(p.y);
    let over = (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    return normalize(vec3<f32>(select(over, p, z >= 0.0), z));
}

fn spiral(i: i32, count: i32, turn: f32) -> vec2<f32> {
    let r = sqrt((f32(i) + 0.5) / f32(count));
    let a = f32(i) * 2.39996323 + turn;
    return vec2<f32>(cos(a), sin(a)) * r;
}

fn key_shadow(world: vec3<f32>, n: vec3<f32>, at: vec2<f32>, strands: bool, soft: f32, inner: f32) -> f32 {
    let texel = light_set.casts.z;
    let m = light_set.shadow;
    let lift = world + n * texel * 1.5 + light_set.key.xyz * texel;
    let c = (m * vec4<f32>(lift, 1.0)).xyz;
    let edge = max(abs(c.x), abs(c.y));
    if (edge >= 1.0) {
        return 1.0;
    }
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let across = normalize(vec3<f32>(m[0][0], m[1][0], m[2][0]));
    let upward = normalize(vec3<f32>(m[0][1], m[1][1], m[2][1]));
    let facing = max(dot(n, light_set.key.xyz), 0.25);
    let slope = -vec2<f32>(dot(n, across), dot(n, upward)) / facing;
    let step_uv = soft / f32(textureDimensions(shadow_map).x);
    let step_m = soft * texel;
    let turn = speckle(at) * 6.2831853;
    var lit = 0.0;
    var through = 0.0;
    for (var i = 0; i < TAPS; i = i + 1) {
        let o = spiral(TAPS - 1 - i, TAPS, turn);
        let rise = dot(slope, o) * step_m;
        let z = clamp(c.z - rise / light_set.key.w, 0.0, 0.99999);
        let tap = uv + o * vec2<f32>(1.0, -1.0) * step_uv;
        lit += textureSampleCompareLevel(shadow_map, shadow_sampler, tap, z);
        if (strands) {
            through += textureSampleCompareLevel(hair_map, shadow_sampler, tap, z);
        }
        if (i == 4 && (lit < 0.01 || (lit > 4.99 && (!strands || through > 4.99)))) {
            lit = lit * f32(TAPS) / 5.0;
            through = through * f32(TAPS) / 5.0;
            break;
        }
    }
    lit = lit / f32(TAPS);
    if (strands) {
        lit = lit * mix(1.0, through / f32(TAPS), HAIR_COVER);
    }
    return mix(lit, 1.0, smoothstep(inner, 1.0, edge));
}

fn near_occlusion(at: vec2<f32>, depth: f32) -> f32 {
    let most = vec2<i32>(light_set.near.zw) - 1;
    let q = at * light_set.view.zw - 0.5;
    let base = floor(q);
    let f = q - base;
    var sum = 0.0;
    var total = 1e-5;
    for (var i = 0; i < 4; i = i + 1) {
        let o = vec2<i32>(i & 1, i >> 1u);
        let s = textureLoad(occlusion_map, clamp(vec2<i32>(base) + o, vec2<i32>(0), most), 0).rg;
        let share = mix(1.0 - f, f, vec2<f32>(o));
        let w = (share.x * share.y + 0.01) / (0.002 + abs(s.g - depth) / max(depth, 1e-4));
        sum += s.r * w;
        total += w;
    }
    return clamp(sum / total, 0.0, 1.0);
}

fn dome(y: f32) -> vec3<f32> {
    return max(light_set.dome[0].rgb + light_set.dome[1].rgb * y + light_set.dome[2].rgb * (1.5 * y * y - 0.5), vec3<f32>(0.0));
}

fn panel_edge(x: f32, half: f32, blur: f32) -> f32 {
    return smoothstep(-blur, blur, x + half) - smoothstep(-blur, blur, x - half);
}

fn panel(d: vec3<f32>, toward: vec3<f32>, size: vec2<f32>, blur: f32) -> f32 {
    let z = dot(d, toward);
    if (z < 0.05) {
        return 0.0;
    }
    let u = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), toward) + vec3<f32>(1e-4, 0.0, 0.0));
    let v = cross(toward, u);
    return panel_edge(dot(d, u) / z, size.x, blur) * panel_edge(dot(d, v) / z, size.y, blur);
}

struct Room {
    sky: vec3<f32>,
    key: vec3<f32>,
    others: vec3<f32>,
};

fn room(d: vec3<f32>, n: vec3<f32>, a: f32) -> Room {
    var out: Room;
    let blur = 0.02 + 1.6 * a;
    let clear = 1.0 - smoothstep(0.06, 0.4, a);
    out.sky = mix(environment(d), dome(n.y), clamp(a * 1.4, 0.0, 1.0));
    out.key = frame.key_col.rgb * panel(d, normalize(frame.key_dir.xyz), vec2<f32>(0.22, 0.3), blur) * clear;
    out.others = frame.fill_col.rgb * panel(d, normalize(frame.fill_dir.xyz), vec2<f32>(0.13, 0.5), blur) * clear;
    out.others += frame.rim_col.rgb * panel(d, normalize(frame.rim_dir.xyz), vec2<f32>(0.45, 0.25), blur) * clear;
    return out;
}
