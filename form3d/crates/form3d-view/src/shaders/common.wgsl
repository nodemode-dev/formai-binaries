struct Frame {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    forward: vec4<f32>,
    viewport: vec4<f32>,
    key_dir: vec4<f32>,
    key_col: vec4<f32>,
    fill_dir: vec4<f32>,
    fill_col: vec4<f32>,
    rim_dir: vec4<f32>,
    rim_col: vec4<f32>,
    sky: vec4<f32>,
    horizon: vec4<f32>,
    ground: vec4<f32>,
    grid_minor: vec4<f32>,
    grid_major: vec4<f32>,
    axis_x: vec4<f32>,
    axis_z: vec4<f32>,
    grid: vec4<f32>,
    area: vec4<f32>,
    lights: array<vec4<f32>, 16>,
    flags: array<vec4<f32>, 12>,
};

@group(0) @binding(0) var<uniform> frame: Frame;

fn encode_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn present(c: vec3<f32>) -> vec3<f32> {
    if (frame.viewport.w > 0.5) {
        return encode_srgb(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)));
    }
    return c;
}

fn tonemap(c: vec3<f32>) -> vec3<f32> {
    let x = max(c * frame.horizon.w, vec3<f32>(0.0));
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn environment(d: vec3<f32>) -> vec3<f32> {
    let below = mix(frame.ground.rgb, frame.horizon.rgb, smoothstep(-0.3, 0.0, d.y));
    return mix(below, frame.sky.rgb, smoothstep(0.0, 0.65, d.y));
}

fn view_dir(world: vec3<f32>) -> vec3<f32> {
    if (frame.viewport.z > 0.5) {
        return -frame.forward.xyz;
    }
    return normalize(frame.eye.xyz - world);
}
