use crate::style::Studio;

const STEPS: usize = 48;

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The light a surface gathers from the studio's sky, horizon and floor, as three zonal harmonics round the up axis:
/// for a normal of height y it is `a + b y + c (1.5 y^2 - 0.5)`. The sky, horizon and floor are the shader's
/// `environment`, integrated here against the cosine lobe.
pub(crate) fn dome(studio: &Studio) -> [[f32; 3]; 3] {
    let (sky, horizon, ground) = (studio.sky.linear(), studio.horizon.linear(), studio.ground.linear());
    let mut out = [[0.0f32; 3]; 3];
    for k in 0..STEPS {
        let y = (k as f32 + 0.5) / STEPS as f32 * 2.0 - 1.0;
        let (low, high) = (smoothstep(-0.3, 0.0, y), smoothstep(0.0, 0.65, y));
        let band = [1.0, y, 1.5 * y * y - 0.5];
        for c in 0..3 {
            let below = ground[c] + (horizon[c] - ground[c]) * low;
            let seen = below + (sky[c] - below) * high;
            for (l, (gather, width)) in [(1.0, 0.5), (2.0 / 3.0, 1.5), (0.25, 2.5)].into_iter().enumerate() {
                out[l][c] += seen * band[l] * gather * width * 2.0 / STEPS as f32;
            }
        }
    }
    out
}
