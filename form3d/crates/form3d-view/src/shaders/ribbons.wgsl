struct RibbonOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) tangent: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) kind: vec2<f32>,
};

@vertex
fn vs_ribbon(@location(0) p_in: vec3<f32>, @location(1) t: vec3<f32>, @location(2) sw: vec2<f32>, @location(3) color: vec4<f32>) -> RibbonOut {
    var out: RibbonOut;
    let half_view = frame.viewport.xy * 0.5;
    var p = p_in;
    if (sw.y < 0.0) {
        let v = view_dir(p_in);
        var across = cross(t, v);
        if (length(across) < 1e-6) {
            across = cross(v, vec3<f32>(0.0, 1.0, 0.0));
        }
        if (length(across) < 1e-6) {
            across = vec3<f32>(1.0, 0.0, 0.0);
        }
        let ca = frame.view_proj * vec4<f32>(p_in, 1.0);
        let cb = frame.view_proj * vec4<f32>(p_in + normalize(across) * 0.001, 1.0);
        let px_per_mm = length(cb.xy / max(abs(cb.w), 1e-6) * half_view - ca.xy / max(abs(ca.w), 1e-6) * half_view);
        p = p_in + v * (0.001 * (-sw.y + 2.0) / max(px_per_mm, 1e-4));
    }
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
    var half_px = 0.0;
    if (sw.y > 0.0) {
        let v = view_dir(p);
        var side = cross(t, v);
        if (length(side) < 1e-6) {
            side = cross(t, vec3<f32>(0.0, 1.0, 0.0));
        }
        let cs = frame.view_proj * vec4<f32>(p + normalize(side) * sw.y, 1.0);
        half_px = length(cs.xy / max(abs(cs.w), 1e-6) * half_view - s0);
    } else {
        half_px = -sw.y * 0.5;
    }
    let drawn = max(half_px, 0.6);
    let offset = perp * drawn * sw.x / half_view;
    out.clip = vec4<f32>(c0.xy + offset * c0.w, c0.z, c0.w);
    out.world = p;
    out.tangent = t;
    out.color = color;
    out.kind = vec2<f32>(select(0.0, 1.0, sw.y < 0.0), clamp(half_px / 0.6, 0.5, 1.0));
    return out;
}

fn kajiya(t: vec3<f32>, v: vec3<f32>, l_in: vec3<f32>, radiance: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    let l = normalize(l_in);
    let tl = dot(t, l);
    let diffuse = sqrt(max(1.0 - tl * tl, 0.0));
    let h = normalize(l + v);
    let th = dot(t, h);
    let spec = pow(sqrt(max(1.0 - th * th, 0.0)), 64.0);
    let tint = mix(color, vec3<f32>(1.0), 0.4);
    return (color * (0.25 + 0.75 * diffuse) + tint * spec * 0.3) * radiance * 0.35;
}

@fragment
fn fs_ribbon(in: RibbonOut) -> @location(0) vec4<f32> {
    let coverage = in.kind.y;
    if (in.kind.x > 0.5) {
        return vec4<f32>(present(in.color.rgb), 1.0);
    }
    let t = normalize(in.tangent);
    let v = view_dir(in.world);
    var c = kajiya(t, v, frame.key_dir.xyz, frame.key_col.rgb, in.color.rgb);
    c += kajiya(t, v, frame.fill_dir.xyz, frame.fill_col.rgb, in.color.rgb);
    c += kajiya(t, v, frame.rim_dir.xyz, frame.rim_col.rgb, in.color.rgb);
    c += in.color.rgb * environment(vec3<f32>(0.0, 1.0, 0.0)) * frame.sky.w * 0.5;
    return vec4<f32>(present(tonemap(c)), coverage * in.color.a);
}
