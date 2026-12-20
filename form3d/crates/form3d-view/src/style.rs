use crate::color::Rgb;

/// One studio light: the direction from the subject toward the light, its colour and its strength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub direction: [f32; 3],
    pub color: Rgb,
    pub intensity: f32,
}

/// The studio rig and the environment term. With `follow_camera` the light directions are in view space
/// (x right, y up, z toward the viewer), so the subject stays lit from every side the camera turns to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Studio {
    pub key: Light,
    pub fill: Light,
    pub rim: Light,
    pub follow_camera: bool,
    pub sky: Rgb,
    pub horizon: Rgb,
    pub ground: Rgb,
    pub environment: f32,
    pub exposure: f32,
}

impl Default for Studio {
    fn default() -> Self {
        Studio {
            key: Light { direction: [-0.55, 0.62, 0.56], color: Rgb::bytes(255, 244, 230), intensity: 2.6 },
            fill: Light { direction: [0.75, 0.18, 0.64], color: Rgb::bytes(214, 226, 255), intensity: 0.7 },
            rim: Light { direction: [0.25, 0.55, -0.8], color: Rgb::bytes(255, 255, 255), intensity: 1.6 },
            follow_camera: true,
            sky: Rgb::bytes(150, 160, 178),
            horizon: Rgb::bytes(92, 96, 104),
            ground: Rgb::bytes(42, 42, 46),
            environment: 0.55,
            exposure: 1.0,
        }
    }
}

/// What the viewport looks like. The app passes its theme tokens in; these defaults are the dark fallback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub background: Rgb,
    pub background_alpha: f32,
    pub grid_minor: Rgb,
    pub grid_major: Rgb,
    pub axis_x: Rgb,
    pub axis_z: Rgb,
    pub grid_spacing: f32,
    pub grid_major_every: f32,
    pub grid_extent: f32,
    pub grid_opacity: f32,
    pub show_grid: bool,
    pub selection: Rgb,
    pub hover: Rgb,
    pub outline_px: f32,
    pub hover_outline_px: f32,
    pub studio: Studio,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            background: Rgb::bytes(24, 25, 28),
            background_alpha: 1.0,
            grid_minor: Rgb::bytes(58, 60, 66),
            grid_major: Rgb::bytes(84, 87, 95),
            axis_x: Rgb::bytes(196, 72, 72),
            axis_z: Rgb::bytes(70, 120, 210),
            grid_spacing: 0.1,
            grid_major_every: 10.0,
            grid_extent: 20.0,
            grid_opacity: 1.0,
            show_grid: true,
            selection: Rgb::bytes(255, 160, 64),
            hover: Rgb::bytes(160, 190, 255),
            outline_px: 2.0,
            hover_outline_px: 1.0,
            studio: Studio::default(),
        }
    }
}
