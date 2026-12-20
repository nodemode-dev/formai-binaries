mod apply;
mod cloud;
mod creature;
mod edit;
mod human;
mod limbs;
mod orient;
mod skel;
mod templates;

pub use apply::{build, joint_extras, JointExtra};
pub use edit::{joint_add, joint_move, joint_remove, joint_rename, joint_reparent, mirror_joints, roll};
pub use limbs::{coupling_preset, digitigrade, limbs, uses_leg3, uses_spline, Limb, LimbKind};
pub use orient::RollMode;
pub use templates::{apply_template, mirror_point, normalize, symmetry};

use frg_core::{Document, TemplateKind};

pub fn guess(doc: &Document, only_missing: bool) -> Result<(frg_core::Rig, Vec<(String, f32)>), String> {
    let rig = &doc.rig;
    let template = rig.template.ok_or("choose a template first")?;
    let Some(cloud) = cloud::Cloud::from_document(doc, template.kind) else {
        return Err("the document has no mesh to guess from".into());
    };
    let found = match template.kind {
        TemplateKind::Humanoid => human::guess(&cloud, &template),
        TemplateKind::Quadruped => creature::quadruped(&cloud, &template),
        TemplateKind::Bird => creature::bird(&cloud, &template),
        TemplateKind::Multileg => creature::multileg(&cloud, &template),
        TemplateKind::Tentacle => creature::tentacle(&cloud, &template),
        TemplateKind::Mechanical => creature::mechanical(doc, &template),
        TemplateKind::Prop => creature::prop(doc, &template),
    };
    let mut next = rig.clone();
    let mut confidence = Vec::new();
    for (id, pos, conf) in found {
        let Some(m) = next.markers.iter_mut().find(|m| m.id == id) else { continue };
        if m.source == frg_core::Source::User && m.position.is_some() {
            continue;
        }
        if only_missing && m.position.is_some() {
            continue;
        }
        m.position = Some(pos);
        m.source = frg_core::Source::Guess;
        confidence.push((id, conf));
    }
    Ok((next, confidence))
}
