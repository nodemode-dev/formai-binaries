use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::Vec3;

use crate::form::{Beside, Form};

/// The part of the lips each vertex belongs to.
pub const UPPER: u8 = 1;
pub const LOWER: u8 = 2;

const WIDE: f32 = 1.15;
const SEEDS: usize = 9;
const ACROSS: f32 = 0.7;

/// What the two lips are on a face, and whether they are two: a mouth that is one closed skin cannot open.
pub struct Lips {
    pub of: Vec<u8>,
    pub parted: bool,
}

fn mark(form: &Form, name: &str) -> Option<Vec3> {
    form.marks.iter().find(|m| m.0 == name).map(|m| m.1)
}

fn walk(form: &Form, beside: &Beside, seeds: &[u32], within: &[bool]) -> Vec<f32> {
    let mut far = vec![f32::INFINITY; form.points.len()];
    let mut heap: BinaryHeap<(Reverse<u32>, u32)> = BinaryHeap::new();
    for s in seeds {
        far[*s as usize] = 0.0;
        heap.push((Reverse(0.0f32.to_bits()), *s));
    }
    while let Some((Reverse(d), v)) = heap.pop() {
        let d = f32::from_bits(d);
        if d > far[v as usize] {
            continue;
        }
        for u in beside.of(v as usize).iter().filter(|u| within[**u as usize]) {
            let e = d + form.points[v as usize].distance(form.points[*u as usize]);
            if e < far[*u as usize] {
                far[*u as usize] = e;
                heap.push((Reverse(e.to_bits()), *u));
            }
        }
    }
    far
}

/// Tells the two lips and the skin around them apart by the way along the skin, so that lips that touch stay two.
pub fn lips(form: &Form) -> Option<Lips> {
    let (up, low) = (mark(form, "lip_upper")?, mark(form, "lip_lower")?);
    let (left, right) = (mark(form, "mouth_l")?, mark(form, "mouth_r")?);
    let middle = (left + right) * 0.5;
    let wide = left.distance(right);
    let within: Vec<bool> = form.points.iter().map(|p| p.distance(middle) < wide * WIDE).collect();
    let skin: Vec<u32> = (0..form.points.len() as u32).filter(|v| within[*v as usize]).collect();
    let facing = crate::form::normals(&form.points, &form.triangles);
    let across = |lip: Vec3| -> Vec<u32> {
        (0..SEEDS)
            .filter_map(|k| {
                let t = (k as f32 / (SEEDS - 1) as f32 * 2.0 - 1.0) * ACROSS;
                let corner = if t > 0.0 { left } else { right };
                let at = lip.lerp(Vec3::new(corner.x, lip.y + (corner.y - lip.y) * 0.5, corner.z), t.abs());
                skin.iter().filter(|v| facing[**v as usize].z > 0.2).copied().min_by(|a, b| form.points[*a as usize].distance_squared(at).total_cmp(&form.points[*b as usize].distance_squared(at)))
            })
            .collect()
    };
    let beside = Beside::new(form.points.len(), &form.triangles);
    let (a, b) = (walk(form, &beside, &across(up), &within), walk(form, &beside, &across(low), &within));
    let of: Vec<u8> = (0..form.points.len()).map(|v| if !within[v] || !a[v].min(b[v]).is_finite() { 0 } else if a[v] <= b[v] { UPPER } else { LOWER }).collect();
    let inner = |v: u32| (form.points[v as usize].x - middle.x).abs() < wide * 0.25 && form.points[v as usize].distance(middle) < wide * 0.5;
    let joined = form.triangles.iter().flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3]))).filter(|(x, y)| of[*x as usize] + of[*y as usize] == UPPER + LOWER && of[*x as usize] != of[*y as usize] && inner(*x)).map(|(x, _)| form.points[x as usize].z).fold(f32::NEG_INFINITY, f32::max);
    Some(Lips { of, parted: joined < up.z.min(low.z) - wide * 0.14 })
}
