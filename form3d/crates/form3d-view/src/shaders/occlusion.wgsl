@group(1) @binding(0) var source: texture_2d<f32>;

const SAMPLES: i32 = 12;
const TURNS: f32 = 5.0;
const LEAST: f32 = 0.12;
const STRENGTH: f32 = 2.4;

@vertex
fn vs_screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn depth_of(s: vec4<f32>) -> f32 {
    return (s.z + s.w) * frame.area.w;
}

fn place(pixel: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = (pixel / light_set.near.zw * 2.0 - 1.0) * vec2<f32>(1.0, -1.0);
    let far = select(depth, 1.0, frame.viewport.z > 0.5);
    return vec3<f32>(ndc * vec2<f32>(light_set.right.w, light_set.up.w) * far, -depth);
}

@fragment
fn fs_occlusion(@builtin(position) at: vec4<f32>) -> @location(0) vec2<f32> {
    let pixel = vec2<i32>(at.xy);
    let size = vec2<i32>(light_set.near.zw);
    let here = textureLoad(source, pixel, 0);
    let depth = depth_of(here);
    if (depth <= 0.0) {
        return vec2<f32>(1.0, 60000.0);
    }
    let world_n = unfold(here.xy);
    let n = vec3<f32>(dot(world_n, light_set.right.xyz), dot(world_n, light_set.up.xyz), -dot(world_n, frame.forward.xyz));
    let p = place(at.xy, depth);
    let reach = light_set.near.x;
    let far = select(depth, 1.0, frame.viewport.z > 0.5);
    let reach_px = min(reach / (light_set.up.w * far) * light_set.near.w * 0.5, 160.0);
    if (reach_px < 1.0) {
        return vec2<f32>(1.0, depth);
    }
    let cell = (pixel.x & 3) + (pixel.y & 3) * 4;
    let phase = f32((cell * 7) & 15) / 16.0;
    var closed = 0.0;
    for (var i = 0; i < SAMPLES; i = i + 1) {
        let t = (f32(i) + 0.3 + phase * 0.7) / f32(SAMPLES);
        let a = (t * TURNS + phase) * 6.2831853;
        let q = at.xy + vec2<f32>(cos(a), sin(a)) * max(t * reach_px, 1.0);
        let k = vec2<i32>(q);
        if (any(k < vec2<i32>(0)) || any(k >= size)) {
            continue;
        }
        let d = depth_of(textureLoad(source, k, 0));
        if (d <= 0.0) {
            continue;
        }
        let v = place(vec2<f32>(k) + 0.5, d) - p;
        let far2 = dot(v, v);
        let over = dot(v, n) * inverseSqrt(far2 + 1e-9);
        closed += max(over - LEAST, 0.0) * max(1.0 - far2 / (reach * reach), 0.0);
    }
    return vec2<f32>(max(1.0 - closed * STRENGTH / f32(SAMPLES), 0.0), depth);
}

@fragment
fn fs_smooth(@builtin(position) at: vec4<f32>) -> @location(0) vec2<f32> {
    let pixel = vec2<i32>(at.xy);
    let most = vec2<i32>(textureDimensions(source)) - 1;
    let here = textureLoad(source, pixel, 0).rg;
    var sum = 0.0;
    var total = 1e-5;
    for (var y = -2; y < 2; y = y + 1) {
        for (var x = -2; x < 2; x = x + 1) {
            let s = textureLoad(source, clamp(pixel + vec2<i32>(x, y), vec2<i32>(0), most), 0).rg;
            let w = max(1.0 - abs(s.g - here.g) / (0.02 * here.g + 1e-5), 0.0);
            sum += s.r * w;
            total += w;
        }
    }
    return vec2<f32>(select(here.r, sum / total, total > 0.5), here.g);
}
