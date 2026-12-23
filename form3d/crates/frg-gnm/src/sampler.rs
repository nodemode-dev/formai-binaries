use std::collections::BTreeMap;

use crate::pack::{Decoder, GnmModel};

// The decoders' use in this file is a Rust port of GNM's semantic_sampler.py, Copyright 2026 Google LLC, Apache-2.0,
// changed (rewritten in Rust, a seeded latent draw of our own, the adult range); see NOTICE.md.

/// The identity sampler's gender classes, in the decoder's condition order.
pub const GENDERS: [&str; 2] = ["female", "male"];
/// The identity sampler's ethnicity classes, in the decoder's condition order (GNM's own labels).
pub const ETHNICITIES: [&str; 4] = ["middle_eastern", "asian", "white", "black"];
/// The expression sampler's classes, in the decoder's condition order (GNM's own labels).
pub const EXPRESSIONS: [&str; 20] = [
    "surprise", "disgust", "suck", "compress_face", "stretch_face", "happy", "squint", "platysma", "blow", "funneler", "smile_wide", "corners_down", "pucker",
    "wink_left", "wink_right", "mouth_left", "mouth_right", "lips_roll_in", "snarl", "tongue_center",
];

/// A seeded generator of standard normal values (SplitMix64 and the Box-Muller transform): the same seed gives the
/// same values everywhere, with no clock.
#[derive(Debug, Clone)]
pub struct Normal {
    state: u64,
    spare: Option<f64>,
}

impl Normal {
    pub fn new(seed: u64) -> Normal {
        Normal { state: seed ^ 0x6a09_e667_f3bc_c909, spare: None }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A uniform value in (0, 1].
    pub fn uniform(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 1.0) / (1u64 << 53) as f64
    }

    pub fn sample(&mut self) -> f64 {
        if let Some(s) = self.spare.take() {
            return s;
        }
        let (u, v) = (self.uniform(), self.uniform());
        let r = (-2.0 * u.ln()).sqrt();
        let t = std::f64::consts::TAU * v;
        self.spare = Some(r * t.sin());
        r * t.cos()
    }

    pub fn vector(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.sample() as f32).collect()
    }
}

fn normalised(weights: &BTreeMap<String, f32>, names: &[&str], what: &str) -> Result<Vec<(usize, f32)>, String> {
    if weights.is_empty() {
        return Err(format!("no {what} weights"));
    }
    let mut out = Vec::new();
    for (name, w) in weights {
        let k = names.iter().position(|n| n == name).ok_or_else(|| format!("no {what} class {name}"))?;
        if !w.is_finite() || *w < 0.0 {
            return Err(format!("{what} weight {name} is not a weight"));
        }
        out.push((k, *w));
    }
    let total: f32 = out.iter().map(|p| p.1).sum();
    if total <= 1e-8 {
        return Err(format!("the {what} weights sum to zero"));
    }
    Ok(out.into_iter().map(|(k, w)| (k, w / total)).collect())
}

/// GNM's semantic identity sampler (a conditional decoder, Apache-2.0) on the full head: identity coefficients
/// from a gender and an ethnicity class, or from blends of them. The decoder is GNM's; the latent draw is ours
/// (seeded), so a seed gives the same identity everywhere but not the same as GNM's NumPy generator. The decoder has
/// no age condition and form3d offers none; an identity whose proportions leave the adult range (`GnmModel::
/// check_adult`, about 1 in 36) is drawn toward the mean face until they are back in it, the rest are the decoder's.
#[derive(Debug, Clone, Copy)]
pub struct IdentitySampler<'a> {
    decoder: &'a Decoder,
    model: &'a GnmModel,
}

impl<'a> IdentitySampler<'a> {
    pub fn new(model: &'a GnmModel) -> Result<IdentitySampler<'a>, String> {
        let decoder = model.identity_decoder.as_ref().ok_or_else(|| format!("{} carries no identity sampler (the full head variant does)", model.name))?;
        if decoder.condition != GENDERS.len() + ETHNICITIES.len() {
            return Err("the identity sampler's condition is not gender and ethnicity".into());
        }
        Ok(IdentitySampler { decoder, model })
    }

    /// The identity for an explicit latent vector and class weights (each list normalised as GNM does).
    pub fn decode(&self, latent: &[f32], gender: &BTreeMap<String, f32>, ethnicity: &BTreeMap<String, f32>) -> Result<Vec<f32>, String> {
        let mut condition = vec![0.0f32; self.decoder.condition];
        for (k, w) in normalised(gender, &GENDERS, "gender")? {
            condition[k] += w;
        }
        for (k, w) in normalised(ethnicity, &ETHNICITIES, "ethnicity")? {
            condition[GENDERS.len() + k] += w;
        }
        Ok(self.model.toward_adult(self.decoder.predict(latent, &condition)?))
    }

    /// One identity of a gender and an ethnicity class, from a seeded latent draw.
    pub fn sample(&self, gender: &str, ethnicity: &str, seed: u64) -> Result<Vec<f32>, String> {
        let one = |n: &str| BTreeMap::from([(n.to_string(), 1.0f32)]);
        self.blend(&one(gender), &one(ethnicity), seed)
    }

    /// One identity of blended classes (weights normalised per list), from a seeded latent draw.
    pub fn blend(&self, gender: &BTreeMap<String, f32>, ethnicity: &BTreeMap<String, f32>, seed: u64) -> Result<Vec<f32>, String> {
        let latent = Normal::new(seed).vector(self.decoder.latent);
        self.decode(&latent, gender, ethnicity)
    }
}

/// GNM's semantic expression sampler (Apache-2.0) on the full head: expression coefficients from one of its 20
/// classes or a blend, the latent drawn per class and mixed by the weights as GNM's `blend_expressions` does.
#[derive(Debug, Clone, Copy)]
pub struct ExpressionSampler<'a> {
    pub decoder: &'a Decoder,
}

impl<'a> ExpressionSampler<'a> {
    pub fn new(model: &'a GnmModel) -> Result<ExpressionSampler<'a>, String> {
        let decoder = model.expression_decoder.as_ref().ok_or_else(|| format!("{} carries no expression sampler (the full head variant does)", model.name))?;
        if decoder.condition != EXPRESSIONS.len() {
            return Err("the expression sampler's condition is not its 20 classes".into());
        }
        Ok(ExpressionSampler { decoder })
    }

    /// The expression for an explicit latent vector and class weights (normalised).
    pub fn decode(&self, latent: &[f32], classes: &BTreeMap<String, f32>) -> Result<Vec<f32>, String> {
        let mut condition = vec![0.0f32; self.decoder.condition];
        for (k, w) in normalised(classes, &EXPRESSIONS, "expression")? {
            condition[k] += w;
        }
        self.decoder.predict(latent, &condition)
    }

    /// One expression of a class, from a seeded latent draw.
    pub fn sample(&self, class: &str, seed: u64) -> Result<Vec<f32>, String> {
        let latent = Normal::new(seed).vector(self.decoder.latent);
        self.decode(&latent, &BTreeMap::from([(class.to_string(), 1.0f32)]))
    }

    /// A blend of classes: one latent drawn per class in name order, mixed by the normalised weights, decoded with
    /// the weighted class vector.
    pub fn blend(&self, classes: &BTreeMap<String, f32>, seed: u64) -> Result<Vec<f32>, String> {
        let weights = normalised(classes, &EXPRESSIONS, "expression")?;
        let mut rng = Normal::new(seed);
        let mut latent = vec![0.0f32; self.decoder.latent];
        for (_, w) in &weights {
            for (l, z) in latent.iter_mut().zip(rng.vector(self.decoder.latent)) {
                *l += z * w;
            }
        }
        self.decode(&latent, classes)
    }
}
