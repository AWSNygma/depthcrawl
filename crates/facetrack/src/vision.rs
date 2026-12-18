//! Vision face-landmark pipeline shared by the live tracker and `detect_in_image`.

use std::time::Instant;

use anyhow::{Result, anyhow};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{AllocAnyThread, ClassType, msg_send};
use objc2_core_foundation::{CGPoint, CGRect};
use objc2_core_video::CVPixelBuffer;
use objc2_foundation::{NSArray, NSDictionary, NSIndexSet, NSNotFound, NSURL};
use objc2_vision::{
    VNDetectFaceLandmarksRequest, VNDetectFaceRectanglesRequest, VNFaceLandmarkRegion2D,
    VNFaceObservation, VNFaceObservationAccepting, VNImageOption, VNImageRequestHandler, VNRequest,
};

use crate::FaceSample;

/// Where the eye line sits inside Vision's face bounding box (top-left origin,
/// fractions of the box). Used only when no eye landmarks are available.
/// Calibrated against landmark output on testdata/ photos (see README).
const FALLBACK_EYE_Y: f32 = 0.27;
const FALLBACK_EYE_DX: f32 = 0.185; // offset of each eye from box centre, fraction of width

/// Reusable Vision requests. Not thread safe; keep it on one thread/queue.
///
/// Pipeline per image: VNDetectFaceRectanglesRequest (latest revision; gives
/// continuous roll/yaw/pitch) -> keep the largest face (or all faces) -> feed it
/// as `inputFaceObservations` to VNDetectFaceLandmarksRequest so landmarks are
/// only computed for that face and the detector doesn't run twice.
pub(crate) struct FaceDetector {
    rects: Retained<VNDetectFaceRectanglesRequest>,
    rects_arr: Retained<NSArray<VNRequest>>,
    landmarks: Retained<VNDetectFaceLandmarksRequest>,
    landmarks_arr: Retained<NSArray<VNRequest>>,
    pub(crate) revision: usize,
    pub(crate) rects_revision: usize,
}

fn latest_revision(cls: &AnyClass) -> Option<usize> {
    // `supportedRevisions` is a class method declared on VNRequest; the generated
    // binding only exists on VNRequest itself, so message the subclass directly.
    let revs: Retained<NSIndexSet> = unsafe { msg_send![cls, supportedRevisions] };
    let last = revs.lastIndex();
    (last != NSNotFound as usize).then_some(last)
}

impl FaceDetector {
    pub(crate) fn new() -> Self {
        // SAFETY: plain allocation/initialisation of Vision requests.
        let rects = unsafe { VNDetectFaceRectanglesRequest::new() };
        let landmarks = unsafe { VNDetectFaceLandmarksRequest::new() };
        if let Some(r) = latest_revision(VNDetectFaceRectanglesRequest::class()) {
            unsafe { rects.setRevision(r) };
        }
        if let Some(r) = latest_revision(VNDetectFaceLandmarksRequest::class()) {
            unsafe { landmarks.setRevision(r) };
        }
        let (rects_revision, revision) = unsafe { (rects.revision(), landmarks.revision()) };
        let r: &VNRequest = &rects;
        let l: &VNRequest = &landmarks;
        FaceDetector {
            rects_arr: NSArray::from_slice(&[r]),
            landmarks_arr: NSArray::from_slice(&[l]),
            rects,
            landmarks,
            revision,
            rects_revision,
        }
    }

    /// Run on a camera pixel buffer: largest face only. Returns the face (if any)
    /// and the time Vision took in ms.
    pub(crate) fn detect_pixel_buffer(&self, pb: &CVPixelBuffer) -> Result<(Option<FaceSample>, f32)> {
        let t0 = Instant::now();
        let opts = NSDictionary::<VNImageOption, AnyObject>::new();
        // SAFETY: valid pixel buffer; empty options dictionary.
        let handler = unsafe {
            VNImageRequestHandler::initWithCVPixelBuffer_options(VNImageRequestHandler::alloc(), pb, &opts)
        };
        // A regionOfInterest around the previous face was tried and was slower
        // (6.3 vs 5.0 ms median in bench_vision_per_frame), so search the full frame.
        let face = self.run(&handler, true)?.into_iter().next();
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        Ok((face, ms))
    }

    /// Run on an image file: all faces, largest first.
    pub(crate) fn detect_url(&self, url: &NSURL) -> Result<Vec<FaceSample>> {
        let opts = NSDictionary::<VNImageOption, AnyObject>::new();
        let handler =
            unsafe { VNImageRequestHandler::initWithURL_options(VNImageRequestHandler::alloc(), url, &opts) };
        self.run(&handler, false)
    }

    fn run(&self, handler: &VNImageRequestHandler, largest_only: bool) -> Result<Vec<FaceSample>> {
        handler
            .performRequests_error(&self.rects_arr)
            .map_err(|e| anyhow!("Vision face rectangles failed: {}", e.localizedDescription()))?;
        let Some(found) = (unsafe { self.rects.results() }) else {
            return Ok(Vec::new());
        };
        let mut found: Vec<Retained<VNFaceObservation>> = found.iter().collect();
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let area = |o: &VNFaceObservation| {
            let b = unsafe { o.boundingBox() };
            b.size.width * b.size.height
        };
        found.sort_by(|a, b| area(b).total_cmp(&area(a)));
        if largest_only {
            found.truncate(1);
        }
        let refs: Vec<&VNFaceObservation> = found.iter().map(|o| &**o).collect();
        unsafe { self.landmarks.setInputFaceObservations(Some(&NSArray::from_slice(&refs))) };
        let lm_ok = handler.performRequests_error(&self.landmarks_arr);
        if let Err(e) = &lm_ok {
            log::warn!("facetrack: Vision landmarks failed: {}", e.localizedDescription());
        }
        let now = Instant::now();
        let lm: Vec<Retained<VNFaceObservation>> = if lm_ok.is_ok() {
            unsafe { self.landmarks.results() }.map(|r| r.iter().collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        // Landmark results correspond to the input observations; match by bounding
        // box (fall back to the rectangle observation without landmarks).
        let faces = found
            .iter()
            .map(|rect_obs| {
                let bb = unsafe { rect_obs.boundingBox() };
                let with_lm = lm.iter().find(|o| {
                    let b = unsafe { o.boundingBox() };
                    (b.origin.x - bb.origin.x).abs() < 1e-3 && (b.origin.y - bb.origin.y).abs() < 1e-3
                });
                face_from_observations(rect_obs, with_lm.map(|o| &**o), now)
            })
            .collect();
        Ok(faces)
    }
}


/// Vision bounding box (normalized, bottom-left origin) -> top-left origin [x, y, w, h].
fn rect_to_top_left(bb: CGRect) -> [f32; 4] {
    let x = bb.origin.x as f32;
    let w = bb.size.width as f32;
    let h = bb.size.height as f32;
    let y = 1.0 - (bb.origin.y as f32 + h);
    [x, y, w, h]
}

/// Point normalized to the face box (bottom-left origin) -> image coords (top-left origin).
fn box_point_to_image(bb: CGRect, p: CGPoint) -> [f32; 2] {
    let x = bb.origin.x + p.x * bb.size.width;
    let y_bl = bb.origin.y + p.y * bb.size.height;
    [x as f32, (1.0 - y_bl) as f32]
}

fn region_points(region: &VNFaceLandmarkRegion2D) -> &[CGPoint] {
    let n = unsafe { region.pointCount() };
    let ptr = unsafe { region.normalizedPoints() };
    if n == 0 || ptr.is_null() {
        return &[];
    }
    // SAFETY: Vision guarantees `pointCount` points that live as long as `region`.
    unsafe { std::slice::from_raw_parts(ptr, n) }
}

fn region_centroid(region: Option<Retained<VNFaceLandmarkRegion2D>>) -> Option<CGPoint> {
    let region = region?;
    let pts = region_points(&region);
    if pts.is_empty() {
        return None;
    }
    let n = pts.len() as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |(sx, sy), p| (sx + p.x, sy + p.y));
    Some(CGPoint { x: sx / n, y: sy / n })
}

fn num_f32(n: Option<Retained<objc2_foundation::NSNumber>>) -> Option<f32> {
    n.map(|n| n.as_f64() as f32)
}

/// `pose_obs` supplies bbox/pose/confidence (face rectangles request);
/// `lm_obs` supplies landmarks (landmarks request), if it succeeded.
pub(crate) fn face_from_observations(
    pose_obs: &VNFaceObservation,
    lm_obs: Option<&VNFaceObservation>,
    now: Instant,
) -> FaceSample {
    let obs = pose_obs;
    let bb = unsafe { lm_obs.unwrap_or(obs).boundingBox() };
    let face_rect = rect_to_top_left(bb);

    let mut eyes: Option<[[f32; 2]; 2]> = None;
    let mut landmarks_ok = false;
    if let Some(lm) = lm_obs.and_then(|o| unsafe { o.landmarks() }) {
        // Pupils first (single point each), then centroid of the eye contour.
        let a = unsafe { region_centroid(lm.leftPupil()) };
        let b = unsafe { region_centroid(lm.rightPupil()) };
        let (a, b) = match (a, b) {
            (Some(a), Some(b)) => (Some(a), Some(b)),
            _ => unsafe { (region_centroid(lm.leftEye()), region_centroid(lm.rightEye())) },
        };
        if let (Some(a), Some(b)) = (a, b) {
            eyes = Some([box_point_to_image(bb, a), box_point_to_image(bb, b)]);
            landmarks_ok = true;
        }
    }
    let mut eyes = eyes.unwrap_or_else(|| {
        let [x, y, w, h] = face_rect;
        let cx = x + 0.5 * w;
        let ey = y + FALLBACK_EYE_Y * h;
        [[cx - FALLBACK_EYE_DX * w, ey], [cx + FALLBACK_EYE_DX * w, ey]]
    });
    if eyes[0][0] > eyes[1][0] {
        eyes.swap(0, 1);
    }

    FaceSample {
        capture_time: now,
        frame_index: 0,
        eyes,
        face_rect,
        yaw: num_f32(unsafe { obs.yaw() }),
        pitch: num_f32(unsafe { obs.pitch() }),
        roll: num_f32(unsafe { obs.roll() }),
        confidence: unsafe { obs.confidence() },
        landmarks_ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::{CFDictionary, CFRetained};
    use objc2_core_video::{
        CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
        CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
        kCVPixelBufferIOSurfacePropertiesKey, kCVPixelFormatType_32BGRA,
    };
    use objc2_foundation::NSString;

    /// 1280x720 IOSurface-backed BGRA buffer with the portrait pasted in the middle,
    /// mimicking a camera frame.
    fn camera_like_buffer() -> CFRetained<CVPixelBuffer> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/obama_portrait.jpg");
        let face = image::open(path).unwrap().resize(1280, 720, image::imageops::FilterType::Triangle).to_rgba8();
        let mut canvas = image::RgbaImage::from_pixel(1280, 720, image::Rgba([90, 90, 90, 255]));
        image::imageops::overlay(&mut canvas, &face, ((1280 - face.width()) / 2) as i64, 0);
        let key: &NSString = unsafe { &*((kCVPixelBufferIOSurfacePropertiesKey as *const _) as *const NSString) };
        let empty = NSDictionary::<NSString, AnyObject>::new();
        let attrs = NSDictionary::<NSString, AnyObject>::from_slices(&[key], &[&*empty as &AnyObject]);
        let attrs: &CFDictionary = unsafe { &*((&*attrs as *const NSDictionary<NSString, AnyObject>) as *const CFDictionary) };
        let mut out: *mut CVPixelBuffer = std::ptr::null_mut();
        let r = unsafe {
            CVPixelBufferCreate(None, 1280, 720, kCVPixelFormatType_32BGRA, Some(attrs), std::ptr::NonNull::from(&mut out))
        };
        assert_eq!(r, 0);
        let pb = unsafe { CFRetained::from_raw(std::ptr::NonNull::new(out).unwrap()) };
        unsafe { CVPixelBufferLockBaseAddress(&pb, CVPixelBufferLockFlags(0)) };
        let stride = CVPixelBufferGetBytesPerRow(&pb);
        let base = CVPixelBufferGetBaseAddress(&pb) as *mut u8;
        for (y, row) in canvas.rows().enumerate() {
            for (x, p) in row.enumerate() {
                unsafe {
                    let d = base.add(y * stride + x * 4);
                    *d = p[2];
                    *d.add(1) = p[1];
                    *d.add(2) = p[0];
                    *d.add(3) = 255;
                }
            }
        }
        unsafe { CVPixelBufferUnlockBaseAddress(&pb, CVPixelBufferLockFlags(0)) };
        pb
    }

    /// cargo test -p facetrack --release -- --ignored --nocapture bench
    #[test]
    #[ignore]
    fn bench_vision_per_frame() {
        let pb = camera_like_buffer();
        {
            let det = FaceDetector::new();
            for _ in 0..10 {
                det.detect_pixel_buffer(&pb).unwrap(); // warm up
            }
            let mut ms: Vec<f32> = (0..200).map(|_| det.detect_pixel_buffer(&pb).unwrap().1).collect();
            ms.sort_by(f32::total_cmp);
            let face = det.detect_pixel_buffer(&pb).unwrap().0.unwrap();
            println!(
                "vision per frame: median {:.2} ms, p90 {:.2} ms, max {:.2} ms; eyes {:?}",
                ms[100], ms[180], ms[199], face.eyes
            );
        }
    }

    #[test]
    fn pixel_buffer_path_matches_file_path() {
        let pb = camera_like_buffer();
        let det = FaceDetector::new();
        let (f, _) = det.detect_pixel_buffer(&pb).unwrap();
        let f = f.expect("face in synthetic frame");
        assert!(f.landmarks_ok && f.eyes[0][0] < f.eyes[1][0]);
        // Portrait (960x1199) scaled to 576x720 and centred: x' = (352 + x*576)/1280, y' = y.
        let url = NSURL::fileURLWithPath(&NSString::from_str(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/obama_portrait.jpg")));
        let g = &det.detect_url(&url).unwrap()[0];
        for i in 0..2 {
            let ex = (352.0 + g.eyes[i][0] * 576.0) / 1280.0;
            assert!((f.eyes[i][0] - ex).abs() < 0.004, "x {i}: {} vs {}", f.eyes[i][0], ex);
            assert!((f.eyes[i][1] - g.eyes[i][1]).abs() < 0.006, "y {i}: {} vs {}", f.eyes[i][1], g.eyes[i][1]);
        }
    }

}
