//! Physical geometry of the built-in panel and the camera above it.

use glam::Vec2;
use objc2_core_graphics::{CGDisplayIsBuiltin, CGDisplayScreenSize, CGMainDisplayID};

#[derive(Clone, Debug)]
pub struct DisplayGeom {
    pub name: String,
    /// Active area of the panel in millimetres.
    pub width_mm: f32,
    pub height_mm: f32,
    /// Size in AppKit points (what winit reports, divided by the scale factor).
    pub width_pt: f32,
    pub height_pt: f32,
    pub notch_mm: f32,
    /// Camera lens position in screen coordinates (mm, origin at panel centre, +y up).
    pub camera: Vec2,
    pub source: String,
}

/// Fallback for Mac17,7 (14.2" MacBook Pro): 3024 x 1964 px at 254 ppi.
fn fallback() -> DisplayGeom {
    let (w, h) = (302.4, 196.4);
    DisplayGeom {
        name: "Built-in Liquid Retina XDR (assumed)".into(),
        width_mm: w,
        height_mm: h,
        width_pt: 1512.0,
        height_pt: 982.0,
        notch_mm: 6.4,
        camera: Vec2::new(0.0, h / 2.0 - 3.2),
        source: "built-in defaults for 14\" MacBook Pro".into(),
    }
}

#[cfg(target_os = "macos")]
pub fn builtin_display() -> DisplayGeom {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;

    let Some(mtm) = MainThreadMarker::new() else {
        return fallback();
    };
    let screens = NSScreen::screens(mtm);
    let mut chosen = None;
    for s in screens.iter() {
        let id = s.CGDirectDisplayID();
        if CGDisplayIsBuiltin(id) {
            chosen = Some((s.clone(), id));
            break;
        }
    }
    let (screen, id) = match chosen {
        Some((s, id)) => (s, id),
        None => match NSScreen::mainScreen(mtm) {
            Some(s) => (s, CGMainDisplayID()),
            None => return fallback(),
        },
    };
    let size = CGDisplayScreenSize(id);
    let frame = screen.frame();
    let insets = screen.safeAreaInsets();
    let (wmm, hmm) = (size.width as f32, size.height as f32);
    if wmm < 50.0 || hmm < 30.0 {
        return fallback();
    }
    let (wpt, hpt) = (frame.size.width as f32, frame.size.height as f32);
    let notch_mm = insets.top as f32 * wmm / wpt;
    // The lens sits in the middle of the notch; panels without one have it in the bezel.
    let cam_y = if notch_mm > 0.5 { hmm / 2.0 - notch_mm / 2.0 } else { hmm / 2.0 + 4.0 };
    DisplayGeom {
        name: screen.localizedName().to_string(),
        width_mm: wmm,
        height_mm: hmm,
        width_pt: wpt,
        height_pt: hpt,
        notch_mm,
        camera: Vec2::new(0.0, cam_y),
        source: "CGDisplayScreenSize + NSScreen".into(),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn builtin_display() -> DisplayGeom {
    fallback()
}

/// A rectangle on the panel in millimetres (screen coordinates, +y up).
#[derive(Clone, Copy, Debug, Default)]
pub struct MmRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl MmRect {
    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }
}
