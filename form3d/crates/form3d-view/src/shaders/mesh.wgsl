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

fn eye_uv(d: vec3<f32>) -> vec2<f32> {
    let theta = acos(clamp(d.z, -1.0, 1.0));
    let xy = d.xy;
    let len = length(xy);
    if (len < 1e-6) {
        return vec2<f32>(0.5, 0.5);
    }
    return vec2<f32>(0.5, 0.5) + vec2<f32>(xy.x, -xy.y) / len * min(theta / PI, 0.5);
}

@fragment
fn fs_mesh(in: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let curvature = length(fwidth(in.normal)) / max(length(fwidth(in.world)), 1e-7) * 0.001;
    let mode = object.pick.y;
    let v = view_dir(in.world);
    var base = object.base.rgb * in.color.rgb;
    let check = object.surface.w;
    if (check > 0.0) {
        base = base * mix(1.0, mix(0.35, 1.0, checker(in.uv)), check);
    }
    let metallic = clamp(object.base.w, 0.0, 1.0);
    var roughness = clamp(object.surface.x, 0.045, 1.0);
    var reflectance = object.surface.y;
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
    let a = roughness * roughness;
    let a2 = a * a;
    let f0 = mix(vec3<f32>(0.16 * reflectance * reflectance), base, metallic);
    let diffuse = base * (1.0 - metallic);
    var color = vec3<f32>(0.0);
    let nv = max(dot(n, v), 1e-4);
    if (mode == 3u) {
        let t = dot(n, normalize(frame.key_dir.xyz)) * 0.5 + 0.5;
        let bands = max(object.look0.x, 1.0);
        let q = clamp(floor(t * bands) / max(bands - 1.0, 1.0), 0.0, 1.0);
        var toon = mix(object.look1.rgb * base, base, q);
        toon += base * object.look0.y * smoothstep(0.62, 0.78, 1.0 - nv);
        var shown_t = clamp(toon, vec3<f32>(0.0), vec3<f32>(1.0));
        let lit_t = object.highlight.w;
        if (lit_t > 0.0) {
            shown_t = mix(shown_t, object.highlight.rgb, clamp(lit_t * 0.3, 0.0, 1.0));
        }
        return vec4<f32>(present(shown_t), 1.0);
    }
    if (mode == 1u) {
        let ior = object.look0.x;
        let f0s = pow((ior - 1.0) / (ior + 1.0), 2.0);
        let ab = object.look0.y * object.look0.y;
        let wet = in.params.y;
        let ao = mix(object.look0.z, 0.08, wet) * mix(object.look0.z, 0.08, wet);
        let oil = clamp(object.look0.w + in.params.x + wet, 0.0, 1.0) * 0.5;
        color = skin_light(n, v, frame.key_dir.xyz, frame.key_col.rgb, base, curvature, f0s, ab * ab, ao * ao, oil);
        color += skin_light(n, v, frame.fill_dir.xyz, frame.fill_col.rgb, base, curvature, f0s, ab * ab, ao * ao, oil);
        color += skin_light(n, v, frame.rim_dir.xyz, frame.rim_col.rgb, base, curvature, f0s, ab * ab, ao * ao, oil);
        color += base * in.params.z * 0.25 * pow(1.0 - nv, 4.0) * frame.key_col.rgb;
        let r = reflect(-v, n);
        let rs = object.look0.y;
        color += (base * environment(n) + mix(environment(r), environment(n), rs * rs) * env_brdf(vec3<f32>(f0s), rs, nv)) * frame.sky.w;
    } else {
        color = direct(n, v, frame.key_dir.xyz, frame.key_col.rgb, diffuse, f0, a2);
        color += direct(n, v, frame.fill_dir.xyz, frame.fill_col.rgb, diffuse, f0, a2);
        color += direct(n, v, frame.rim_dir.xyz, frame.rim_col.rgb, diffuse, f0, a2);
        if (mode == 2u) {
            let sa = 0.04 * 0.04;
            color += direct(spec_n, v, frame.key_dir.xyz, frame.key_col.rgb, vec3<f32>(0.0), vec3<f32>(0.025), sa * sa);
        }
        let irradiance = environment(n);
        let r = reflect(-v, spec_n);
        let prefiltered = mix(environment(r), irradiance, a);
        color += (diffuse * irradiance + prefiltered * env_brdf(f0, roughness, nv)) * frame.sky.w;
    }
    color += object.emissive.rgb;
    var shown = tonemap(color);
    let lit = object.highlight.w;
    if (lit > 0.0) {
        let rim = pow(1.0 - nv, 3.0);
        shown = mix(shown, object.highlight.rgb, clamp(lit * (0.1 + 0.55 * rim), 0.0, 1.0));
    }
    return vec4<f32>(present(shown), 1.0);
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
    let d = in.world - frame.eye.xyz;
    let distance = select(length(d), dot(d, frame.forward.xyz), frame.viewport.z > 0.5);
    return vec2<u32>(object.pick.x, bitcast<u32>(distance));
}
