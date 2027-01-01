@group(0) @binding(0) var larger: texture_2d<f32>;

@vertex
fn vs_mip(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_mip(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let most = vec2<i32>(textureDimensions(larger)) - 1;
    let first = vec2<i32>(at.xy) * 2;
    var plain = vec4<f32>(0.0);
    var seen = vec3<f32>(0.0);
    for (var i = 0; i < 4; i = i + 1) {
        let c = textureLoad(larger, min(first + vec2<i32>(i & 1, i >> 1u), most), 0);
        plain += c * 0.25;
        seen += c.rgb * c.a * 0.25;
    }
    return vec4<f32>(select(plain.rgb, seen / max(plain.a, 1e-4), plain.a > 1e-3), plain.a);
}
