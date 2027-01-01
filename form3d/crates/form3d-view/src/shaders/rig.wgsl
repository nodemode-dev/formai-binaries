struct Rig {
    vertices: u32,
    stride: u32,
    influences: u32,
    rows: u32,
    weights_at: u32,
    dual: u32,
    morphing: u32,
    across: u32,
};

@group(0) @binding(0) var<uniform> rig: Rig;
@group(0) @binding(1) var<storage, read> rest: array<u32>;
@group(0) @binding(2) var<storage, read> pose: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> positions: array<f32>;
@group(0) @binding(4) var<storage, read_write> normals: array<f32>;

fn rest3(at: u32) -> vec3<f32> {
    return vec3<f32>(bitcast<f32>(rest[at]), bitcast<f32>(rest[at + 1u]), bitcast<f32>(rest[at + 2u]));
}

fn turned(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

fn unit(v: vec3<f32>, other: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    if (l > 1e-12) {
        return v / l;
    }
    return other;
}

@compute @workgroup_size(64)
fn cs_rig(@builtin(global_invocation_id) id: vec3<u32>) {
    let v = id.y * rig.across + id.x;
    if (v >= rig.vertices) {
        return;
    }
    let at = v * rig.stride;
    var p = rest3(at);
    var n = rest3(at + 4u);
    if (rig.morphing != 0u) {
        let rest_n = n;
        let first = rest[at + 3u];
        let count = rest[at + 7u];
        for (var k = 0u; k < count; k = k + 1u) {
            let e = first + k * 7u;
            let target_at = rest[e];
            let w = pose[rig.weights_at + target_at / 4u][target_at % 4u];
            if (w != 0.0) {
                p = p + rest3(e + 1u) * w;
                n = n + rest3(e + 4u) * w;
            }
        }
        n = unit(n, rest_n);
    }
    let joints_at = at + 8u;
    let weights_from = joints_at + rig.influences / 2u;
    if (bitcast<f32>(rest[weights_from]) > 0.0) {
        var a = vec4<f32>(0.0);
        var b = vec4<f32>(0.0);
        var c = vec4<f32>(0.0);
        var pivot = vec4<f32>(0.0);
        for (var k = 0u; k < rig.influences; k = k + 1u) {
            var w = bitcast<f32>(rest[weights_from + k]);
            if (w <= 0.0) {
                break;
            }
            let joint = ((rest[joints_at + k / 2u] >> ((k % 2u) * 16u)) & 0xffffu) * rig.rows;
            let r = pose[joint];
            if (rig.dual != 0u) {
                if (k == 0u) {
                    pivot = r;
                }
                if (dot(pivot, r) < 0.0) {
                    w = -w;
                }
            } else {
                c = c + pose[joint + 2u] * w;
            }
            a = a + r * w;
            b = b + pose[joint + 1u] * w;
        }
        if (rig.dual != 0u) {
            let l = length(a);
            if (l > 1e-9) {
                let q = a / l;
                let d = b / l;
                let move_by = 2.0 * (q.w * d.xyz - d.w * q.xyz + cross(q.xyz, d.xyz));
                p = turned(q, p) + move_by;
                n = turned(q, n);
            }
        } else {
            let h = vec4<f32>(p, 1.0);
            p = vec3<f32>(dot(a, h), dot(b, h), dot(c, h));
            n = unit(vec3<f32>(dot(a.xyz, n), dot(b.xyz, n), dot(c.xyz, n)), n);
        }
    }
    let o = v * 3u;
    positions[o] = p.x;
    positions[o + 1u] = p.y;
    positions[o + 2u] = p.z;
    normals[o] = n.x;
    normals[o + 1u] = n.y;
    normals[o + 2u] = n.z;
}
