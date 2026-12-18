//! Head/eye tracking from the built-in MacBook camera (AVFoundation + Vision).
//!
//! See README.md for coordinate, mirroring and timestamp conventions.

mod capture;
mod preview;
mod vision;

use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use block2::RcBlock;
use objc2::rc::autoreleasepool;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeVideo};
use objc2_foundation::{NSString, NSURL};

pub use capture::{ESTIMATED_HFOV_DEG, FaceTracker};

#[derive(Clone, Debug)]
pub struct CameraInfo {
    pub name: String,
    pub unique_id: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Horizontal FOV in degrees of the delivered frame: `activeFormat.videoFieldOfView` when
    /// AVFoundation reports it (> 0), otherwise `ESTIMATED_HFOV_DEG` (see `hfov_estimated`).
    pub hfov_deg: f32,
    /// True when `hfov_deg` is the built-in estimate because AVFoundation reported 0.
    pub hfov_estimated: bool,
    /// True if, after configuration, Center Stage is neither enabled (class-wide) nor active on the device.
    pub center_stage_disabled: bool,
    /// `AVCaptureConnection.videoMirrored` read back after start (expected false).
    pub video_mirrored: bool,
    /// Human-readable description of the active format (dims, pixel format, fps ranges, FOV).
    pub format_description: String,
}

#[derive(Clone, Debug)]
pub struct FaceSample {
    /// When the camera captured the frame (CMSampleBuffer PTS mapped onto the host clock;
    /// falls back to the callback time).
    pub capture_time: Instant,
    pub frame_index: u64,
    /// Eye (pupil) centres in normalized image coords: origin TOP-LEFT, x right, y down, of the RAW,
    /// UNMIRRORED sensor image (as a normal camera would see the user: the user's own right eye
    /// appears on the image's left). Sorted by x (index 0 = smaller x).
    pub eyes: [[f32; 2]; 2],
    /// x, y, w, h normalized, top-left origin, same convention.
    pub face_rect: [f32; 4],
    /// Radians, from VNFaceObservation.
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub roll: Option<f32>,
    pub confidence: f32,
    /// False if pupils/eye contours were unavailable and eyes were estimated from face_rect.
    pub landmarks_ok: bool,
}

/// ~320 px wide downscaled camera image, unmirrored, RGBA8, row-major, top row first.
#[derive(Clone, Debug)]
pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authorization {
    Authorized,
    Denied,
    Restricted,
    NotDetermined,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TrackerStats {
    /// Processed frames per second over the last ~60 frames (0 if no frame for >1 s).
    pub fps: f32,
    /// Vision time per frame (handler + landmark request), exponential moving average, ms.
    pub vision_ms: f32,
    pub frames: u64,
    /// Frames in which a face was found.
    pub faces: u64,
    /// Worst Vision time seen after the first 30 frames (which include model load), ms.
    pub vision_ms_max: f32,
    /// Capture -> delegate callback latency (PTS vs host clock), moving average, ms.
    pub capture_latency_ms: f32,
    /// Frames AVFoundation dropped because the delegate was late.
    pub dropped: u64,
}

pub fn authorization_status() -> Authorization {
    let Some(video) = (unsafe { AVMediaTypeVideo }) else {
        return Authorization::Restricted;
    };
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(video) } {
        AVAuthorizationStatus::Authorized => Authorization::Authorized,
        AVAuthorizationStatus::Denied => Authorization::Denied,
        AVAuthorizationStatus::Restricted => Authorization::Restricted,
        _ => Authorization::NotDetermined,
    }
}

/// Returns true if camera access is (or becomes) authorized. Shows the system
/// prompt when the status is NotDetermined and waits up to `timeout`.
pub fn request_access_blocking(timeout: Duration) -> bool {
    match authorization_status() {
        Authorization::Authorized => return true,
        Authorization::Denied | Authorization::Restricted => return false,
        Authorization::NotDetermined => {}
    }
    let Some(video) = (unsafe { AVMediaTypeVideo }) else {
        return false;
    };
    let (tx, rx) = crossbeam_channel::bounded::<bool>(1);
    let block = RcBlock::new(move |granted: Bool| {
        let _ = tx.try_send(granted.as_bool());
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &block) };
    match rx.recv_timeout(timeout) {
        Ok(g) => g,
        Err(_) => authorization_status() == Authorization::Authorized,
    }
}

/// For offline testing: run the same Vision landmark pipeline on an image file.
/// Same coordinate conventions as `FaceSample` (top-left origin, image as stored).
/// Faces are sorted largest first; `frame_index` is the face's rank.
pub fn detect_in_image(path: &std::path::Path) -> Result<Vec<FaceSample>> {
    let path = path.canonicalize().map_err(|e| anyhow!("{}: {e}", path.display()))?;
    let s = path.to_str().ok_or_else(|| anyhow!("non-UTF8 path"))?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(s));
        let det = vision::FaceDetector::new();
        log::info!("facetrack: Vision face rectangles rev {}, landmarks rev {}", det.rects_revision, det.revision);
        let mut faces = det.detect_url(&url)?;
        for (i, f) in faces.iter_mut().enumerate() {
            f.frame_index = i as u64;
        }
        Ok(faces)
    })
}
