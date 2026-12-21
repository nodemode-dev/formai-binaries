struct Object {
    model: mat4x4<f32>,
    normal: mat4x4<f32>,
    base: vec4<f32>,
    surface: vec4<f32>,
    emissive: vec4<f32>,
    highlight: vec4<f32>,
    pick: vec4<u32>,
};

@group(1) @binding(0) var<uniform> object: Object;

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_mesh(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) color: vec4<f32>) -> MeshOut {
    var out: MeshOut;
    let w = object.model * vec4<f32>(p, 1.0);
    out.clip = frame.view_proj * w;
    out.world = w.xyz;
    out.normal = (object.normal * vec4<f32>(n, 0.0)).xyz;
    out.uv = uv;
    out.color = color;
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

@fragment
fn fs_mesh(in: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let v = view_dir(in.world);
    var base = object.base.rgb * in.color.rgb;
    let check = object.surface.w;
    if (check > 0.0) {
        base = base * mix(1.0, mix(0.35, 1.0, checker(in.uv)), check);
    }
    let metallic = clamp(object.base.w, 0.0, 1.0);
    let roughness = clamp(object.surface.x, 0.045, 1.0);
    let a = roughness * roughness;
    let a2 = a * a;
    let reflectance = object.surface.y;
    let f0 = mix(vec3<f32>(0.16 * reflectance * reflectance), base, metallic);
    let diffuse = base * (1.0 - metallic);
    var color = direct(n, v, frame.key_dir.xyz, frame.key_col.rgb, diffuse, f0, a2);
    color += direct(n, v, frame.fill_dir.xyz, frame.fill_col.rgb, diffuse, f0, a2);
    color += direct(n, v, frame.rim_dir.xyz, frame.rim_col.rgb, diffuse, f0, a2);
    let nv = max(dot(n, v), 1e-4);
    let irradiance = environment(n);
    let r = reflect(-v, n);
    let prefiltered = mix(environment(r), irradiance, a);
    color += (diffuse * irradiance + prefiltered * env_brdf(f0, roughness, nv)) * frame.sky.w;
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
