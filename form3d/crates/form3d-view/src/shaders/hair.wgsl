struct Hair {
    origin: vec4<f32>,
    dims: vec4<f32>,
    shade: vec4<f32>,
    spare: vec4<f32>,
    moved: mat4x4<f32>,
    back: mat4x4<f32>,
};

@group(1) @binding(0) var<uniform> hair: Hair;
@group(1) @binding(1) var volume: texture_3d<f32>;
@group(1) @binding(2) var volume_sampler: sampler;

const PI: f32 = 3.14159265;
const ETA: f32 = 1.55;
const AZIMUTHAL: f32 = 0.3;

struct HairOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) tangent: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) edge: vec4<f32>,
    @location(4) shade: f32,
    @location(5) built: vec3<f32>,
};

@vertex
fn vs_hair(@location(0) built: vec3<f32>, @location(1) along: vec3<f32>, @location(2) sr: f32, @location(3) color: vec4<f32>, @location(4) tr: vec2<f32>) -> HairOut {
    var out: HairOut;
    let p = (hair.moved * vec4<f32>(built, 1.0)).xyz;
    let t = normalize((hair.moved * vec4<f32>(along, 0.0)).xyz);
    let side = select(-1.0, 1.0, sr >= 0.0);
    let radius = abs(sr);
    let half_view = frame.viewport.xy * 0.5;
    let c0 = frame.view_proj * vec4<f32>(p, 1.0);
    let w0 = max(abs(c0.w), 1e-6);
    let c1 = frame.view_proj * vec4<f32>(p + t * 0.001, 1.0);
    let s0 = c0.xy / w0 * half_view;
    let s1 = c1.xy / max(abs(c1.w), 1e-6) * half_view;
    var dir = s1 - s0;
    if (length(dir) < 1e-6) {
        dir = vec2<f32>(1.0, 0.0);
    }
    dir = normalize(dir);
    let perp = vec2<f32>(-dir.y, dir.x);
    let v = view_dir(p);
    var across = cross(t, v);
    if (length(across) < 1e-6) {
        across = cross(t, vec3<f32>(0.0, 1.0, 0.0));
    }
    let cs = frame.view_proj * vec4<f32>(p + normalize(across) * radius, 1.0);
    let half_px = length(cs.xy / max(abs(cs.w), 1e-6) * half_view - s0);
    let hw = max(half_px, 0.5);
    let drawn = hw + 0.5;
    let offset = perp * drawn * side / half_view;
    out.clip = vec4<f32>(c0.xy + offset * c0.w, c0.z, c0.w);
    out.world = p;
    out.tangent = t;
    out.color = color.rgb * color.rgb;
    out.edge = vec4<f32>(side * drawn, drawn, half_px / hw, tr.x);
    out.shade = 0.9 + 0.2 * tr.y;
    out.built = built;
    return out;
}

@vertex
fn vs_hair_cast(@location(0) built: vec3<f32>, @location(1) along: vec3<f32>, @location(2) sr: f32, @location(4) tr: vec2<f32>) -> @builtin(position) vec4<f32> {
    let p = (hair.moved * vec4<f32>(built, 1.0)).xyz;
    let t = (hair.moved * vec4<f32>(along, 0.0)).xyz;
    let across = cross(t, frame.forward.xyz);
    let side = normalize(across + vec3<f32>(1e-7, 0.0, 0.0)) * sign(sr);
    let c = frame.view_proj * vec4<f32>(p, 1.0);
    let edge = (frame.view_proj * vec4<f32>(side, 0.0)).xy * frame.viewport.xy * 0.5;
    let wide = length(edge) * abs(sr);
    let drawn = max(wide, 0.6);
    let kept = tr.y < clamp(wide / 0.6 * 1.5, 0.08, 1.0);
    let at = vec4<f32>(c.xy + edge / max(length(edge), 1e-6) * drawn * 2.0 / frame.viewport.xy, c.z, 1.0);
    return select(vec4<f32>(0.0, 0.0, 2.0, 1.0), at, kept);
}

fn gauss(x: f32, s: f32) -> f32 {
    return exp(-0.5 * x * x / (s * s)) / (2.5066283 * s);
}

fn fresnel(eta: f32, c: f32) -> f32 {
    let ci = clamp(c, 0.0, 1.0);
    let s2 = 1.0 - ci * ci;
    let t2 = s2 / (eta * eta);
    if (t2 >= 1.0) {
        return 1.0;
    }
    let ct = sqrt(1.0 - t2);
    let rs = (ci - eta * ct) / (ci + eta * ct);
    let rp = (eta * ci - ct) / (eta * ci + ct);
    return 0.5 * (rs * rs + rp * rp);
}

fn absorption(albedo: vec3<f32>) -> vec3<f32> {
    let b = AZIMUTHAL;
    let d = 5.969 - 0.215 * b + 2.532 * b * b - 10.73 * b * b * b + 5.574 * b * b * b * b + 0.245 * b * b * b * b * b;
    let l = log(clamp(albedo, vec3<f32>(1e-4), vec3<f32>(1.0))) / d;
    return l * l;
}

fn density(p: vec3<f32>) -> f32 {
    let uvw = (p - hair.origin.xyz) / (hair.origin.w * hair.dims.xyz);
    if (any(uvw < vec3<f32>(0.0)) || any(uvw > vec3<f32>(1.0))) {
        return 0.0;
    }
    return textureSampleLevel(volume, volume_sampler, uvw, 0.0).r * hair.dims.w;
}

fn ambient(p: vec3<f32>) -> f32 {
    let uvw = (p - hair.origin.xyz) / (hair.origin.w * hair.dims.xyz);
    if (any(uvw < vec3<f32>(0.0)) || any(uvw > vec3<f32>(1.0))) {
        return 1.0;
    }
    return textureSampleLevel(volume, volume_sampler, uvw, 0.0).g;
}

fn optical_depth(p: vec3<f32>, l: vec3<f32>) -> f32 {
    let step = hair.origin.w * 2.0;
    var tau = 0.0;
    for (var i = 1; i <= 9; i = i + 1) {
        tau = tau + density(p + l * (step * (f32(i) - 0.4))) * step;
    }
    return tau * hair.shade.x;
}

struct Lobes {
    single: vec3<f32>,
    multiple: vec3<f32>,
};

fn scatter(t: vec3<f32>, v: vec3<f32>, l: vec3<f32>, albedo: vec3<f32>, sigma: vec3<f32>, rough: f32, tilt: f32) -> Lobes {
    var out: Lobes;
    let si = clamp(dot(l, t), -1.0, 1.0);
    let sr = clamp(dot(v, t), -1.0, 1.0);
    let ti = asin(si);
    let tr = asin(sr);
    let th = 0.5 * (ti + tr);
    let td = 0.5 * (tr - ti);
    let cd = max(cos(td), 0.6);
    let lp = l - t * si;
    let vp = v - t * sr;
    let cphi = clamp(dot(lp, vp) * inverseSqrt(max(dot(lp, lp) * dot(vp, vp), 1e-10)), -1.0, 1.0);
    let phi = acos(cphi);
    let half_phi = cos(0.5 * phi);
    let f_r = min(fresnel(ETA, cd * half_phi), 0.2);
    let n_r = 0.23 * half_phi * f_r;
    let sin_t = sin(td) / ETA;
    let ct = sqrt(max(1.0 - sin_t * sin_t, 0.05));
    let tr_one = exp(-sigma * (20.0 / ct));
    let f0 = fresnel(ETA, cd);
    let a_tt = (1.0 - f0) * (1.0 - f0) * tr_one;
    let a_trt = (1.0 - f0) * (1.0 - f0) * f0 * tr_one * tr_one;
    let n_tt = 0.35 * a_tt * gauss(PI - phi, 0.35 + AZIMUTHAL);
    let n_trt = a_trt * (0.06 + 0.12 * half_phi);
    let m_r = gauss(th + 2.0 * tilt, rough);
    let m_tt = gauss(th - tilt, 0.5 * rough);
    let m_trt = gauss(th - 3.0 * tilt, 2.0 * rough);
    let ci = sqrt(max(1.0 - si * si, 0.0));
    out.single = (vec3<f32>(m_r * n_r) + m_tt * n_tt + m_trt * n_trt) * (ci / (cd * cd));
    out.multiple = albedo * (0.7 * (0.3 + 0.7 * ci) / PI);
    return out;
}

fn light(t: vec3<f32>, v: vec3<f32>, l_in: vec3<f32>, radiance: vec3<f32>, built: vec3<f32>, albedo: vec3<f32>, sigma: vec3<f32>, rough: f32, tilt: f32) -> vec3<f32> {
    let l = normalize(l_in);
    let lobes = scatter(t, v, l, albedo, sigma, rough, tilt);
    let l_built = normalize((hair.back * vec4<f32>(l, 0.0)).xyz);
    let tau = optical_depth(built, l_built);
    let pass_through = 1.0 - 0.75 * sqrt(albedo);
    let from_roots = built - hair.spare.xyz;
    let outward = normalize(vec3<f32>(from_roots.x, max(from_roots.y, 0.0), from_roots.z) + vec3<f32>(0.0, 1e-4, 0.0));
    let body = select(1.0, smoothstep(-0.35, 0.15, dot(l_built, outward)), hair.spare.w > 0.5);
    let direct = exp(-tau * pass_through) * body;
    let soft = max(exp(-0.3 * tau * pass_through) * sqrt(body), vec3<f32>(0.24));
    return (lobes.single * direct + lobes.multiple * soft) * radiance;
}

@fragment
fn fs_hair(in: HairOut) -> @location(0) vec4<f32> {
    let x = abs(in.edge.x);
    let along = in.edge.w;
    var alpha = clamp(in.edge.y - x, 0.0, 1.0) * in.edge.z * (1.0 - smoothstep(0.97, 1.0, along));
    if (alpha <= 0.002) {
        discard;
    }
    let t = normalize(in.tangent);
    let v = view_dir(in.world);
    let albedo = in.color;
    let grey = dot(albedo, vec3<f32>(0.2126, 0.7152, 0.0722));
    let sigma = absorption(mix(albedo, vec3<f32>(grey), 0.35));
    let rough = hair.shade.z;
    let tilt = hair.shade.w;
    var open = 1.0;
    if (light_set.casts.x > 0.5) {
        open = key_shadow(in.world, light_set.key.xyz, in.clip.xy, false, SOFT, 0.9);
    }
    var c = light(t, v, frame.key_dir.xyz, frame.key_col.rgb, in.built, albedo, sigma, rough, tilt) * open;
    c += light(t, v, frame.fill_dir.xyz, frame.fill_col.rgb, in.built, albedo, sigma, rough, tilt);
    c += light(t, v, frame.rim_dir.xyz, frame.rim_col.rgb, in.built, albedo, sigma, rough, tilt);
    let occ = mix(1.0, 0.3 + 0.7 * ambient(in.built), hair.shade.y);
    let root = 0.7 + 0.3 * smoothstep(0.0, 0.12, along);
    c += albedo * environment(vec3<f32>(0.0, 1.0, 0.0)) * frame.sky.w * 0.45 * occ;
    c = c * root * (0.75 + 0.25 * occ) * in.shade;
    alpha = min(alpha, 1.0);
    return vec4<f32>(present(tonemap(c)) * alpha, alpha);
}
