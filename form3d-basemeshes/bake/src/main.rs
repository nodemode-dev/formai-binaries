//! Binds the pack's posable bodies and writes their cage weights for convert.py:
//! `cargo run --manifest-path form3d-basemeshes/bake/Cargo.toml -- <converted data folder> <weights folder>`.
//! The rig is `frg_basemesh::BaseMesh::skeleton_document` (frg-rig's humanoid on the pack's joints), the weights
//! frg-skin's voxel bind, then `shape.rs`. An offline step for whoever changes a body, its joints or the settings.
//!
//! `<id>.f3w`, little-endian: u32 length of a JSON list of joint names, the list, then per cage vertex a u8 count,
//! then for all vertices in turn their joints (u8, places in the list) and their weights (u16, summing to 65535).

mod shape;

use std::path::Path;

use frg_basemesh::{BaseMesh, Index};
use frg_core::Document;
use frg_skin::{Method, Options};

const INFLUENCES: usize = 6;
const RESOLUTION: usize = 384;
const SMOOTH: usize = 4;
const PRUNE: f32 = 0.004;

/// How far a joint's weights relax over the surface, by the ending of its name.
const BROAD: [(&str, f32); 14] = [
    ("hips", 1.0),
    ("spine", 1.0),
    ("chest", 1.0),
    ("upperChest", 1.0),
    ("neck", 0.8),
    ("head", 0.3),
    ("Shoulder", 1.0),
    ("UpperArm", 0.8),
    ("LowerArm", 0.4),
    ("Hand", 0.2),
    ("UpperLeg", 0.8),
    ("LowerLeg", 0.4),
    ("Foot", 0.2),
    ("Toes", 0.1),
];

fn mirrored(name: &str) -> String {
    match (name.strip_prefix("left"), name.strip_prefix("right")) {
        (Some(rest), _) => format!("right{rest}"),
        (_, Some(rest)) => format!("left{rest}"),
        _ => name.to_string(),
    }
}

fn quantized(row: &[(u8, f32)]) -> Vec<u16> {
    let total: f32 = row.iter().map(|x| x.1).sum();
    let mut out: Vec<u16> = row.iter().map(|x| (x.1 / total * 65535.0).round() as u16).collect();
    let rest = 65535 - out.iter().map(|v| *v as i32).sum::<i32>();
    out[0] = (out[0] as i32 + rest) as u16;
    out
}

/// The bind's weights per cage vertex, one value per joint.
fn bound(base: &BaseMesh, doc: &Document, joints: usize) -> Result<Vec<Vec<f32>>, String> {
    let (_, sources) = base.parts[0].at_level(0, &[])?.to_mesh("cage");
    let mut out = vec![vec![0.0f32; joints]; base.parts[0].positions.len()];
    let mut done = vec![false; out.len()];
    for (v, source) in sources.iter().enumerate() {
        let source = *source as usize;
        if std::mem::replace(&mut done[source], true) {
            continue;
        }
        for set in &doc.meshes[0].skin {
            for (j, w) in set.joints[v].iter().zip(set.weights[v]) {
                out[source][*j as usize] += w;
            }
        }
    }
    match out.iter().any(|w| w.iter().sum::<f32>() <= 0.0) {
        true => Err(format!("{}: a vertex has no weight", base.id)),
        false => Ok(out),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(data), Some(out)) = (args.first(), args.get(1)) else { return Err("pass the converted data folder and the weights folder".into()) };
    let (data, out) = (Path::new(data), Path::new(out));
    std::fs::create_dir_all(out)?;
    let index = Index::from_bytes(&std::fs::read(data.join("index.json"))?)?;
    for entry in index.characters() {
        let base = BaseMesh::from_bytes(&std::fs::read(data.join(&entry.file))?)?;
        let mut doc = base.skeleton_document(0, None)?;
        let options = Options { method: Method::Voxel, max_influences: INFLUENCES, resolution: RESOLUTION, smooth: SMOOTH, prune: PRUNE, ..Options::default() };
        let report = frg_skin::bind(&mut doc, &options)?;
        let joints = &doc.skeleton.as_ref().ok_or("no skeleton")?.joints;
        let names: Vec<&str> = joints.iter().map(|j| j.name.as_str()).collect();
        let place = |name: &str| names.iter().position(|n| *n == name).ok_or_else(|| format!("no joint {name}"));
        let at = |name: &str| base.joints(None).ok().and_then(|l| l.into_iter().find(|j| j.name == name)).map(|j| j.position).ok_or_else(|| format!("no joint {name}"));
        let mut weights = bound(&base, &doc, names.len())?;
        let cage = shape::Cage::new(&base.parts[0]);
        let mut seams = vec![f32::INFINITY; weights.len()];
        for side in ["left", "right"] {
            let upper = place(&format!("{side}UpperArm"))?;
            let mut arm = vec![false; names.len()];
            for j in 0..names.len() {
                arm[j] = j == upper || joints[j].parent.is_some_and(|p| arm[p]);
            }
            let chain = [at(&format!("{side}UpperArm"))?, at(&format!("{side}LowerArm"))?, at(&format!("{side}Hand"))?];
            let away = cage.seat_arm(&mut weights, &arm, chain, upper, [place(&format!("{side}Shoulder"))?, place("upperChest")?]);
            println!("  {}: {side} shoulder seam of {} vertices", entry.id, away.iter().filter(|d| **d == 0.0).count());
            seams.iter_mut().zip(away).for_each(|(s, d)| *s = s.min(d));
        }
        let broad: Vec<f32> = names.iter().map(|n| BROAD.iter().find(|(end, _)| n.ends_with(end)).map_or(0.0, |b| b.1)).collect();
        cage.relax(&mut weights, &broad, &seams);
        let across: Vec<usize> = names.iter().enumerate().map(|(j, n)| names.iter().position(|x| *x == mirrored(n)).unwrap_or(j)).collect();
        cage.even(&mut weights, &across);
        let rows: Vec<Vec<(u8, f32)>> = weights
            .iter()
            .map(|w| {
                let mut row: Vec<(u8, f32)> = w.iter().enumerate().filter(|x| *x.1 > PRUNE).map(|(j, w)| (j as u8, *w)).collect();
                row.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                row.truncate(INFLUENCES);
                row
            })
            .collect();
        let list = serde_json::to_vec(&names)?;
        let mut bytes = (list.len() as u32).to_le_bytes().to_vec();
        bytes.extend(list);
        bytes.extend(rows.iter().map(|r| r.len() as u8));
        bytes.extend(rows.iter().flatten().map(|x| x.0));
        bytes.extend(rows.iter().flat_map(|r| quantized(r)).flat_map(u16::to_le_bytes));
        std::fs::write(out.join(format!("{}.f3w", entry.id)), &bytes)?;
        let held: usize = rows.iter().map(Vec::len).sum();
        println!("  {}: {} vertices, {:.2} joints each, bound in {:.2} s, {} bytes {}", entry.id, rows.len(), held as f32 / rows.len() as f32, report.seconds, bytes.len(), report.warnings.join("; "));
    }
    Ok(())
}
