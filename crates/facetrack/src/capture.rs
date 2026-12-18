//! AVFoundation capture session + sample-buffer delegate.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use crossbeam_channel::{Receiver, Sender};
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVCaptureCenterStageControlMode, AVCaptureConnection, AVCaptureDevice,
    AVCaptureDeviceDiscoverySession, AVCaptureDeviceFormat, AVCaptureDeviceInput,
    AVCaptureDevicePosition, AVCaptureDeviceType, AVCaptureDeviceTypeBuiltInWideAngleCamera,
    AVCaptureDeviceTypeContinuityCamera, AVCaptureDeviceTypeDeskViewCamera,
    AVCaptureDeviceTypeExternal, AVCaptureOutput, AVCaptureSession, AVCaptureVideoDataOutput,
    AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaTypeVideo,
};
use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMClock, CMCopyDictionaryOfAttachments, CMFormatDescription, CMSampleBuffer, CMSyncConvertTime, CMTime, CMTimeFlags,
    CMVideoFormatDescriptionGetDimensions,
};
use objc2_core_video::{CVPixelBufferGetHeight, CVPixelBufferGetWidth, kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_32BGRA};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSString};

use crate::preview::{downscale_bgra, full_frame_rgba};
use crate::vision::FaceDetector;
use crate::{
    Authorization, CameraInfo, FaceSample, PreviewFrame, TrackerStats, authorization_status,
    request_access_blocking,
};

const CHANNEL_CAPACITY: usize = 8;

/// Horizontal FOV used when AVFoundation reports 0 (it does for the M5 MacBook Pro
/// "MacBook Pro Camera" in every format). Measured from vanishing points of room
/// edges in a 1552x1552 frame; all landscape formats and the square format share
/// the same horizontal extent. Roughly +-5 deg; see README "Field of view".
pub const ESTIMATED_HFOV_DEG: f32 = 65.0;
const FPS_WINDOW: usize = 60;
const WARMUP_FRAMES: u64 = 30;

// ---------------------------------------------------------------------------
// Shared state between the delegate (capture queue) and the API (any thread)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct StatsInner {
    frames: u64,
    faces: u64,
    dropped: u64,
    vision_ms_ema: f32,
    vision_ms_max: f32,
    latency_ms_ema: f32,
    times: VecDeque<Instant>,
}

pub(crate) struct Shared {
    latest: Mutex<Option<FaceSample>>,
    preview: Mutex<Option<Arc<PreviewFrame>>>,
    /// Pending full-resolution snapshot request (see `FaceTracker::snapshot`).
    snapshot_wanted: AtomicBool,
    snapshot_tx: Sender<PreviewFrame>,
    snapshot_rx: Receiver<PreviewFrame>,
    stats: Mutex<StatsInner>,
    tx: Sender<Option<FaceSample>>,
    /// Session synchronization clock (PTS timebase), set once the session runs.
    sync_clock: Mutex<Option<SendCf<CMClock>>>,
}

/// CoreFoundation objects used here (CMClock) are thread safe; this wrapper
/// just lets them cross into the Mutex.
struct SendCf<T: ?Sized>(Retained<T>);
unsafe impl<T: ?Sized> Send for SendCf<T> {}

fn ema(prev: f32, x: f32, first: bool) -> f32 {
    if first { x } else { prev * 0.9 + x * 0.1 }
}

// ---------------------------------------------------------------------------
// Delegate
// ---------------------------------------------------------------------------

pub(crate) struct DelegateIvars {
    shared: Arc<Shared>,
    detector: RefCell<Option<FaceDetector>>, // created lazily on the capture queue
    frame_index: Cell<u64>,
    host_clock: CFRetained<CMClock>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; we don't implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "FacetrackSampleBufferDelegate"]
    #[ivars = DelegateIvars]
    pub(crate) struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Delegate {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn did_output(
            &self,
            _output: &AVCaptureOutput,
            sample_buffer: &CMSampleBuffer,
            _connection: &AVCaptureConnection,
        ) {
            // Never unwind into AVFoundation.
            let r = std::panic::catch_unwind(AssertUnwindSafe(|| {
                autoreleasepool(|_| self.process(sample_buffer));
            }));
            if r.is_err() {
                log::error!("facetrack: panic in frame callback");
            }
        }

        #[unsafe(method(captureOutput:didDropSampleBuffer:fromConnection:))]
        fn did_drop(
            &self,
            _output: &AVCaptureOutput,
            _sample_buffer: &CMSampleBuffer,
            _connection: &AVCaptureConnection,
        ) {
            if let Ok(mut s) = self.ivars().shared.stats.lock() {
                s.dropped += 1;
            }
        }
    }
);

impl Delegate {
    fn new(shared: Arc<Shared>) -> Retained<Self> {
        let host_clock = unsafe { CMClock::host_time_clock() };
        let this = Self::alloc().set_ivars(DelegateIvars {
            shared,
            detector: RefCell::new(None),
            frame_index: Cell::new(0),
            host_clock,
        });
        unsafe { msg_send![super(this), init] }
    }

    /// Convert the sample's PTS to an `Instant`.
    fn capture_instant(&self, sb: &CMSampleBuffer, now: Instant) -> (Instant, Option<f32>) {
        let iv = self.ivars();
        let pts = unsafe { sb.presentation_time_stamp() };
        if !pts.flags.contains(CMTimeFlags::Valid) {
            return (now, None);
        }
        let host: &CFType = &iv.host_clock;
        let pts_host = match iv.shared.sync_clock.lock().ok().as_deref().and_then(|c| c.as_ref()) {
            Some(SendCf(clk)) => {
                let from: &CFType = clk;
                unsafe { CMSyncConvertTime(pts, from, host) }
            }
            None => pts, // macOS capture PTS are host-clock based by default
        };
        let host_now = unsafe { iv.host_clock.time() };
        let age = unsafe { host_now.seconds() - pts_host.seconds() };
        if age.is_finite() && (0.0..1.0).contains(&age) {
            let d = Duration::from_secs_f64(age);
            (now.checked_sub(d).unwrap_or(now), Some((age * 1000.0) as f32))
        } else {
            (now, None)
        }
    }

    fn process(&self, sb: &CMSampleBuffer) {
        let now = Instant::now();
        let iv = self.ivars();
        let Some(pb) = (unsafe { sb.image_buffer() }) else {
            return;
        };
        let (capture_time, latency_ms) = self.capture_instant(sb, now);
        let idx = iv.frame_index.get();
        if idx == 0 {
            log::info!("facetrack: sensor geometry {:?}", sensor_geometry(sb));
        }
        if idx == 0 && log::log_enabled!(log::Level::Debug) {
            log_attachments("sample buffer", sb);
            log_attachments("pixel buffer", &pb);
        }
        iv.frame_index.set(idx + 1);

        if iv.shared.snapshot_wanted.swap(false, Ordering::AcqRel)
            && let Some(full) = full_frame_rgba(&pb)
        {
            let _ = iv.shared.snapshot_tx.try_send(full);
        }
        // Preview first: cheap (~320x180 samples).
        if let Some(p) = downscale_bgra(&pb)
            && let Ok(mut slot) = iv.shared.preview.lock()
        {
            *slot = Some(Arc::new(p));
        }

        let mut det = iv.detector.borrow_mut();
        let det = det.get_or_insert_with(|| {
            let d = FaceDetector::new();
            log::info!(
                "facetrack: Vision face rectangles rev {}, landmarks rev {} ({}x{} frames)",
                d.rects_revision,
                d.revision,
                CVPixelBufferGetWidth(&pb),
                CVPixelBufferGetHeight(&pb)
            );
            d
        });
        let (sample, vision_ms) = match det.detect_pixel_buffer(&pb) {
            Ok((face, ms)) => {
                let s = face.map(|mut f| {
                    f.capture_time = capture_time;
                    f.frame_index = idx;
                    f
                });
                (s, ms)
            }
            Err(e) => {
                log::warn!("facetrack: {e}");
                (None, 0.0)
            }
        };

        if let Ok(mut s) = iv.shared.stats.lock() {
            let first = s.frames == 0;
            s.frames += 1;
            if sample.is_some() {
                s.faces += 1;
            }
            s.vision_ms_ema = ema(s.vision_ms_ema, vision_ms, first);
            if s.frames > WARMUP_FRAMES {
                // ignore the first frames (Vision model load)
                s.vision_ms_max = s.vision_ms_max.max(vision_ms);
            }
            if let Some(l) = latency_ms {
                s.latency_ms_ema = ema(s.latency_ms_ema, l, s.latency_ms_ema == 0.0);
            }
            s.times.push_back(now);
            while s.times.len() > FPS_WINDOW {
                s.times.pop_front();
            }
        }
        if let Ok(mut l) = iv.shared.latest.lock() {
            *l = sample.clone();
        }
        let _ = iv.shared.tx.try_send(sample); // drop if the consumer is behind
    }
}

fn log_attachments(what: &str, bearer: &CFType) {
    // kCMAttachmentMode_ShouldPropagate = 1
    let d = unsafe { CMCopyDictionaryOfAttachments(None, bearer, 1) };
    match d {
        Some(d) => {
            // SAFETY: CFDictionary and NSDictionary are toll-free bridged.
            let ns: &NSDictionary = unsafe { &*((&*d) as *const CFDictionary as *const NSDictionary) };
            let desc: Retained<NSString> = unsafe { msg_send![ns, description] };
            log::debug!("facetrack: {what} attachments: {desc}");
        }
        None => log::debug!("facetrack: {what} has no attachments"),
    }
}

/// Camera geometry the ISP attaches to every sample buffer (undocumented keys,
/// observed on the M5 MacBook Pro "MacBook Pro Camera").
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SensorGeometry {
    /// fx, fy, cx, cy from `OriginalCameraIntrinsicMatrix`, in pixels of `ref_dims`.
    pub k: Option<[f32; 4]>,
    pub ref_dims: Option<[f32; 2]>,
    pub pinhole_focal_px: Option<f32>,
    pub focal_35mm: Option<f32>,
}

fn dict_get(d: &NSDictionary, key: &str) -> Option<Retained<AnyObject>> {
    let k = NSString::from_str(key);
    unsafe { msg_send![d, objectForKey: &*k] }
}

fn num(o: Option<Retained<AnyObject>>) -> Option<f32> {
    let o = o?;
    // NSNumber or NSString both answer doubleValue.
    let ok: bool = unsafe { msg_send![&*o, respondsToSelector: objc2::sel!(doubleValue)] };
    ok.then(|| unsafe { msg_send![&*o, doubleValue] }).map(|v: f64| v as f32)
}

pub(crate) fn sensor_geometry(sb: &CMSampleBuffer) -> SensorGeometry {
    let mut g = SensorGeometry::default();
    let Some(d) = (unsafe { CMCopyDictionaryOfAttachments(None, sb, 1) }) else {
        return g;
    };
    // SAFETY: CFDictionary and NSDictionary are toll-free bridged.
    let d: &NSDictionary = unsafe { &*((&*d) as *const CFDictionary as *const NSDictionary) };
    if let Some(data) = dict_get(d, "OriginalCameraIntrinsicMatrix") {
        let data: &NSData = unsafe { &*(Retained::as_ptr(&data) as *const NSData) };
        let bytes = data.to_vec();
        if bytes.len() >= 48 {
            // matrix_float3x3: three column vectors of simd_float3 (16-byte stride).
            let f = |i: usize| f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
            g.k = Some([f(0), f(5), f(8), f(9)]);
        }
    }
    if let Some(dims) = dict_get(d, "OriginalCameraIntrinsicMatrixReferenceDimensions") {
        let dims: &NSDictionary = unsafe { &*(Retained::as_ptr(&dims) as *const NSDictionary) };
        if let (Some(w), Some(h)) = (num(dict_get(dims, "Width")), num(dict_get(dims, "Height"))) {
            g.ref_dims = Some([w, h]);
        }
    }
    if let Some(md) = dict_get(d, "MetadataDictionary") {
        let md: &NSDictionary = unsafe { &*(Retained::as_ptr(&md) as *const NSDictionary) };
        g.pinhole_focal_px = num(dict_get(md, "PinholeCameraFocalLength"));
        g.focal_35mm = num(dict_get(md, "FocalLenIn35mmFilm"));
    }
    g
}

// ---------------------------------------------------------------------------
// Device selection & configuration
// ---------------------------------------------------------------------------

fn fourcc(code: u32) -> String {
    code.to_be_bytes().iter().map(|&b| if b.is_ascii_graphic() { b as char } else { '?' }).collect()
}

fn format_dims(f: &AVCaptureDeviceFormat) -> (u32, u32) {
    let desc: Retained<CMFormatDescription> = unsafe { f.formatDescription() };
    let d = unsafe { CMVideoFormatDescriptionGetDimensions(&desc) };
    (d.width.max(0) as u32, d.height.max(0) as u32)
}

fn format_subtype(f: &AVCaptureDeviceFormat) -> String {
    let desc: Retained<CMFormatDescription> = unsafe { f.formatDescription() };
    fourcc(unsafe { desc.media_sub_type() })
}

/// (max fps, min frame duration giving that fps)
fn format_max_fps(f: &AVCaptureDeviceFormat) -> (f64, Option<CMTime>) {
    let mut best = (0.0, None);
    for r in unsafe { f.videoSupportedFrameRateRanges() }.iter() {
        let fps = unsafe { r.maxFrameRate() };
        if fps > best.0 {
            best = (fps, Some(unsafe { r.minFrameDuration() }));
        }
    }
    best
}

fn describe_format(f: &AVCaptureDeviceFormat) -> String {
    let (w, h) = format_dims(f);
    let ranges: Vec<String> = unsafe { f.videoSupportedFrameRateRanges() }
        .iter()
        .map(|r| unsafe { format!("{:.1}-{:.1}", r.minFrameRate(), r.maxFrameRate()) })
        .collect();
    unsafe {
        format!(
            "{}x{} {} fps[{}] hfov {:.2}° centerStage={}",
            w,
            h,
            format_subtype(f),
            ranges.join(","),
            f.videoFieldOfView(),
            f.isCenterStageSupported()
        )
    }
}

fn device_type_name(t: &AVCaptureDeviceType) -> String {
    t.to_string()
}

/// Log every video device we can see and return the built-in one.
fn pick_builtin_camera() -> Result<Retained<AVCaptureDevice>> {
    let video = unsafe { AVMediaTypeVideo }.ok_or_else(|| anyhow!("AVMediaTypeVideo unavailable"))?;

    // 1) Log everything (built-in, external, continuity, desk view).
    let all_types: Retained<NSArray<AVCaptureDeviceType>> = unsafe {
        NSArray::from_slice(&[
            AVCaptureDeviceTypeBuiltInWideAngleCamera,
            AVCaptureDeviceTypeExternal,
            AVCaptureDeviceTypeContinuityCamera,
            AVCaptureDeviceTypeDeskViewCamera,
        ])
    };
    let all = unsafe {
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &all_types,
            Some(video),
            AVCaptureDevicePosition::Unspecified,
        )
    };
    for d in unsafe { all.devices() }.iter() {
        unsafe {
            log::info!(
                "facetrack: video device '{}' type={} continuity={} position={} id={}",
                d.localizedName(),
                device_type_name(&d.deviceType()),
                d.isContinuityCamera(),
                d.position().0,
                d.uniqueID()
            );
        }
    }

    // 2) Only built-in wide-angle cameras are candidates.
    let builtin_types: Retained<NSArray<AVCaptureDeviceType>> =
        unsafe { NSArray::from_slice(&[AVCaptureDeviceTypeBuiltInWideAngleCamera]) };
    let ds = unsafe {
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &builtin_types,
            Some(video),
            AVCaptureDevicePosition::Unspecified,
        )
    };
    let candidates: Vec<Retained<AVCaptureDevice>> = unsafe { ds.devices() }
        .iter()
        .filter(|d| unsafe { !d.isContinuityCamera() })
        .filter(|d| unsafe { d.deviceType().isEqualToString(AVCaptureDeviceTypeBuiltInWideAngleCamera) })
        .collect();
    let chosen = candidates
        .iter()
        .find(|d| unsafe { d.localizedName() }.to_string().contains("MacBook"))
        .or(candidates.first())
        .cloned()
        .ok_or_else(|| anyhow!("no built-in (non-Continuity) camera found"))?;
    log::info!("facetrack: selected '{}'", unsafe { chosen.localizedName() });
    Ok(chosen)
}

/// Pick 1280x720 or 1920x1080 with the highest frame rate; ties -> wider FOV, then smaller.
/// `FACETRACK_FORMAT=WxH` forces a specific capture size (diagnostics only).
fn size_override() -> Option<(u32, u32)> {
    let v = std::env::var("FACETRACK_FORMAT").ok()?;
    let (w, h) = v.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn pick_format(
    device: &AVCaptureDevice,
    force: Option<(u32, u32)>,
) -> Option<(Retained<AVCaptureDeviceFormat>, CMTime, f64)> {
    type Candidate = (Retained<AVCaptureDeviceFormat>, CMTime, f64, (i64, i64, i64));
    let mut best: Option<Candidate> = None;
    let formats = unsafe { device.formats() };
    for f in formats.iter() {
        log::info!("facetrack:   format {}", describe_format(&f));
    }
    for pass in 0..2 {
        for f in formats.iter() {
            let (w, h) = format_dims(&f);
            let ok = if let Some(force) = force {
                (w, h) == force
            } else if pass == 0 {
                matches!((w, h), (1280, 720) | (1920, 1080))
            } else {
                (640..=1920).contains(&w)
            };
            if !ok {
                continue;
            }
            let (fps, Some(dur)) = format_max_fps(&f) else { continue };
            let fov = unsafe { f.videoFieldOfView() };
            let key = ((fps.round()) as i64, (fov * 100.0) as i64, -((w * h) as i64));
            if best.as_ref().is_none_or(|b| key > b.3) {
                best = Some((f.clone(), dur, fps, key));
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|(f, d, fps, _)| (f, d, fps))
}

fn catch_ns<R>(what: &str, f: impl FnOnce() -> R) -> Option<R> {
    match objc2::exception::catch(AssertUnwindSafe(f)) {
        Ok(r) => Some(r),
        Err(e) => {
            let msg = e.map(|e| format!("{e:?}")).unwrap_or_else(|| "nil exception".into());
            log::warn!("facetrack: {what} threw NSException: {msg}");
            None
        }
    }
}

/// Disable Center Stage (class-level, process wide). Returns true if, afterwards,
/// the app owns the control and it is off.
fn disable_center_stage() -> bool {
    unsafe {
        log::info!(
            "facetrack: Center Stage before: mode={} enabled={}",
            AVCaptureDevice::centerStageControlMode().0,
            AVCaptureDevice::isCenterStageEnabled()
        );
    }
    catch_ns("setCenterStageControlMode(App)", || unsafe {
        AVCaptureDevice::setCenterStageControlMode(AVCaptureCenterStageControlMode::App)
    });
    catch_ns("setCenterStageEnabled(false)", || unsafe { AVCaptureDevice::setCenterStageEnabled(false) });
    let (mode, enabled) =
        unsafe { (AVCaptureDevice::centerStageControlMode(), AVCaptureDevice::isCenterStageEnabled()) };
    log::info!("facetrack: Center Stage after: mode={} enabled={}", mode.0, enabled);
    mode == AVCaptureCenterStageControlMode::App && !enabled
}

// ---------------------------------------------------------------------------
// FaceTracker
// ---------------------------------------------------------------------------

/// Main-thread-agnostic handles to the ObjC objects.
struct Objc {
    session: Retained<AVCaptureSession>,
    output: Retained<AVCaptureVideoDataOutput>,
    _delegate: Retained<Delegate>,
    _queue: DispatchRetained<DispatchQueue>,
}
// SAFETY: AVCaptureSession/AVCaptureVideoDataOutput are documented thread-safe for
// start/stop and delegate changes (Apple recommends calling startRunning off the
// main thread). The delegate only touches its ivars from the serial capture queue.
unsafe impl Send for Objc {}

pub struct FaceTracker {
    objc: Option<Objc>,
    shared: Arc<Shared>,
    rx: Receiver<Option<FaceSample>>,
    info: CameraInfo,
}

impl FaceTracker {
    /// Picks the built-in camera, disables Center Stage and mirroring, chooses a
    /// 720p/1080p format at the highest frame rate and starts the session.
    ///
    /// If camera permission is NotDetermined this triggers the system prompt and
    /// waits up to 60 s for an answer.
    pub fn start() -> Result<FaceTracker> {
        match authorization_status() {
            Authorization::Authorized => {}
            Authorization::NotDetermined => {
                if !request_access_blocking(Duration::from_secs(60)) {
                    bail!("camera access was not granted");
                }
            }
            s => bail!("camera access {s:?}; enable it in System Settings > Privacy & Security > Camera"),
        }

        autoreleasepool(|_| Self::start_inner())
    }

    fn start_inner() -> Result<FaceTracker> {
        let device = pick_builtin_camera()?;
        let cs_ok = disable_center_stage();

        let input = unsafe { AVCaptureDeviceInput::deviceInputWithDevice_error(&device) }
            .map_err(|e| anyhow!("AVCaptureDeviceInput: {}", e.localizedDescription()))?;

        let session = unsafe { AVCaptureSession::new() };
        let output = unsafe { AVCaptureVideoDataOutput::new() };

        // BGRA output
        let key: &CFString = unsafe { kCVPixelBufferPixelFormatTypeKey };
        // SAFETY: CFString and NSString are toll-free bridged.
        let key: &NSString = unsafe { &*(key as *const CFString as *const NSString) };
        let val = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
        let val_obj: &AnyObject = &val;
        let settings = NSDictionary::<NSString, AnyObject>::from_slices(&[key], &[val_obj]);
        catch_ns("setVideoSettings", || unsafe { output.setVideoSettings(Some(&settings)) })
            .context("setVideoSettings failed")?;
        unsafe { output.setAlwaysDiscardsLateVideoFrames(true) };

        let (tx, rx) = crossbeam_channel::bounded(CHANNEL_CAPACITY);
        let (snapshot_tx, snapshot_rx) = crossbeam_channel::bounded(1);
        let shared = Arc::new(Shared {
            latest: Mutex::new(None),
            preview: Mutex::new(None),
            stats: Mutex::new(StatsInner::default()),
            tx,
            sync_clock: Mutex::new(None),
            snapshot_wanted: AtomicBool::new(false),
            snapshot_tx,
            snapshot_rx,
        });
        let delegate = Delegate::new(shared.clone());
        let queue = DispatchQueue::new("facetrack.capture", None); // serial
        unsafe {
            output.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(&*delegate)), Some(&queue))
        };

        unsafe { session.beginConfiguration() };
        if !unsafe { session.canAddInput(&input) } {
            unsafe { session.commitConfiguration() };
            bail!("session cannot add camera input");
        }
        unsafe { session.addInput(&input) };
        if !unsafe { session.canAddOutput(&output) } {
            unsafe { session.commitConfiguration() };
            bail!("session cannot add video data output");
        }
        unsafe { session.addOutput(&output) };

        // Connection: no mirroring, report orientation.
        let video = unsafe { AVMediaTypeVideo }.unwrap();
        if let Some(conn) = unsafe { output.connectionWithMediaType(video) } {
            unsafe {
                log::info!(
                    "facetrack: connection defaults: mirroringSupported={} autoAdjust={} mirrored={} rotation={}°",
                    conn.isVideoMirroringSupported(),
                    conn.automaticallyAdjustsVideoMirroring(),
                    conn.isVideoMirrored(),
                    conn.videoRotationAngle()
                );
            }
            catch_ns("disable mirroring", || unsafe {
                if conn.isVideoMirroringSupported() {
                    conn.setAutomaticallyAdjustsVideoMirroring(false);
                    conn.setVideoMirrored(false);
                }
            });
            unsafe {
                log::info!(
                    "facetrack: cameraIntrinsicMatrixDeliverySupported={}",
                    conn.isCameraIntrinsicMatrixDeliverySupported()
                );
            }
            catch_ns("rotation 0", || unsafe {
                if conn.isVideoRotationAngleSupported(0.0) && conn.videoRotationAngle() != 0.0 {
                    conn.setVideoRotationAngle(0.0);
                }
            });
        } else {
            log::warn!("facetrack: no video connection on output");
        }

        // Format + frame rate. Keep the device locked through startRunning so the
        // session doesn't override the format with its preset.
        let locked = unsafe { device.lockForConfiguration() };
        if let Err(e) = &locked {
            log::warn!("facetrack: lockForConfiguration failed: {}", e.localizedDescription());
        }
        if locked.is_ok() {
            if let Some((fmt, dur, fps)) = pick_format(&device, size_override()) {
                log::info!("facetrack: choosing {} @ {:.1} fps", describe_format(&fmt), fps);
                catch_ns("setActiveFormat", || unsafe { device.setActiveFormat(&fmt) });
                catch_ns("set frame durations", || unsafe {
                    device.setActiveVideoMinFrameDuration(dur);
                    device.setActiveVideoMaxFrameDuration(dur);
                });
            } else {
                log::warn!("facetrack: no suitable format; keeping {}", describe_format(&*unsafe { device.activeFormat() }));
            }
        }
        unsafe { session.commitConfiguration() };

        unsafe { session.startRunning() };
        if locked.is_ok() {
            unsafe { device.unlockForConfiguration() };
        }
        if !unsafe { session.isRunning() } {
            bail!("AVCaptureSession failed to start");
        }
        if let Some(clk) = unsafe { session.synchronizationClock() } {
            *shared.sync_clock.lock().unwrap() = Some(SendCf(clk));
        }

        // Read back what we actually got.
        let fmt = unsafe { device.activeFormat() };
        let (w, h) = format_dims(&fmt);
        let min_d = unsafe { device.activeVideoMinFrameDuration() };
        let fps = if min_d.value > 0 { min_d.timescale as f64 / min_d.value as f64 } else { 0.0 };
        let cs_active = unsafe { device.isCenterStageActive() };
        let cs_enabled = unsafe { AVCaptureDevice::isCenterStageEnabled() };
        let conn = unsafe { output.connectionWithMediaType(video) };
        let mirrored = conn.as_ref().map(|c| unsafe { c.isVideoMirrored() });
        let rotation = conn.as_ref().map(|c| unsafe { c.videoRotationAngle() });
        log::info!(
            "facetrack: running {}; centerStage enabled={} active={} (disable ok={}); connection mirrored={:?} rotation={:?}",
            describe_format(&fmt),
            cs_enabled,
            cs_active,
            cs_ok,
            mirrored,
            rotation
        );
        if mirrored == Some(true) {
            log::warn!("facetrack: connection is still mirrored; coordinates would be flipped");
        }

        let reported_fov = unsafe { fmt.videoFieldOfView() };
        if reported_fov <= 0.0 {
            log::warn!(
                "facetrack: activeFormat.videoFieldOfView is {reported_fov}; using measured estimate {ESTIMATED_HFOV_DEG}° (see README)"
            );
        }
        let info = CameraInfo {
            name: unsafe { device.localizedName() }.to_string(),
            unique_id: unsafe { device.uniqueID() }.to_string(),
            width: w,
            height: h,
            fps,
            hfov_deg: if reported_fov > 0.0 { reported_fov } else { ESTIMATED_HFOV_DEG },
            hfov_estimated: reported_fov <= 0.0,
            center_stage_disabled: !cs_enabled && !cs_active,
            video_mirrored: mirrored.unwrap_or(false),
            format_description: describe_format(&fmt),
        };

        Ok(FaceTracker {
            objc: Some(Objc { session, output, _delegate: delegate, _queue: queue }),
            shared,
            rx,
            info,
        })
    }

    pub fn camera_info(&self) -> CameraInfo {
        self.info.clone()
    }

    pub fn latest(&self) -> Option<FaceSample> {
        self.shared.latest.lock().ok()?.clone()
    }

    pub fn receiver(&self) -> Receiver<Option<FaceSample>> {
        self.rx.clone()
    }

    pub fn preview(&self) -> Option<PreviewFrame> {
        let p = self.shared.preview.lock().ok()?.clone()?;
        Some((*p).clone())
    }

    /// Full-resolution RGBA copy of the next camera frame (unmirrored, as delivered
    /// to Vision). Meant for calibration/debugging; costs one frame-sized copy.
    pub fn snapshot(&self, timeout: Duration) -> Option<PreviewFrame> {
        while self.shared.snapshot_rx.try_recv().is_ok() {}
        self.shared.snapshot_wanted.store(true, Ordering::Release);
        self.shared.snapshot_rx.recv_timeout(timeout).ok()
    }

    pub fn stats(&self) -> TrackerStats {
        let Ok(s) = self.shared.stats.lock() else {
            return TrackerStats::default();
        };
        let fps = match (s.times.front(), s.times.back()) {
            (Some(a), Some(b)) if s.times.len() > 1 => {
                let dt = b.duration_since(*a).as_secs_f32();
                if dt > 0.0 { (s.times.len() - 1) as f32 / dt } else { 0.0 }
            }
            _ => 0.0,
        };
        // If frames stopped arriving, don't keep reporting the old rate.
        let stale = s.times.back().is_none_or(|t| t.elapsed() > Duration::from_secs(1));
        TrackerStats {
            fps: if stale { 0.0 } else { fps },
            vision_ms: s.vision_ms_ema,
            frames: s.frames,
            faces: s.faces,
            vision_ms_max: s.vision_ms_max,
            capture_latency_ms: s.latency_ms_ema,
            dropped: s.dropped,
        }
    }

    pub fn stop(&mut self) {
        if let Some(o) = self.objc.take() {
            unsafe {
                o.session.stopRunning();
                o.output.setSampleBufferDelegate_queue(None, None);
            }
            log::info!("facetrack: session stopped");
        }
    }
}

impl Drop for FaceTracker {
    fn drop(&mut self) {
        self.stop();
    }
}
