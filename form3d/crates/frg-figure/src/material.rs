use serde_json::Value;

use crate::gltf::{index, number, numbers, rows, text, Doc};
use crate::{Alpha, FigMaterial, FigTexture, Figure, Wrap};

fn texture(doc: &Doc, v: &Value, images: usize) -> Option<FigTexture> {
    let t = doc.at("textures", index(&v["index"])?);
    let ext = &t["extensions"];
    let image = [&t["source"], &ext["EXT_texture_webp"]["source"], &ext["EXT_texture_avif"]["source"], &ext["KHR_texture_basisu"]["source"]]
        .into_iter()
        .filter_map(index)
        .find(|i| *i < images)?;
    let sampler = index(&t["sampler"]).map_or(&Value::Null, |i| doc.at("samplers", i));
    let wrap = |k: &str| match sampler[k].as_u64() {
        Some(33071) => Wrap::Clamp,
        Some(33648) => Wrap::Mirror,
        _ => Wrap::Repeat,
    };
    let placing = &v["extensions"]["KHR_texture_transform"];
    let set = index(&placing["texCoord"]).or_else(|| index(&v["texCoord"])).unwrap_or(0).min(255) as u8;
    Some(FigTexture { image, set, offset: numbers(&placing["offset"], [0.0; 2]), scale: numbers(&placing["scale"], [1.0; 2]), rotation: number(&placing["rotation"], 0.0), wrap: [wrap("wrapS"), wrap("wrapT")] })
}

pub(crate) fn read(doc: &Doc, figure: &mut Figure) {
    let n = figure.images.len();
    for (i, m) in rows(&doc.json, "materials").iter().enumerate() {
        let pbr = &m["pbrMetallicRoughness"];
        let ext = &m["extensions"];
        let mut out = FigMaterial::plain(&text(&m["name"]));
        if out.name.is_empty() {
            out.name = format!("Material {}", i + 1);
        }
        out.base = numbers(&pbr["baseColorFactor"], [1.0; 4]);
        out.base_texture = texture(doc, &pbr["baseColorTexture"], n);
        out.metallic = number(&pbr["metallicFactor"], 1.0);
        out.roughness = number(&pbr["roughnessFactor"], 1.0);
        out.metal_rough_texture = texture(doc, &pbr["metallicRoughnessTexture"], n);
        out.normal_texture = texture(doc, &m["normalTexture"], n);
        out.normal_scale = number(&m["normalTexture"]["scale"], 1.0);
        out.occlusion_texture = texture(doc, &m["occlusionTexture"], n);
        out.occlusion = number(&m["occlusionTexture"]["strength"], 1.0);
        let strength = number(&ext["KHR_materials_emissive_strength"]["emissiveStrength"], 1.0);
        out.emissive = numbers(&m["emissiveFactor"], [0.0; 3]).map(|c| c * strength);
        out.emissive_texture = texture(doc, &m["emissiveTexture"], n);
        out.alpha = match m["alphaMode"].as_str() {
            Some("MASK") => Alpha::Cutout,
            Some("BLEND") => Alpha::Blend,
            _ => Alpha::Solid,
        };
        out.cutoff = number(&m["alphaCutoff"], 0.5);
        out.double_sided = m["doubleSided"].as_bool().unwrap_or(false);
        out.unlit = !ext["KHR_materials_unlit"].is_null();
        out.clearcoat = number(&ext["KHR_materials_clearcoat"]["clearcoatFactor"], 0.0);
        out.clearcoat_roughness = number(&ext["KHR_materials_clearcoat"]["clearcoatRoughnessFactor"], 0.0);
        out.specular = number(&ext["KHR_materials_specular"]["specularFactor"], 1.0);
        out.specular_colour = numbers(&ext["KHR_materials_specular"]["specularColorFactor"], [1.0; 3]);
        out.transmission = number(&ext["KHR_materials_transmission"]["transmissionFactor"], 0.0);
        out.ior = number(&ext["KHR_materials_ior"]["ior"], 1.5);
        let gloss = &ext["KHR_materials_pbrSpecularGlossiness"];
        if !gloss.is_null() {
            out.base = numbers(&gloss["diffuseFactor"], [1.0; 4]);
            out.base_texture = texture(doc, &gloss["diffuseTexture"], n).or(out.base_texture);
            out.metallic = 0.0;
            out.roughness = 1.0 - number(&gloss["glossinessFactor"], 1.0);
        }
        out.toon = !ext["VRMC_materials_mtoon"].is_null();
        let old = &doc.json["extensions"]["VRM"]["materialProperties"][i];
        if old["shader"].as_str().is_some_and(|s| s.contains("MToon")) {
            out.toon = true;
            if out.base_texture.is_none() {
                let main = index(&old["textureProperties"]["_MainTex"]);
                out.base_texture = main.and_then(|t| texture(doc, &serde_json::json!({ "index": t }), n));
            }
        }
        out.extras = m["extras"].clone();
        figure.materials.push(out);
    }
}

pub(crate) fn bake_transforms(figure: &mut Figure) {
    for i in 0..figure.materials.len() {
        let all: Vec<FigTexture> = figure.materials[i].textures().collect();
        let Some(first) = all.first().copied() else { continue };
        let same = all.iter().all(|t| (t.set, t.offset, t.scale, t.rotation) == (first.set, first.offset, first.scale, first.rotation));
        if !same {
            if all.iter().any(|t| t.placed()) {
                let name = figure.materials[i].name.clone();
                figure.note(format!("The pictures of \"{name}\" are placed in different ways. Each keeps its own placing."));
            }
            continue;
        }
        if !first.placed() && first.set == 0 {
            continue;
        }
        let users: Vec<usize> = (0..figure.meshes.len()).filter(|m| figure.meshes[*m].material == Some(i)).collect();
        if first.set > 1 || users.iter().any(|m| if first.set == 1 { figure.meshes[*m].uvs1.is_empty() } else { figure.meshes[*m].uvs.is_empty() }) {
            continue;
        }
        for m in users {
            let mesh = &mut figure.meshes[m];
            if first.set == 1 {
                std::mem::swap(&mut mesh.uvs, &mut mesh.uvs1);
            }
            for uv in &mut mesh.uvs {
                *uv = first.place(*uv);
            }
        }
        for t in figure.materials[i].textures_mut().into_iter().flatten() {
            (t.set, t.offset, t.scale, t.rotation) = (0, [0.0; 2], [1.0; 2], 0.0);
        }
    }
}
