const CAST: f32 = 0.5;
const TOUCH: f32 = 1.0;

struct GroundOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) across: vec2<f32>,
};

@vertex
fn vs_ground(@builtin(vertex_index) i: u32) -> GroundOut {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let reach = light_set.dome[0].w;
    let world = vec3<f32>(light_set.contact.x + corner.x * reach, light_set.near.y - 0.002, light_set.contact.y + corner.y * reach);
    var out: GroundOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.across = corner;
    return out;
}

@fragment
fn fs_ground(in: GroundOut) -> @location(0) vec4<f32> {
    let fade = 1.0 - smoothstep(0.55, 1.0, length(in.across));
    let turn = speckle(in.clip.xy) * 6.2831853;
    let half = light_set.contact.z;
    let soft = light_set.contact.w * 0.3;
    var touch = 0.0;
    for (var i = 0; i < 12; i = i + 1) {
        let q = (in.world.xz + spiral(i, 12, turn) * soft - light_set.contact.xy) / half;
        if (max(abs(q.x), abs(q.y)) < 1.0) {
            let near = textureSampleLevel(contact_map, contact_sampler, q * vec2<f32>(0.5, -0.5) + 0.5, 0.0).r;
            touch += near * near / 12.0;
        }
    }
    let lit = key_shadow(in.world, vec3<f32>(0.0, 1.0, 0.0), in.clip.xy, light_set.casts.w > 0.5, SOFT_FLOOR, 0.6);
    let high = smoothstep(0.02, 0.3, light_set.key.y);
    let dark = 1.0 - (1.0 - (1.0 - lit) * CAST * high) * (1.0 - touch * TOUCH);
    return vec4<f32>(0.0, 0.0, 0.0, dark * fade);
}
