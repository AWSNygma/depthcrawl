# facetrack

Head/eye tracking from the built-in MacBook camera for head-coupled perspective.
AVFoundation capture → Vision face rectangles (rev 3, for pose) → Vision face
landmarks (rev 3, pupils) on the largest face. Pure Rust via `objc2`.

```rust
let tracker = facetrack::FaceTracker::start()?;      // prompts for camera access if needed
let info = tracker.camera_info();                     // resolution, fps, hfov_deg, ...
for s in tracker.receiver() { /* Option<FaceSample> per processed frame */ }
```

Examples (run from the workspace root):

```
cargo run -p facetrack --example detect -- crates/facetrack/testdata/obama_portrait.jpg /tmp/annotated.png
cargo run -p facetrack --example track -- 5        # writes /tmp/facetrack_preview*.png, /tmp/facetrack_full.png
cargo test -p facetrack                            # convention tests on testdata/
cargo test -p facetrack --release --lib -- --ignored --nocapture bench   # Vision ms/frame
```

## Coordinate system

All positions (`FaceSample::eyes`, `face_rect`, and the image passed to
`detect_in_image`) are **normalized [0,1] image coordinates, origin top-left,
x right, y down**, of the image exactly as stored in memory (row 0 = top row).

- Vision reports boxes with a bottom-left origin, and landmark points
  normalized to the face box. We convert: `x = bb.x + p.x*bb.w`,
  `y = 1 - (bb.y + p.y*bb.h)`; `face_rect = [bb.x, 1-bb.y-bb.h, bb.w, bb.h]`.
- `eyes` is sorted by x (`eyes[0]` has the smaller x). In the unmirrored camera image
  that is the user's **right** eye. Vision's own `leftPupil`/`rightPupil` labels are
  not used for ordering.
- Eye source, in order: `leftPupil`/`rightPupil`; else the centroid of the
  `leftEye`/`rightEye` contours (both give `landmarks_ok = true`); else an estimate
  from `face_rect` (eye line at 0.27·h from the top, ±0.185·w from centre, calibrated
  on the test portraits), with `landmarks_ok = false`.
- `yaw`/`pitch`/`roll` are radians, exactly as `VNFaceObservation` reports them (from
  the face-rectangles rev 3 request, which gives continuous values; the landmarks
  request alone returns 0 or quantized values and no pitch).

Verified by `tests/conventions.rs` and `src/vision.rs` tests: markers drawn at the
returned coordinates land on the pupils of `testdata/obama_portrait.jpg`
(about 427,203 px and 527,203 px in the 960×1199 image). A horizontally flipped copy
gives `x → 1−x`. Padding 300 px on top moves eyes down by 300 px. A synthetic
1280×720 BGRA `CVPixelBuffer` (the live path) matches the file path.

## Mirroring

Frames are the **raw, unmirrored** camera image, as a normal camera would see you.
Your right eye appears on the image's left, and text in the room reads correctly.

- On the capture connection we set `automaticallyAdjustsVideoMirroring = false` and
  `videoMirrored = false`, and leave rotation at 0°. The defaults we observed on this
  Mac were already `autoAdjust=false, mirrored=false, rotation=0`. The values are
  read back into `CameraInfo::video_mirrored`, and a warning is logged if mirroring is
  still on.
- **How this was checked:** full-resolution frames from `FaceTracker::snapshot` (the
  same buffers Vision sees) were inspected. A "FedEx" bag and the text on a
  "U.S.S. ENTERPRISE NCC-1701-D" T-shirt read left-to-right in the 1280×720 and
  1552×1552 frames, so the image is not mirrored. The 320 px preview is a straight
  downscale of the same buffer, with no flip.
- A mirror-style UI ("selfie view") should flip x itself: `x' = 1 - x`.

## Center Stage

The camera ("MacBook Pro Camera", a 12 MP Center Stage camera) supports Center Stage
in every format. Before the session starts we set the class properties
`AVCaptureDevice.centerStageControlMode = .app` and then `centerStageEnabled = false`.
Afterwards we check `isCenterStageEnabled == false` and
`device.isCenterStageActive == false`, which gives `CameraInfo::center_stage_disabled`.
The control mode is process-wide and is not restored on `stop()`. While the app runs,
the Control Center toggle is greyed out.

## Device and format

- The device comes from `AVCaptureDeviceDiscoverySession` with
  `BuiltInWideAngleCamera` only. Continuity cameras (`isContinuityCamera`) and
  non-built-in types are rejected, and a name containing "MacBook" is preferred.
  All devices (built-in, external, Continuity, Desk View) are logged.
- Format: 1280×720 or 1920×1080 with the highest max frame rate, ties broken by
  wider FOV and then smaller size. On this Mac every format tops out at **30 fps**
  (ranges 15–30), so you get 1280×720 at 30 fps, locked with min = max frame
  duration = 1/30 s. The device stays locked from `setActiveFormat` until after
  `startRunning`, so the session preset can't override the format.
- Output is `kCVPixelFormatType_32BGRA` with `alwaysDiscardsLateVideoFrames = true`.
  The delegate (`define_class!`) runs on a dedicated serial dispatch queue, and each
  frame is wrapped in an autorelease pool.
- `FACETRACK_FORMAT=WxH` (environment variable) forces a capture size. It is for
  diagnostics only.

## Field of view (`CameraInfo::hfov_deg`)

AVFoundation reports `activeFormat.videoFieldOfView = 0` (and
`geometricDistortionCorrectedVideoFieldOfView = 0`) for every format of this
camera. When the reported value is > 0 it is used. Otherwise `hfov_deg =
ESTIMATED_HFOV_DEG = 65.0` and `hfov_estimated = true`.

How the 65° was obtained:

- Image registration (normalized cross-correlation on the static part of the room)
  showed that 1280×720, 1920×1080, 1760×1328 and 1552×1552 all cover **the same
  horizontal extent**, and each is a vertically centred crop. 1080p is exactly 1.5×
  720p. So one horizontal FOV applies to all landscape formats.
- The frames are rectilinear: room edges 450+ px from the centre fit straight
  lines to within 0.2–0.4 px RMS.
- Vanishing points of orthogonal room edges in a 1552×1552 frame (left-wall crown
  molding and window top, back-wall molding, window and corner verticals), with the
  principal point at the image centre, give f ≈ 1120–1310 px. That is an hfov of
  61–69°, with a mean of ~65°. Expect about ±5°.
- The ISP attaches undocumented metadata to every buffer (logged once at start as
  `sensor geometry`). It includes `OriginalCameraIntrinsicMatrix` fx = 1503.3 px for
  the 3040×2880 raw sensor, `FocalLenIn35mmFilm` = 15.5 mm (≈108° diagonal for the
  full sensor) and `PinholeCameraFocalLength` = 1365.4. These describe the full
  ultra-wide sensor. The Center Stage framing crop that follows is not described, so
  they can't give the output FOV directly.

For accurate geometry, calibrate once with a physical measurement. For example, sit at
a measured distance D from the camera, move sideways a measured distance, and compare
the change in eye x with `atan`. If you do, override `hfov_deg` in the app.

## Timestamps

`capture_time` is the frame's `CMSampleBuffer` presentation timestamp. It is
converted to the host clock with `CMSyncConvertTime(pts, session.synchronizationClock,
CMClockGetHostTimeClock())`, then mapped to an `Instant` as
`now − (host_now − pts_host)`. If the PTS is invalid or the age is outside [0, 1) s,
it falls back to the callback time.
`TrackerStats::capture_latency_ms` is the moving average of that age. We measured
about 50–80 ms from PTS to delegate callback, and the ISP's own
`com.apple.cmio...deliver_time` attachment shows the same order of delay.

## Performance (M5 Max, macOS 26)

- Vision per frame (handler, face rectangles and landmarks for one face): median
  **5.0 ms**, p90 5.9 ms in the offline benchmark. Live, 5–17 ms per frame,
  depending on system load and face size; the first frames take 30–60 ms while
  Vision loads its models.
- The camera's 30 fps is sustained with 0 dropped frames.
- A `regionOfInterest` around the previous face was tried and was slower
  (6.3 ms vs 5.0 ms median), so the full frame is searched each time.
- Preview: 2×2 box-sampled 320×180 RGBA, built every frame (well under 1 ms).

## Permissions

`authorization_status()` and `request_access_blocking(timeout)` wrap
`AVCaptureDevice authorizationStatusForMediaType:` and
`requestAccessForMediaType:completionHandler:`. `FaceTracker::start()` asks for access
itself (60 s timeout) when the status is NotDetermined. The app bundle needs
`NSCameraUsageDescription`. Binaries run from a terminal inherit the terminal's
camera permission.

## Test data

`testdata/obama_portrait.jpg` and `testdata/biden_portrait.jpg` are official White
House portraits, which are in the public domain. They come from Wikimedia Commons
(`File:President_Barack_Obama.jpg`, Pete Souza, and
`File:Joe_Biden_presidential_portrait.jpg`, Adam Schultz), downscaled to 960 px wide.
