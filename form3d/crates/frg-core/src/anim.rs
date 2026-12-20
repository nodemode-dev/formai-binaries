#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub joint: String,
    pub times: Vec<f32>,
    pub rotations: Vec<[f32; 4]>,
    pub translations: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScaleTrack {
    pub joint: String,
    pub times: Vec<f32>,
    pub scales: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MorphTrack {
    pub mesh: usize,
    pub times: Vec<f32>,
    pub weights: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clip {
    pub name: String,
    pub source: String,
    pub fps: f32,
    pub duration: f32,
    pub tracks: Vec<Track>,
    pub morphs: Vec<MorphTrack>,
    pub scales: Vec<ScaleTrack>,
}
