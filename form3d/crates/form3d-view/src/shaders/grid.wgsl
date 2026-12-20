struct GridOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_grid(@builtin(vertex_index) i: u32) -> GridOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let c = corners[i];
    let extent = frame.grid_major.w;
    let world = vec3<f32>(frame.grid.x + c.x * extent, 0.0, frame.grid.y + c.y * extent);
    var out: GridOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    return out;
}

fn lines(coord: vec2<f32>, width: f32) -> f32 {
    let d = max(fwidth(coord), vec2<f32>(1e-6));
    let g = abs(fract(coord - 0.5) - 0.5) / d;
    let k = 1.0 - min(min(g.x, g.y) / width, 1.0);
    let crowd = smoothstep(0.25, 0.6, max(d.x, d.y));
    return k * (1.0 - crowd);
}

fn axis(coord: f32, width: f32) -> f32 {
    let d = max(fwidth(coord), 1e-6);
    return 1.0 - min(abs(coord) / (d * width), 1.0);
}

@fragment
fn fs_grid(in: GridOut) -> @location(0) vec4<f32> {
    let p = in.world.xz;
    let spacing = max(frame.grid_minor.w, 1e-4);
    let every = max(frame.grid.w, 1.0);
    let minor = lines(p / spacing, 1.0) * 0.55;
    let major = lines(p / (spacing * every), 1.25);
    let ax = axis(p.y, 1.5);
    let az = axis(p.x, 1.5);
    var color = frame.grid_minor.rgb;
    var alpha = minor;
    color = mix(color, frame.grid_major.rgb, major);
    alpha = max(alpha, major);
    color = mix(color, frame.axis_x.rgb, ax);
    alpha = max(alpha, ax);
    color = mix(color, frame.axis_z.rgb, az);
    alpha = max(alpha, az);
    let reach = frame.grid_major.w;
    let far = 1.0 - smoothstep(reach * 0.3, reach, distance(p, frame.eye.xz));
    let to_eye = view_dir(in.world);
    let graze = smoothstep(0.0, 0.12, abs(to_eye.y));
    alpha = alpha * far * graze * frame.grid.z;
    return vec4<f32>(present(color) * alpha, alpha);
}
