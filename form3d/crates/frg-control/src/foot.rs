use glam::{Mat4, Quat, Vec3};

pub struct Geom {
    pub heel: Vec3,
    pub ball: Vec3,
    pub toe: Vec3,
    pub fwd: Vec3,
    pub side: Vec3,
    pub floor: f32,
}

pub struct Roll {
    pub roll: f32,
    pub brk: f32,
    pub bank: f32,
    pub heel_twist: f32,
    pub toe_twist: f32,
}

pub fn geom(ankle: Vec3, ball: Option<Vec3>, tip: Option<Vec3>, forward: Vec3) -> Geom {
    let mut fwd = ball.map(|b| Vec3::new(b.x - ankle.x, 0.0, b.z - ankle.z)).unwrap_or(Vec3::ZERO);
    if fwd.length() < 1e-4 {
        fwd = tip.map(|t| Vec3::new(t.x - ankle.x, 0.0, t.z - ankle.z)).unwrap_or(Vec3::ZERO);
    }
    if fwd.length() < 1e-4 {
        fwd = Vec3::new(forward.x, 0.0, forward.z);
    }
    let fwd = fwd.try_normalize().unwrap_or(Vec3::Z);
    let floor = [Some(ankle.y), ball.map(|b| b.y), tip.map(|t| t.y)].into_iter().flatten().fold(f32::INFINITY, f32::min);
    let ball_h = ball.map(|b| (b - ankle).dot(fwd)).unwrap_or(0.12).max(0.02);
    let ball_p = ball.map(|b| Vec3::new(b.x, floor, b.z)).unwrap_or(Vec3::new(ankle.x, floor, ankle.z) + fwd * ball_h);
    let toe_p = tip.map(|t| Vec3::new(t.x, floor, t.z)).unwrap_or(ball_p + fwd * ball_h * 0.5);
    let toe_len = (toe_p - Vec3::new(ankle.x, floor, ankle.z)).dot(fwd).max(ball_h);
    let heel = Vec3::new(ankle.x, floor, ankle.z) - fwd * 0.25 * toe_len;
    let side = Vec3::Y.cross(fwd).normalize_or_zero();
    Geom { heel, ball: ball_p, toe: toe_p, fwd, side, floor }
}

pub fn pivot(point: Vec3, axis: Vec3, deg: f32) -> Mat4 {
    if deg == 0.0 || axis == Vec3::ZERO {
        return Mat4::IDENTITY;
    }
    Mat4::from_translation(point) * Mat4::from_quat(Quat::from_axis_angle(axis, deg.to_radians())) * Mat4::from_translation(-point)
}

pub fn matrices(g: &Geom, r: &Roll) -> (Mat4, Mat4) {
    let heel = if r.roll < 0.0 { r.roll } else { 0.0 };
    let ball = r.roll.max(0.0).min(r.brk);
    let toe = (r.roll - r.brk).max(0.0);
    let outer = pivot(g.toe, Vec3::Y, r.toe_twist) * pivot(g.heel, Vec3::Y, r.heel_twist) * pivot(g.ball, g.fwd, r.bank);
    let chain = outer * pivot(g.toe, g.side, toe) * pivot(g.heel, g.side, heel);
    (chain * pivot(g.ball, g.side, ball), chain)
}
