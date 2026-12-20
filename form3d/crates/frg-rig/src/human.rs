use frg_core::Template;
use glam::Vec3;

use crate::cloud::{bbox, Cloud};

type Found = Vec<(String, [f32; 3], f32)>;

fn slab(c: &Cloud, y0: f32, y1: f32, keep: impl Fn(&Vec3) -> bool) -> Option<(Vec3, Vec3)> {
    bbox(c.range(y0, y1).iter().filter(|p| keep(p)))
}

fn centre(b: (Vec3, Vec3)) -> Vec3 {
    (b.0 + b.1) * 0.5
}

fn crotch(c: &Cloud) -> (f32, bool) {
    let h = c.h;
    let step = h / 360.0;
    let thr = 0.008 * h;
    let closed = |y: f32| c.range(y, y + step * 1.5).iter().any(|p| p.x.abs() < thr);
    let mut y = 0.28 * h;
    while y < 0.62 * h {
        if closed(y) && closed(y + 2.0 * step) && closed(y + 4.0 * step) && closed(y + 6.0 * step) {
            return (y, y > 0.31 * h);
        }
        y += step;
    }
    (0.47 * h, false)
}

struct Arm {
    sh: Vec3,
    el: Vec3,
    wr: Vec3,
    tip: Vec3,
    thumb: Vec3,
    ok: bool,
    weak: bool,
}

fn line_fit(pts: &[(f32, f32, f32)]) -> (f32, f32, f32, f32) {
    let n = pts.len() as f32;
    let mx = pts.iter().map(|p| p.0).sum::<f32>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f32>() / n;
    let mz = pts.iter().map(|p| p.2).sum::<f32>() / n;
    let sxx: f32 = pts.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    if sxx < 1e-9 {
        return (my, 0.0, mz, 0.0);
    }
    let by = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f32>() / sxx;
    let bz = pts.iter().map(|p| (p.0 - mx) * (p.2 - mz)).sum::<f32>() / sxx;
    (my - by * mx, by, mz - bz * mx, bz)
}

fn arm(c: &Cloud, sx: f32, crotch_y: f32) -> Arm {
    let h = c.h;
    let dy = h / 360.0;
    let low = crotch_y + 0.1 * h;
    let lat = |p: &Vec3| p.x * sx;
    let widths: Vec<f32> = (0..20)
        .filter_map(|i| {
            let y = crotch_y + (0.12 + 0.0075 * i as f32) * h;
            let mut v: Vec<f32> = c.range(y, y + dy).iter().map(lat).filter(|l| *l > -0.01 * h).collect();
            v.sort_by(|a, b| a.total_cmp(b));
            let mut edge = *v.first()?;
            for l in v {
                if l - edge > 0.025 * h {
                    break;
                }
                edge = l;
            }
            Some(edge)
        })
        .collect();
    let hwt = widths.iter().copied().fold(f32::INFINITY, f32::min).clamp(0.05 * h, 0.2 * h);
    let t0 = 1.55 * hwt;
    let tip_p = c.range(crotch_y, h).iter().copied().fold(Vec3::new(-sx * 1.0e9, 0.0, 0.0), |a, p| if lat(&p) > lat(&a) { p } else { a });
    let best = lat(&tip_p);
    let fallback = || {
        let y = 0.815 * h;
        Arm { sh: Vec3::new(0.105 * h, y, 0.0), el: Vec3::new(0.13 * h, y - 0.12 * h, 0.0), wr: Vec3::new(0.15 * h, y - 0.24 * h, 0.0), tip: Vec3::new(0.16 * h, y - 0.33 * h, 0.0), thumb: Vec3::new(0.17 * h, y - 0.3 * h, 0.03 * h), ok: false, weak: true }
    };
    if best < t0 + 0.14 * h {
        return fallback();
    }
    let mut centres = Vec::new();
    let mut x = t0 + 0.02 * h;
    let mut armpit = None;
    while x < best - 0.2 * h {
        if let Some(b) = slab_lat(c, sx, x, x + 0.02 * h, low) {
            if armpit.is_none() {
                armpit = Some(b.0.y);
            }
            let m = centre(b);
            centres.push((x + 0.01 * h, m.y, m.z));
        }
        x += 0.02 * h;
    }
    let weak = centres.len() < 3;
    let (ya, by, za, bz) = if weak {
        let (sx0, sy0) = (1.2 * hwt, 0.815 * h);
        let run = (best - sx0).max(1e-4);
        let by = (tip_p.y - sy0) / run;
        let z0 = slab(c, sy0, sy0 + dy, |p| p.x.abs() < 1.1 * hwt).map_or(tip_p.z, |b| centre(b).z);
        let bz = (tip_p.z - z0) / run;
        (sy0 - by * sx0, by, z0 - bz * sx0, bz)
    } else {
        line_fit(&centres)
    };
    let at = |lx: f32| Vec3::new(lx, ya + by * lx, za + bz * lx);
    let d = Vec3::new(1.0, by, bz).normalize();
    let tip_l = at(best - 0.004 * h);
    let hl = 0.106 * h;
    let wr = tip_l - d * hl;
    let armpit_y = armpit.unwrap_or(ya);
    let hwa = slab(c, armpit_y - 0.035 * h, armpit_y - 0.015 * h, |p| lat(p) > 0.0).map(|b| if sx > 0.0 { b.1.x } else { -b.0.x }).unwrap_or(hwt);
    let x_sh = if weak { 1.2 * hwt } else { 0.5 * hwa + 0.5 * (tip_l.x - 0.416 * h * d.x) };
    let sh = at(x_sh);
    let el = (sh + wr) * 0.5;
    let mut thumb = at(wr.x + 0.5 * hl);
    let mut far = 0.0;
    for p in c.range(low, h) {
        let l = lat(p);
        if l < wr.x + 0.15 * hl || l > tip_l.x - 0.12 * hl {
            continue;
        }
        let on = at(l);
        let dist = Vec3::new(0.0, p.y - on.y, p.z - on.z).length();
        if dist > far {
            far = dist;
            thumb = on + (Vec3::new(l, p.y, p.z) - on) * 0.85;
        }
    }
    Arm { sh, el, wr, tip: tip_l, thumb, ok: true, weak }
}

fn slab_lat(c: &Cloud, sx: f32, a: f32, b: f32, low: f32) -> Option<(Vec3, Vec3)> {
    let b = bbox(c.range(low, c.h).iter().filter(|p| p.x * sx >= a && p.x * sx < b))?;
    Some(b)
}

struct Leg {
    hip: Vec3,
    knee: Vec3,
    ankle: Vec3,
    toe: Vec3,
    ok: bool,
}

fn leg(c: &Cloud, sx: f32, crotch_y: f32, hip_z: f32) -> Leg {
    let h = c.h;
    let dy = h / 360.0;
    let side = |p: &Vec3| p.x * sx > 0.008 * h;
    let Some(col) = slab(c, 0.1 * h, 0.4 * h, side) else {
        return Leg { hip: Vec3::new(0.05 * h, 0.53 * h, 0.0), knee: Vec3::new(0.05 * h, 0.29 * h, 0.0), ankle: Vec3::new(0.05 * h, 0.05 * h, 0.0), toe: Vec3::new(0.05 * h, 0.0, 0.1 * h), ok: false };
    };
    let x_leg = centre(col).x * sx;
    let ankle_band = slab(c, 0.1 * h, 0.14 * h, side).unwrap_or(col);
    let shin_front = ankle_band.1.z;
    let mut y_in = 0.1 * h;
    let mut y = 0.012 * h;
    while y < 0.15 * h {
        if slab(c, y, y + dy, side).is_some_and(|b| b.1.z <= shin_front + 0.007 * h) {
            y_in = y;
            break;
        }
        y += dy;
    }
    let ankle_y = (y_in - 0.006 * h).clamp(0.03 * h, 0.07 * h);
    let front = slab(c, 0.0, 0.03 * h, side).map(|b| b.1.z).unwrap_or(0.1 * h);
    let heel = slab(c, 0.01 * h, 0.05 * h, side).map(|b| b.0.z).unwrap_or(-0.05 * h);
    let toe_z = heel + 0.64 * (front - heel);
    let hip_y = crotch_y + 0.066 * h;
    let knee_y = (hip_y + ankle_y) * 0.5;
    let knee_z = slab(c, knee_y, knee_y + dy, side).map(|b| centre(b).z).unwrap_or(0.0);
    Leg {
        hip: Vec3::new(x_leg, hip_y, hip_z),
        knee: Vec3::new(x_leg, knee_y, knee_z),
        ankle: Vec3::new(x_leg, ankle_y, centre(ankle_band).z),
        toe: Vec3::new(x_leg, 0.006 * h, toe_z),
        ok: true,
    }
}

pub fn guess(c: &Cloud, t: &Template) -> Found {
    let h = c.h;
    let dy = h / 360.0;
    let (crotch_y, crotch_ok) = crotch(c);
    let torso = |y0: f32, y1: f32, w: f32| slab(c, y0, y1, |p| p.x.abs() < w).map(centre);
    let pelvis_y = crotch_y + 0.104 * h;
    let pelvis_z = torso(pelvis_y, pelvis_y + dy, 0.25 * h).map_or(0.0, |m| m.z);
    let pelvis = Vec3::new(0.0, pelvis_y, pelvis_z);
    let arms = [arm(c, 1.0, crotch_y), arm(c, -1.0, crotch_y)];
    let legs = [leg(c, 1.0, crotch_y, pelvis_z), leg(c, -1.0, crotch_y, pelvis_z)];
    let arms_ok = arms[0].ok && arms[1].ok;
    let sy = (arms[0].sh.y + arms[1].sh.y) * 0.5;

    let mut width_min = f32::INFINITY;
    let mut widths = Vec::new();
    let mut y = sy + 0.04 * h;
    while y < sy + 0.2 * h && y < h - 0.1 * h {
        if let Some(b) = slab(c, y, y + dy, |_| true) {
            let w = b.1.x - b.0.x;
            width_min = width_min.min(w);
            widths.push((y, w));
        }
        y += dy;
    }
    let y_nmin = widths.iter().find(|(_, w)| *w <= width_min * 1.1).map_or(sy + 0.07 * h, |(y, _)| *y);
    let neck_y = (y_nmin - 0.009 * h).clamp(sy + 0.025 * h, sy + 0.08 * h);
    let neck_z = torso(neck_y, neck_y + 0.012 * h, 0.07 * h).map_or(0.0, |m| m.z);
    let neck = Vec3::new(0.0, neck_y, neck_z);
    let top_y = c.pts.last().map_or(h, |p| p.y);
    let top_z = torso(top_y - 0.06 * h, top_y - 0.01 * h, 0.1 * h).map_or(0.0, |m| m.z);
    let head_top = Vec3::new(0.0, top_y - 0.004 * h, top_z);
    let chest_y = pelvis_y + 0.637 * (neck_y - pelvis_y);
    let chest_z = torso(chest_y, chest_y + dy, 0.17 * h).map_or(pelvis_z, |m| m.z);
    let chest = Vec3::new(0.0, chest_y, chest_z);

    let zf = |y: f32| slab(c, y, y + dy, |p| p.x.abs() < 0.03 * h).map(|b| b.1.z);
    let zref = zf(top_y - 0.1 * h).unwrap_or(0.0);
    let mut chin_y = 0.87 * h;
    let mut chin_ok = false;
    let mut y = top_y - 0.1 * h;
    while y > neck_y {
        if zf(y).is_some_and(|z| z < zref - 0.03 * h) {
            chin_y = (y + 0.005 * h).clamp(neck_y + 0.01 * h, top_y - 0.1 * h);
            chin_ok = true;
            break;
        }
        y -= dy;
    }
    let head_b = slab(c, chin_y + 0.02 * h, chin_y + 0.03 * h, |p| p.x.abs() < 0.2 * h);
    let chin = Vec3::new(0.0, chin_y, head_b.map_or(0.0, |b| centre(b).z));

    let mut out: Vec<(String, Vec3, f32)> = Vec::new();
    let base = if crotch_ok { 0.9 } else { 0.45 };
    out.push(("pelvis".into(), pelvis, base));
    out.push(("neck".into(), neck, if arms_ok { 0.85 } else { 0.4 }));
    out.push(("chest".into(), chest, 0.7));
    out.push(("head_top".into(), head_top, 0.85));
    out.push(("chin".into(), chin, if chin_ok { 0.6 } else { 0.3 }));
    for (i, sx) in [1.0f32, -1.0].into_iter().enumerate() {
        let sfx = if i == 0 { "l" } else { "r" };
        let a = &arms[i];
        let l = &legs[i];
        let m = |v: Vec3| Vec3::new(v.x * sx, v.y, v.z);
        let ac = if !a.ok {
            0.3
        } else if a.weak {
            0.5
        } else {
            0.85
        };
        let lc = if l.ok && crotch_ok { 0.9 } else { 0.4 };
        out.push((format!("shoulder_{sfx}"), m(a.sh), ac));
        out.push((format!("elbow_{sfx}"), m(a.el), ac * 0.9));
        out.push((format!("wrist_{sfx}"), m(a.wr), ac * 0.95));
        out.push((format!("hip_{sfx}"), m(l.hip), lc));
        out.push((format!("knee_{sfx}"), m(l.knee), lc));
        out.push((format!("ankle_{sfx}"), m(l.ankle), lc * 0.95));
        out.push((format!("toe_{sfx}"), m(l.toe), lc * 0.85));
        if t.fingers > 0 {
            out.push((format!("thumb_{sfx}"), m(a.thumb), ac * 0.6));
            out.push((format!("fingers_{sfx}"), m(a.tip), ac * 0.85));
        }
    }
    if t.face {
        let span = top_y - chin_y;
        let hw = head_b.map_or(0.08 * h, |b| (b.1.x - b.0.x) * 0.5);
        let front = |y: f32| zf(y).unwrap_or(chin.z + 0.5 * hw);
        let zc = chin.z;
        let eye_y = chin_y + 0.58 * span;
        let nose_y = chin_y + 0.4 * span;
        let mouth_y = chin_y + 0.2 * span;
        let brow_y = chin_y + 0.67 * span;
        out.push(("nose".into(), Vec3::new(0.0, nose_y, front(nose_y)), 0.4));
        out.push(("jaw".into(), Vec3::new(0.0, chin_y + 0.3 * span, zc - 0.25 * hw), 0.35));
        for (i, sx) in [1.0f32, -1.0].into_iter().enumerate() {
            let sfx = if i == 0 { "l" } else { "r" };
            out.push((format!("eye_{sfx}"), Vec3::new(sx * 0.4 * hw, eye_y, front(eye_y) - 0.012 * h), 0.35));
            out.push((format!("mouth_{sfx}"), Vec3::new(sx * 0.26 * hw, mouth_y, front(mouth_y) - 0.012 * h), 0.35));
            out.push((format!("brow_{sfx}"), Vec3::new(sx * 0.4 * hw, brow_y, front(brow_y) - 0.008 * h), 0.35));
        }
    }
    let spread = |id: &str, mate: &str, out: &mut Vec<(String, Vec3, f32)>| {
        let a = out.iter().find(|o| o.0 == id).map(|o| o.1);
        let b = out.iter().find(|o| o.0 == mate).map(|o| o.1);
        if let (Some(a), Some(b)) = (a, b) {
            let d = (a - Vec3::new(-b.x, b.y, b.z)).length();
            if d > 0.03 * h {
                for o in out.iter_mut().filter(|o| o.0 == id || o.0 == mate) {
                    o.2 *= 0.7;
                }
            }
        }
    };
    for k in ["shoulder", "elbow", "wrist", "hip", "knee", "ankle", "toe"] {
        spread(&format!("{k}_l"), &format!("{k}_r"), &mut out);
    }
    out.into_iter().map(|(id, p, conf)| (id, c.to_world(p).to_array(), conf.clamp(0.0, 1.0))).collect()
}
