use frg_core::{Document, Mesh, Node, Skeleton};
use frg_motion::NameMap;
use glam::Mat4;
use serde::Deserialize;

use crate::anim::{write_clips, ClipFrames};
use crate::character::{Character, Joint, Part};
use crate::glb::Gltf;
use crate::rigged::{build, influences, pack, GlbOptions, Palette, GENERATOR};

const TABLE: &str = include_str!("../data/game.json");

/// One joint of the game skeleton: its name and the body joint it keeps, the one at place `at` (from the root end;
/// negative counts from the far end) in a frg-motion name map slot.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GameJoint {
    pub name: String,
    pub slot: String,
    pub at: i32,
}

/// The game skeleton's naming table: form3d's own, in the anatomical humanoid convention game engines map
/// automatically (`data/game.json`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GameTable {
    pub format: u32,
    pub convention: String,
    pub joints: Vec<GameJoint>,
}

impl GameTable {
    pub fn builtin() -> GameTable {
        GameTable::from_json(TABLE).unwrap_or(GameTable { format: 1, convention: String::new(), joints: Vec::new() })
    }

    pub fn from_json(text: &str) -> Result<GameTable, String> {
        let t: GameTable = serde_json::from_str(text).map_err(|e| format!("game table: {e}"))?;
        if t.format > 1 {
            return Err(format!("game table format {} is newer than this reader's 1", t.format));
        }
        Ok(t)
    }
}

/// How a character's joints map onto the game skeleton: the kept body joints with their game names (in body
/// order, so parents come first) and, for every body joint, the game joint its weights go to (itself where kept,
/// else its nearest kept ancestor, else the first game root).
#[derive(Debug, Clone, PartialEq)]
pub struct GameMap {
    pub kept: Vec<(usize, String)>,
    pub target: Vec<usize>,
}

impl GameMap {
    pub fn new(c: &Character, map: &NameMap, table: &GameTable) -> Result<GameMap, String> {
        let mut names: Vec<Option<String>> = vec![None; c.joints.len()];
        for g in &table.joints {
            let Some(chain) = map.get(&g.slot) else { continue };
            let i = if g.at < 0 { chain.len() as i64 + g.at as i64 } else { g.at as i64 };
            let Some(body) = usize::try_from(i).ok().and_then(|i| chain.get(i)) else { continue };
            let Some(j) = c.joint(body) else { continue };
            if names[j].is_none() && !names.iter().flatten().any(|n| n == &g.name) {
                names[j] = Some(g.name.clone());
            }
        }
        let kept: Vec<(usize, String)> = names.iter().enumerate().filter_map(|(j, n)| n.clone().map(|n| (j, n))).collect();
        if kept.is_empty() {
            return Err("no joint of the character is in the game table; pass the name map of its base".into());
        }
        let index = |j: usize| kept.iter().position(|(k, _)| *k == j);
        let mut target = Vec::with_capacity(c.joints.len());
        for j in 0..c.joints.len() {
            let mut at = Some(j);
            let mut found = None;
            while let Some(a) = at {
                if let Some(k) = index(a) {
                    found = Some(k);
                    break;
                }
                at = c.joints[a].parent;
            }
            target.push(found.unwrap_or(0));
        }
        Ok(GameMap { kept, target })
    }

    /// Each kept joint's parent in the game skeleton: the nearest kept body ancestor.
    pub fn parents(&self, c: &Character) -> Vec<Option<usize>> {
        self.kept
            .iter()
            .map(|(j, _)| {
                let mut at = c.joints[*j].parent;
                while let Some(a) = at {
                    if let Some(k) = self.kept.iter().position(|(kk, _)| *kk == a) {
                        return Some(k);
                    }
                    at = c.joints[a].parent;
                }
                None
            })
            .collect()
    }

    /// Body local matrices to game local matrices: world matrices of the kept joints taken relative to their game
    /// parents, so every kept joint sits exactly where it did.
    pub fn locals(&self, c: &Character, body_locals: &[Mat4], parents: &[Option<usize>]) -> Vec<Mat4> {
        let world = c.world(body_locals);
        self.kept
            .iter()
            .zip(parents)
            .map(|((j, _), p)| match p {
                Some(p) => world[self.kept[*p].0].inverse() * world[*j],
                None => world[*j],
            })
            .collect()
    }
}

/// The game version of a character: the kept joints under their game names, every part's weights moved onto the
/// game joints (merged joints' weights summed) and reduced to four influences per vertex by frg-weights over seeded
/// sample poses, the pose and clips carried over joint by joint.
pub fn game_character(c: &Character, map: &NameMap, table: &GameTable, clips: &[ClipFrames]) -> Result<(Character, Vec<ClipFrames>, GameMap), String> {
    c.check()?;
    let gm = GameMap::new(c, map, table)?;
    let parents = gm.parents(c);
    let rest: Vec<Mat4> = c.joints.iter().map(|j| j.local()).collect();
    let game_rest = gm.locals(c, &rest, &parents);
    let joints: Vec<Joint> = gm
        .kept
        .iter()
        .zip(&parents)
        .zip(&game_rest)
        .map(|(((j, name), p), l)| {
            let (s, r, t) = l.to_scale_rotation_translation();
            Joint { name: name.clone(), parent: *p, translation: t, rotation: r.normalize(), scale: s, inverse_bind: c.joints[*j].inverse_bind }
        })
        .collect();
    let mut nodes = Vec::with_capacity(joints.len());
    for (i, j) in joints.iter().enumerate() {
        nodes.push(Node {
            name: j.name.clone(),
            parent: j.parent,
            children: (0..joints.len()).filter(|k| joints[*k].parent == Some(i)).collect(),
            translation: j.translation.to_array(),
            rotation: j.rotation.to_array(),
            scale: j.scale.to_array(),
            ..Default::default()
        });
    }
    let skeleton = Skeleton { joints: joints.iter().enumerate().map(|(i, j)| frg_core::Joint { name: j.name.clone(), node: i, parent: j.parent, inverse_bind: j.inverse_bind.to_cols_array() }).collect() };
    let mut doc = Document { name: c.name.clone(), nodes, skeleton: Some(skeleton), ..Default::default() };
    let mut parts = Vec::with_capacity(c.parts.len());
    for p in &c.parts {
        let n = p.mesh.positions.len();
        let lists: Vec<Vec<(u16, f32)>> = (0..n)
            .map(|v| {
                let mut out: Vec<(u16, f32)> = Vec::new();
                for (j, w) in influences(&p.mesh.skin, v) {
                    let g = gm.target[j as usize] as u16;
                    match out.iter_mut().find(|e| e.0 == g) {
                        Some(e) => e.1 += w,
                        None => out.push((g, w)),
                    }
                }
                out.sort_by(|a, b| b.1.total_cmp(&a.1));
                out
            })
            .collect();
        doc.meshes.push(Mesh { skin: pack(&lists, 1), ..p.mesh.clone() });
        parts.push(Part { mesh: Mesh::default(), colors: p.colors.clone(), surface: p.surface, reduced: None });
    }
    let poses = frg_weights::four::sample_poses(&doc, 24, 40.0, 7)?;
    for (i, part) in parts.iter_mut().enumerate() {
        let most = doc.meshes[i].influences();
        part.reduced = if most > 4 { Some(frg_weights::four::reduce(&doc, i, &poses, &Default::default())?.skin) } else { None };
        part.mesh = std::mem::take(&mut doc.meshes[i]);
    }
    let pose = c.pose.as_ref().map(|p| gm.locals(c, p, &parents));
    let clips = clips.iter().map(|f| ClipFrames { name: f.name.clone(), times: f.times.clone(), locals: f.locals.iter().map(|l| gm.locals(c, l, &parents)).collect() }).collect();
    let morph_weights = c.morph_weights.clone();
    let g = Character { name: c.name.clone(), joints, parts, surfaces: c.surfaces.clone(), pose, morph_weights };
    Ok((g, clips, gm))
}

/// A game GLB: the character on the reduced, renamed game skeleton with one four-influence skin set per part
/// (`Palette::Reduced`), its pose, morph targets and materials, and the clips as animations of the game joints.
pub fn game(c: &Character, map: &NameMap, table: &GameTable, clips: &[ClipFrames], o: &GlbOptions) -> Result<Vec<u8>, String> {
    let (g, clips, _) = game_character(c, map, table, clips)?;
    let o = GlbOptions { palette: Palette::Reduced, ..*o };
    let mut gl = Gltf::new();
    let nodes = build(&mut gl, &g, &o)?;
    write_clips(&mut gl, &g, &nodes, &clips)?;
    gl.extras.insert("form3d_game_skeleton".into(), serde_json::json!({ "convention": table.convention, "joints": g.joints.len() }));
    Ok(gl.finish(GENERATOR))
}
