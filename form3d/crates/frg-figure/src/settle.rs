use glam::{Mat3, Quat, Vec3};

use crate::joints::by_names;
use crate::{Figure, Kind, Up};

const SIZES: [(f32, &str); 7] = [(1.0, "metres"), (0.01, "centimetres"), (0.001, "millimetres"), (0.0254, "inches"), (0.3048, "feet"), (0.1, "decimetres"), (10.0, "tens of metres")];

fn snap(v: Vec3) -> Option<Up> {
    let l = v.length();
    if !l.is_finite() || l < 1e-9 {
        return None;
    }
    let a = v.abs();
    let (value, pos, neg) = if a.x >= a.y && a.x >= a.z {
        (v.x, Up::X, Up::NegX)
    } else if a.y >= a.z {
        (v.y, Up::Y, Up::NegY)
    } else {
        (v.z, Up::Z, Up::NegZ)
    };
    (value.abs() > 0.75 * l).then_some(if value > 0.0 { pos } else { neg })
}

fn from_joints(figure: &Figure) -> Option<(Up, Up)> {
    let slots = by_names(figure);
    let world = figure.rest_world();
    let at = |n: &str| slots.get(n).and_then(|j| world.get(j)).map(|m| m.w_axis.truncate());
    let top = at("head").or(at("neck")).or(at("upperChest")).or(at("chest"))?;
    let up = snap(top - at("hips")?)?;
    let u = Vec3::from(up.vector());
    let mut left = Vec3::ZERO;
    for n in ["UpperArm", "UpperLeg", "Hand", "Foot", "Shoulder"] {
        if let (Some(a), Some(b)) = (at(&format!("left{n}")), at(&format!("right{n}"))) {
            left += (a - b).normalize_or_zero();
        }
    }
    let mut toes = Vec3::ZERO;
    for side in ["left", "right"] {
        if let (Some(f), Some(t)) = (at(&format!("{side}Foot")), at(&format!("{side}Toes"))) {
            toes += (t - f - u * (t - f).dot(u)).normalize_or_zero();
        }
    }
    let by_sides = snap(left.cross(u));
    let by_toes = if toes.length() > 1.2 { snap(toes) } else { None };
    Some((up, by_toes.or(by_sides)?))
}

fn sample(figure: &Figure) -> Vec<Vec3> {
    let total: usize = figure.meshes.iter().map(|m| m.positions.len()).sum();
    let step = (total / 80_000).max(1);
    figure.meshes.iter().flat_map(|m| &m.positions).step_by(step).map(|p| Vec3::from(*p)).collect()
}

fn extent(points: &[Vec3], axis: Vec3) -> (f32, f32) {
    points.iter().map(|p| p.dot(axis)).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
}

struct Stand {
    score: f32,
    width: Vec3,
}

fn standing(points: &[Vec3], up: Up) -> Option<Stand> {
    let u = Vec3::from(up.vector());
    let (lo, hi) = extent(points, u);
    let tall = hi - lo;
    if tall <= 1e-9 {
        return None;
    }
    let sides: Vec<Vec3> = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().filter(|a| a.dot(u).abs() < 0.5).collect();
    let mut best: Option<Stand> = None;
    for (k, side) in sides.iter().enumerate() {
        let deep = sides[1 - k];
        let (a, b) = extent(points, *side);
        let middle = (a + b) * 0.5;
        let (c, d) = extent(points, deep);
        if d - c > 0.75 * tall || b - a < 0.2 * tall || b - a > 1.25 * tall {
            continue;
        }
        let band = |from: f32, to: f32| points.iter().filter(move |p| (from..to).contains(&((p.dot(u) - lo) / tall))).map(|p| p.dot(*side) - middle);
        let (mut legs, mut apart) = (0usize, 0usize);
        for x in band(0.06, 0.3) {
            legs += 1;
            apart += usize::from(x.abs() > 0.012 * tall);
        }
        let (mut crown, mut centred) = (0usize, 0usize);
        for x in band(0.9, 1.01) {
            crown += 1;
            centred += usize::from(x.abs() < 0.11 * tall);
        }
        let left = band(0.06, 0.3).filter(|x| *x > 0.0).count();
        if legs < 8 || crown < 4 {
            continue;
        }
        let balance = 1.0 - (left as f32 / legs as f32 - 0.5).abs() * 2.0;
        let score = (apart as f32 / legs as f32) * (centred as f32 / crown as f32) * balance;
        if best.as_ref().is_none_or(|s| score > s.score) {
            best = Some(Stand { score, width: *side });
        }
    }
    best
}

fn toes(points: &[Vec3], up: Up, width: Vec3) -> Option<Up> {
    let u = Vec3::from(up.vector());
    let (lo, hi) = extent(points, u);
    let tall = hi - lo;
    let deep = u.cross(width).abs();
    let mean = |from: f32, to: f32| {
        let list: Vec<f32> = points.iter().filter(|p| (from..to).contains(&((p.dot(u) - lo) / tall))).map(|p| p.dot(deep)).collect();
        let (a, b) = list.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
        (list.len() > 6).then_some((a + b) * 0.5)
    };
    let step = mean(-0.01, 0.025)? - mean(0.07, 0.11)?;
    (step.abs() > 0.012 * tall).then(|| snap(deep * step)).flatten()
}

fn from_shape(figure: &Figure, kind: Kind) -> (Up, Option<Up>, bool) {
    let points = sample(figure);
    let plain = standing(&points, Up::Y);
    let mut best = (Up::Y, plain.as_ref().map_or(0.0, |s| s.score + 0.15), plain);
    for up in [Up::Z, Up::X, Up::NegY, Up::NegZ, Up::NegX] {
        if let Some(s) = standing(&points, up) {
            let good = s.score > 0.7 && s.score > best.1;
            if good {
                best = (up, s.score, Some(s));
            }
        }
    }
    let Some(stand) = best.2.filter(|s| s.score > 0.55) else {
        let (x, y, z) = (extent(&points, Vec3::X), extent(&points, Vec3::Y), extent(&points, Vec3::Z));
        let (x, y, z) = (x.1 - x.0, y.1 - y.0, z.1 - z.0);
        let lying = kind == Kind::Obj && z > 1.6 * y && z > 1.1 * x;
        return (if lying { Up::Z } else { Up::Y }, None, false);
    };
    let front = toes(&points, best.0, stand.width);
    (best.0, front, true)
}

fn square(up: Up, facing: Up) -> Option<Quat> {
    let (u, f) = (Vec3::from(up.vector()), Vec3::from(facing.vector()));
    if u.dot(f).abs() > 0.5 {
        return None;
    }
    Some(Quat::from_mat3(&Mat3::from_cols(u.cross(f), u, f).transpose()).normalize())
}

fn default_front(up: Up) -> Up {
    match up {
        Up::Z => Up::NegY,
        Up::NegZ => Up::Y,
        _ => Up::Z,
    }
}

pub(crate) fn settle(figure: &mut Figure, kind: Kind) {
    let named = if figure.joints.is_empty() { None } else { from_joints(figure) };
    let (up, facing, person) = match named {
        Some((u, f)) => (u, Some(f), true),
        None => from_shape(figure, kind),
    };
    let front = facing.filter(|f| square(up, *f).is_some()).unwrap_or(default_front(up));
    if let Some(q) = square(up, front) {
        figure.turn_and_scale(q.to_array(), 1.0);
    }
    (figure.up, figure.facing) = (up, front);
    if up != Up::Y {
        figure.note(format!("The model was lying down ({} was up). It was stood up.", up.label()));
    }
    if facing.is_some() && front != default_front(up) {
        figure.note(format!("The model faced {}. It was turned to the front.", front.label()));
    }
    size(figure, person);
}

fn size(figure: &mut Figure, person: bool) {
    let tall = if figure.joints.is_empty() || named_height(figure).is_none() { figure.height() } else { named_height(figure).unwrap_or(1.7) };
    if !tall.is_finite() || tall <= 0.0 {
        return;
    }
    let fits = |h: f32| if person { (0.9..2.6).contains(&h) } else { (0.02..4.0).contains(&h) };
    if fits(tall) || (person && (0.3..3.2).contains(&tall)) {
        return;
    }
    match SIZES.iter().find(|s| fits(tall * s.0)) {
        Some((k, unit)) => {
            figure.turn_and_scale([0.0, 0.0, 0.0, 1.0], *k);
            figure.note(format!("The model was made in {unit}. It was changed to metres."));
        }
        None => {
            figure.turn_and_scale([0.0, 0.0, 0.0, 1.0], 1.7 / tall);
            figure.note("The model's size made no sense, so it was set to 1.70 m tall. Change the height if that is wrong.");
        }
    }
}

fn named_height(figure: &Figure) -> Option<f32> {
    let slots = by_names(figure);
    let world = figure.rest_world();
    let y = |n: &str| slots.get(n).and_then(|j| world.get(j)).map(|m| m.w_axis.y);
    let foot = y("leftFoot").or(y("rightFoot"))?;
    Some((y("head")? - foot) / 0.83)
}
