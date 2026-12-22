//! Bakes the neutral poses of `neutral.json` onto the MHR and MPFB2 bodies and the posable base meshes and writes
//! `poses.json`: `cargo run --manifest-path form3d-poses/bake/Cargo.toml -- <form3d-bodies folder>
//! <form3d-basemeshes folder> [--check]`.
//! An offline step for whoever changes the library; the pack carries only what it writes.

mod face;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use frg_basemesh::BaseMesh;
use frg_body::{BodyModel, Options, Shape};
use frg_motion::{bake_poses, NameMap};
use frg_pose::{BASE_MESHES, Category, FacePose, LibraryPose, PoseLibrary, PoseSource, PoseTarget, Skeleton, SourcePose};
use serde_json::{json, Value};

const HEIGHT_M: f32 = 1.75;
const STANDS: f32 = 0.05;

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn round(v: f32, places: i32) -> f64 {
    let k = 10f64.powi(places);
    let r = (v as f64 * k).round() / k;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

fn covers(p: &SourcePose) -> Vec<&'static str> {
    match p.category {
        Category::Full => vec!["pelvis", "spine", "neck", "head", "clavicle", "upperarm", "lowerarm", "hand", "thumb", "index", "middle", "ring", "pinky", "thigh", "shin", "foot", "toe", "eyes", "mouth"],
        Category::Hands => vec!["thumb", "index", "middle", "ring", "pinky"],
        Category::Face => vec!["eyes", "mouth", "nose"],
        Category::Eyes => vec!["eyes"],
        Category::Mouth => vec!["mouth"],
    }
}

fn pose_row(p: &SourcePose, face: Option<(FacePose, f32)>) -> Value {
    let mut row = json!({"id": p.id, "name": p.name, "category": p.category, "tags": p.tags, "side": p.side, "covers": covers(p)});
    if let Some(root) = p.root {
        let low = root.ankles[0].min(root.ankles[1]);
        let lift = if low > STANDS { low } else { 0.0 };
        row["planted"] = json!([lift == 0.0 && root.ankles[0] < STANDS, lift == 0.0 && root.ankles[1] < STANDS]);
        row["lift"] = json!(round(lift, 3));
    }
    if let Some((face, residual)) = face {
        let controls: BTreeMap<&String, f64> = face.controls.iter().map(|(k, v)| (k, round(*v, 2))).filter(|(_, v)| *v > 0.0).collect();
        row["face"] = json!({"controls": controls, "gaze": face.gaze.map(|g| g.map(|e| e.map(|v| round(v, 1))))});
        row["residual"] = json!(round(residual, 2));
    }
    row
}

fn lines(out: &mut String, key: &str, rows: &[(Option<String>, Value)], last: bool) {
    let named = rows.iter().any(|r| r.0.is_some());
    out.push_str(&format!("  {}: {}\n", json!(key), if named { "{" } else { "[" }));
    for (i, (name, v)) in rows.iter().enumerate() {
        let name = name.as_ref().map_or(String::new(), |n| format!("{}: ", json!(n)));
        out.push_str(&format!("    {name}{v}{}\n", if i + 1 < rows.len() { "," } else { "" }));
    }
    out.push_str(&format!("  {}{}\n", if named { "}" } else { "]" }, if last { "" } else { "," }));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bodies = Path::new(args.first().ok_or("pass the unpacked form3d-bodies folder")?).join("bodies");
    let meshes = Path::new(args.get(1).ok_or("pass the unpacked form3d-basemeshes folder")?).join("meshes");
    let source = PoseSource::from_bytes(&std::fs::read(folder().join("neutral.json"))?)?;
    let info: Value = serde_json::from_slice(&std::fs::read(folder().join("library.json"))?)?;
    let options = Options { height_m: Some(HEIGHT_M), ..Default::default() };

    let mut targets: Vec<(Option<String>, Value)> = Vec::new();
    let mut fitted = None;
    let mut skeletons = Vec::new();
    for (base, file) in [("mhr", "mhr-lod1.f3body"), ("mpfb", "mpfb2.f3body")] {
        let model = BodyModel::from_bytes(&std::fs::read(bodies.join(file))?)?;
        skeletons.push((base, Skeleton::from_body(&model, &Shape::default(), &options)?));
        if base == "mhr" {
            fitted = Some(face::Fit::new(&model)?);
        }
    }
    for base in BASE_MESHES {
        let mesh = BaseMesh::from_bytes(&std::fs::read(meshes.join(format!("{base}.f3base")))?)?;
        skeletons.push((base, mesh.rigged(0, None)?.skeleton));
    }
    for (base, skel) in &skeletons {
        let map = NameMap::builtin(base).ok_or("no name map")?;
        let (target, report): (PoseTarget, _) = bake_poses(&source, skel, &map)?;
        for r in &report {
            let worst: Vec<String> = r.limited.iter().take(6).map(|(d, n)| format!("{n} {d:.0}")).collect();
            println!("{base} {}: turned by the limits (degrees): {}", r.id, if worst.is_empty() { "none".into() } else { worst.join(", ") });
        }
        for (id, joints) in &target {
            let joints: BTreeMap<&String, [f64; 4]> = joints.iter().map(|(j, q)| (j, q.map(|v| round(v, 5)))).collect();
            targets.push((Some(format!("{base}/{id}")), json!(joints)));
        }
    }
    let fit = fitted.ok_or("no face")?;
    let mut poses = Vec::new();
    for p in &source.poses {
        let face = p.face.as_ref().map(|f| fit.solve(p.category, f, info["reviewed"].get(&p.id)));
        if let Some((f, r)) = &face {
            println!("face {}: residual {r:.2} {:?} gaze {:?}", p.id, f.controls.iter().map(|(k, v)| format!("{k} {v:.2}")).collect::<Vec<_>>(), f.gaze);
        }
        let mut row = pose_row(p, face);
        if info["reviewed"].get(&p.id).is_some() {
            row["reviewed"] = json!(true);
        }
        poses.push((None, row));
    }

    let mut out = String::from("{\n");
    out.push_str(&format!("  \"format\": {},\n  \"name\": {},\n  \"credit\": {},\n", frg_pose::LIBRARY_FORMAT, info["source"]["name"], info["credit"]));
    let scopes: Vec<(Option<String>, Value)> = face::scopes().into_iter().map(|(c, ids)| (Some(c), json!(ids))).collect();
    lines(&mut out, "scopes", &scopes, false);
    lines(&mut out, "poses", &poses, false);
    out.push_str("  \"targets\": {\n");
    for (i, (base, _)) in skeletons.iter().enumerate() {
        out.push_str(&format!("    \"{base}\": {{\n"));
        let rows: Vec<_> = targets.iter().filter_map(|(k, v)| Some((k.as_ref()?.strip_prefix(&format!("{base}/"))?, v))).collect();
        for (k, (id, v)) in rows.iter().enumerate() {
            out.push_str(&format!("      {}: {v}{}\n", json!(id), if k + 1 < rows.len() { "," } else { "" }));
        }
        out.push_str(if i + 1 < skeletons.len() { "    },\n" } else { "    }\n" });
    }
    out.push_str("  }\n}\n");
    PoseLibrary::from_bytes(out.as_bytes())?.poses.iter().for_each(|p: &LibraryPose| assert!(!p.id.is_empty()));
    let path = folder().join("poses.json");
    if args.get(2).is_some_and(|a| a == "--check") {
        if std::fs::read_to_string(&path)? != out {
            return Err("poses.json is not what neutral.json bakes to".into());
        }
        println!("poses.json matches");
        return Ok(());
    }
    std::fs::write(&path, out)?;
    println!("wrote {}", path.display());
    Ok(())
}
