//! Turns camera face observations into a 3D eye position in screen coordinates (mm).
//!
//! Distance comes from the apparent interpupillary distance (IPD) and the camera's
//! calibrated field of view; lateral position from back-projecting the midpoint of
//! the eyes through a pinhole model. The camera sits in the panel plane, so its
//! optical axis is the screen normal.

use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Source {
    Camera,
    Mouse,
    Fixed,
}

#[derive(Clone, Copy, Debug)]
pub struct Observation {
    pub eye: Vec3,
    pub capture_time: Instant,
}

/// Pinhole back-projection of an eye-pair observation.
/// `eyes` are normalized image coordinates (top-left origin) of the raw, unmirrored image.
pub fn eyes_to_position(
    eyes: [[f32; 2]; 2],
    yaw: Option<f32>,
    image_w: u32,
    image_h: u32,
    hfov_deg: f32,
    ipd_mm: f32,
    camera: Vec2,
) -> Vec3 {
    let (w, h) = (image_w as f32, image_h as f32);
    let fx = (w / 2.0) / (hfov_deg.to_radians() / 2.0).tan();
    let a = Vec2::new(eyes[0][0] * w, eyes[0][1] * h);
    let b = Vec2::new(eyes[1][0] * w, eyes[1][1] * h);
    let mut ipd_px = (b - a).length();
    // A turned head foreshortens the eye baseline.
    if let Some(yaw) = yaw {
        ipd_px /= yaw.cos().clamp(0.6, 1.0);
    }
    let z = fx * ipd_mm / ipd_px.max(1.0);
    let m = (a + b) * 0.5;
    let xc = (m.x - w / 2.0) / fx * z; // camera right
    let yc = (m.y - h / 2.0) / fx * z; // camera down
    // The camera faces the viewer: its right is the viewer's left (screen -x),
    // and image-down is screen -y.
    Vec3::new(camera.x - xc, camera.y - yc, z)
}

/// One-Euro filter (Casiez et al. 2012): low jitter at rest, low lag when moving.
#[derive(Clone, Debug)]
pub struct OneEuro {
    pub min_cutoff: f32,
    pub beta: f32,
    pub d_cutoff: f32,
    x: Option<f32>,
    dx: f32,
}

impl OneEuro {
    pub fn new(min_cutoff: f32, beta: f32) -> Self {
        Self { min_cutoff, beta, d_cutoff: 1.0, x: None, dx: 0.0 }
    }
    fn alpha(cutoff: f32, dt: f32) -> f32 {
        let tau = 1.0 / (2.0 * std::f32::consts::PI * cutoff);
        1.0 / (1.0 + tau / dt)
    }
    pub fn reset(&mut self) {
        self.x = None;
        self.dx = 0.0;
    }
    pub fn filter(&mut self, v: f32, dt: f32) -> f32 {
        let dt = dt.max(1e-4);
        let Some(prev) = self.x else {
            self.x = Some(v);
            return v;
        };
        let raw_dx = (v - prev) / dt;
        self.dx += Self::alpha(self.d_cutoff, dt) * (raw_dx - self.dx);
        let cutoff = self.min_cutoff + self.beta * self.dx.abs();
        let x = prev + Self::alpha(cutoff, dt) * (v - prev);
        self.x = Some(x);
        x
    }
    pub fn velocity(&self) -> f32 {
        self.dx
    }
}

pub struct HeadTracker {
    pub source: Source,
    pub ipd_mm: f32,
    pub smoothing: f32,
    pub prediction: f32,
    pub flip_x: bool,
    /// Where the eye is assumed to be when nothing is tracked.
    pub rest: Vec3,
    fx: OneEuro,
    fy: OneEuro,
    fz: OneEuro,
    last_obs: Option<Instant>,
    filtered: Vec3,
    velocity: Vec3,
    pub eye: Vec3,
    pub raw: Option<Vec3>,
    pub tracking: bool,
    lost_at: Option<Instant>,
    pub latency_ms: f32,
}

impl HeadTracker {
    pub fn new(rest: Vec3) -> Self {
        let mut s = Self {
            source: Source::Camera,
            ipd_mm: 63.0,
            smoothing: 0.5,
            prediction: 0.6,
            flip_x: false,
            rest,
            fx: OneEuro::new(1.0, 0.02),
            fy: OneEuro::new(1.0, 0.02),
            fz: OneEuro::new(0.5, 0.01),
            last_obs: None,
            filtered: rest,
            velocity: Vec3::ZERO,
            eye: rest,
            raw: None,
            tracking: false,
            lost_at: None,
            latency_ms: 0.0,
        };
        s.apply_smoothing();
        s
    }

    /// Maps the 0..1 smoothing slider to One-Euro parameters.
    pub fn apply_smoothing(&mut self) {
        let s = self.smoothing.clamp(0.0, 1.0);
        let min_cutoff = 4.0 * (1.0 - s) + 0.3 * s;
        let beta = 0.06 * (1.0 - s) + 0.008 * s;
        self.fx.min_cutoff = min_cutoff;
        self.fy.min_cutoff = min_cutoff;
        self.fz.min_cutoff = min_cutoff * 0.5;
        self.fx.beta = beta;
        self.fy.beta = beta;
        self.fz.beta = beta * 0.5;
    }

    pub fn observe(&mut self, obs: Observation) {
        let mut p = obs.eye;
        if self.flip_x {
            p.x = -p.x;
        }
        let dt = match self.last_obs {
            Some(t) => obs.capture_time.saturating_duration_since(t).as_secs_f32(),
            None => 1.0 / 30.0,
        };
        if dt > 0.5 || !self.tracking {
            self.fx.reset();
            self.fy.reset();
            self.fz.reset();
        }
        if dt <= 0.0 && self.last_obs.is_some() {
            return;
        }
        self.last_obs = Some(obs.capture_time);
        self.raw = Some(p);
        self.filtered = Vec3::new(self.fx.filter(p.x, dt), self.fy.filter(p.y, dt), self.fz.filter(p.z, dt));
        self.velocity = Vec3::new(self.fx.velocity(), self.fy.velocity(), self.fz.velocity());
        self.tracking = true;
        self.lost_at = None;
    }

    pub fn lost(&mut self) {
        if self.tracking && self.lost_at.is_none() {
            self.lost_at = Some(Instant::now());
        }
    }

    pub fn set_mouse(&mut self, eye: Vec3) {
        self.filtered = eye;
        self.velocity = Vec3::ZERO;
        self.tracking = true;
        self.last_obs = Some(Instant::now());
    }

    /// Eye position predicted for the moment the next frame reaches the panel.
    pub fn update(&mut self, display_time: Instant) -> Vec3 {
        match self.source {
            Source::Fixed => {
                self.tracking = false;
                self.eye = self.rest;
                return self.eye;
            }
            Source::Mouse => {
                self.eye = self.filtered;
                return self.eye;
            }
            Source::Camera => {}
        }
        if let Some(lost) = self.lost_at {
            if lost.elapsed() > Duration::from_millis(700) {
                self.tracking = false;
            }
        }
        let target = if self.tracking {
            let ahead = self
                .last_obs
                .map(|t| display_time.saturating_duration_since(t).as_secs_f32())
                .unwrap_or(0.0)
                .min(0.15);
            self.latency_ms = ahead * 1000.0;
            let mut pred = self.velocity * ahead * self.prediction;
            // Never extrapolate more than a few centimetres.
            if pred.length() > 40.0 {
                pred = pred.normalize() * 40.0;
            }
            self.filtered + pred
        } else {
            // Ease back to the rest position when the face is lost.
            self.eye.lerp(self.rest, 0.04)
        };
        self.eye = target;
        if self.eye.z < 150.0 {
            self.eye.z = 150.0;
        }
        self.eye
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centred_face_is_on_axis() {
        // 1280-wide image, 78° FOV: fx ≈ 790 px. 63 mm IPD at 600 mm ≈ 83 px.
        let fx = 640.0 / (39f32.to_radians()).tan();
        let ipd_px = fx * 63.0 / 600.0;
        let half = ipd_px / 2.0 / 1280.0;
        let p = eyes_to_position([[0.5 - half, 0.5], [0.5 + half, 0.5]], None, 1280, 720, 78.0, 63.0, Vec2::new(0.0, 95.0));
        assert!((p.z - 600.0).abs() < 1.0, "{p:?}");
        assert!(p.x.abs() < 0.01);
        assert!((p.y - 95.0).abs() < 0.01);
    }

    #[test]
    fn moving_right_moves_face_left_in_raw_image() {
        // Viewer moves to their right => appears on the image's left in an unmirrored camera.
        let p = eyes_to_position([[0.30, 0.5], [0.36, 0.5]], None, 1280, 720, 78.0, 63.0, Vec2::ZERO);
        assert!(p.x > 0.0);
    }

    #[test]
    fn one_euro_converges() {
        let mut f = OneEuro::new(1.0, 0.0);
        let mut v = 0.0;
        for _ in 0..200 {
            v = f.filter(10.0, 1.0 / 60.0);
        }
        assert!((v - 10.0).abs() < 1e-3);
    }
}
