use std::f32::consts::FRAC_PI_2;

use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Mat4, Vec3};

use crate::mesh::Bounds;

const PITCH_LIMIT: f32 = FRAC_PI_2 - 0.01;
const MIN_DISTANCE: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMode {
    Orbit,
    Fly,
}

/// A ray from the camera through a point of the viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

/// The viewport camera, y up. In orbit mode it turns around `target` at `distance`; in fly mode it moves its eye
/// and looks around from there, keeping `target` `distance` ahead so orbiting resumes where flying stopped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov_y: f32,
    pub orthographic: bool,
    pub mode: CameraMode,
    pub turntable: Option<f32>,
    pub orbit_speed: f32,
    pub look_speed: f32,
    pub zoom_step: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            target: Vec3::new(0.0, 0.9, 0.0),
            yaw: 0.5,
            pitch: 0.18,
            distance: 3.2,
            fov_y: 35f32.to_radians(),
            orthographic: false,
            mode: CameraMode::Orbit,
            turntable: None,
            orbit_speed: 0.008,
            look_speed: 0.004,
            zoom_step: 0.88,
        }
    }
}

impl Camera {
    pub fn back(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cp * sy, sp, cp * cy)
    }

    pub fn forward(&self) -> Vec3 {
        -self.back()
    }

    pub fn eye(&self) -> Vec3 {
        self.target + self.back() * self.distance
    }

    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X)
    }

    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward())
    }

    pub fn view(&self) -> Mat4 {
        look_at_mat4(self.eye(), self.target, Vec3::Y)
    }

    fn ortho_half_height(&self) -> f32 {
        self.distance * (self.fov_y * 0.5).tan()
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
        let near = (self.distance * 1e-3).max(1e-4);
        let far = self.distance * 1e3 + 100.0;
        if self.orthographic {
            let h = self.ortho_half_height();
            directx::orthographic(-h * aspect, h * aspect, -h, h, -far, far)
        } else {
            directx::perspective(self.fov_y, aspect, near, far)
        }
    }

    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }

    /// Turns around the target by a pointer drag in pixels.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * self.orbit_speed;
        self.pitch = (self.pitch + dy * self.orbit_speed).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Slides the target in the view plane so the point under the pointer follows it.
    pub fn pan(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        let per_px = 2.0 * self.ortho_half_height() / viewport_height.max(1.0);
        self.target += (-self.right() * dx + self.up() * dy) * per_px;
    }

    /// Moves toward the target by `steps` wheel notches (negative moves away).
    pub fn zoom(&mut self, steps: f32) {
        self.distance = (self.distance * self.zoom_step.powf(steps)).max(MIN_DISTANCE);
    }

    /// Fits a box in view, keeping the direction the camera looks from.
    pub fn frame(&mut self, bounds: Bounds, aspect: f32) {
        let radius = bounds.radius().max(1e-3);
        let half_y = self.fov_y * 0.5;
        let half_x = (half_y.tan() * aspect.max(1e-3)).atan();
        self.target = bounds.center();
        self.distance = radius / half_y.min(half_x).sin() * 1.08;
        self.mode = CameraMode::Orbit;
    }

    /// Starts (with radians per second) or stops the turntable.
    pub fn set_turntable(&mut self, speed: Option<f32>) {
        self.turntable = speed.filter(|s| s.is_finite() && *s != 0.0);
    }

    /// Advances the turntable by `seconds`; true when the camera moved.
    pub fn advance(&mut self, seconds: f32) -> bool {
        match self.turntable {
            Some(speed) if self.mode == CameraMode::Orbit => {
                self.yaw = (self.yaw + speed * seconds).rem_euclid(std::f32::consts::TAU);
                true
            }
            _ => false,
        }
    }

    pub fn enter_fly(&mut self) {
        self.mode = CameraMode::Fly;
        self.turntable = None;
    }

    pub fn exit_fly(&mut self) {
        self.mode = CameraMode::Orbit;
    }

    /// Looks around from the eye by a pointer movement in pixels.
    pub fn fly_look(&mut self, dx: f32, dy: f32) {
        let eye = self.eye();
        self.yaw -= dx * self.look_speed;
        self.pitch = (self.pitch + dy * self.look_speed).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        self.target = eye - self.back() * self.distance;
    }

    /// Moves the eye along its own axes by `forward`, `right` and `up`, in world units.
    pub fn fly_move(&mut self, forward: f32, right: f32, up: f32) {
        let step = self.forward() * forward + self.right() * right + Vec3::Y * up;
        self.target += step;
    }

    /// The ray through pixel `(x, y)` of a `width` by `height` viewport, origin top left.
    pub fn ray(&self, x: f32, y: f32, width: f32, height: f32) -> Ray {
        let (w, h) = (width.max(1.0), height.max(1.0));
        let ndc_x = (x / w) * 2.0 - 1.0;
        let ndc_y = 1.0 - (y / h) * 2.0;
        let half_h = (self.fov_y * 0.5).tan();
        let aspect = w / h;
        if self.orthographic {
            let s = self.ortho_half_height();
            let origin = self.eye() + self.right() * ndc_x * s * aspect + self.up() * ndc_y * s;
            Ray { origin, direction: self.forward() }
        } else {
            let d = self.forward() + self.right() * ndc_x * half_h * aspect + self.up() * ndc_y * half_h;
            Ray { origin: self.eye(), direction: d.normalize() }
        }
    }
}
