//! User settings, persisted as JSON in ~/Library/Application Support/Depthcrawl.

use std::path::PathBuf;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::head::Source;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub source: Source,
    pub ipd_mm: f32,
    pub smoothing: f32,
    pub prediction: f32,
    pub flip_x: bool,
    /// Viewing position chosen with "Re-centre"; None = learn it each session.
    pub seat: Option<Vec3>,
    pub reference_distance: f32,
    /// Off: the eye is fixed at the seat, giving an ordinary (flat) perspective.
    pub head_coupled: bool,
    /// Multiplies how far the virtual eye moves for each mm your head moves.
    pub parallax_gain: f32,
    /// Millimetres on the glass per metre of dungeon.
    pub zoom: f32,
    /// Exaggeration of the axis toward you (pop-out and depth).
    pub depth: f32,
    /// World height (m) at the hero that sits exactly on the glass.
    pub plane_height: f32,
    pub pitch_deg: f32,
    pub yaw_deg: f32,
    pub edge_fade: f32,
    pub bloom: f32,
    pub exposure: f32,
    pub shadows: bool,
    pub render_scale: f32,
    pub fullscreen: bool,
    pub master_volume: f32,
    pub music_volume: f32,
    pub show_fps: bool,
    pub show_camera: bool,
    pub seen_help: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            source: Source::Camera,
            ipd_mm: 63.0,
            smoothing: 0.5,
            prediction: 0.7,
            flip_x: false,
            seat: None,
            reference_distance: 550.0,
            head_coupled: true,
            parallax_gain: 1.0,
            zoom: 25.0,
            depth: 1.35,
            plane_height: 0.8,
            pitch_deg: 52.0,
            yaw_deg: 45.0,
            edge_fade: 0.06,
            bloom: 0.55,
            exposure: 1.0,
            shadows: true,
            render_scale: 1.0,
            fullscreen: true,
            master_volume: 0.8,
            music_volume: 0.6,
            show_fps: false,
            show_camera: false,
            seen_help: false,
        }
    }
}

fn path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/Depthcrawl/settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        let Some(p) = path() else { return Self::default() };
        match std::fs::read_to_string(&p) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                log::warn!("ignoring unreadable settings {}: {e}", p.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(self) {
            Ok(s) => {
                if let Err(e) = std::fs::write(&p, s) {
                    log::warn!("saving settings: {e}");
                }
            }
            Err(e) => log::warn!("serializing settings: {e}"),
        }
    }
}
