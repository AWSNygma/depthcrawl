//! Live tracking smoke test.
//!
//! RUST_LOG=info cargo run -p facetrack --example track [seconds]
//!
//! Prints CameraInfo, samples and stats, then writes the latest preview frame to
//! /tmp/facetrack_preview.png (raw) and /tmp/facetrack_preview_marked.png (with the
//! latest face rect/eyes drawn in, red = eyes[0], blue = eyes[1]).

use std::time::{Duration, Instant};

use facetrack::{Authorization, FaceTracker};
use image::{Rgba, RgbaImage};

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let secs: f64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(5.0);

    let auth = facetrack::authorization_status();
    println!("camera authorization: {auth:?}");
    if auth == Authorization::NotDetermined {
        println!("requesting camera access (answer the system prompt)...");
        let ok = facetrack::request_access_blocking(Duration::from_secs(60));
        println!("access granted: {ok} (status now {:?})", facetrack::authorization_status());
    }

    let mut tracker = FaceTracker::start()?;
    println!("{:#?}", tracker.camera_info());

    let rx = tracker.receiver();
    let t0 = Instant::now();
    let mut last_stats = Instant::now();
    let mut n = 0u64;
    let mut last_face = None;
    while t0.elapsed().as_secs_f64() < secs {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Some(f)) => {
                if n.is_multiple_of(15) {
                    println!(
                        "#{:5} age {:5.1}ms eyes=[({:.3},{:.3}) ({:.3},{:.3})] rect=[{:.3},{:.3},{:.3},{:.3}] yaw={:+.2?} pitch={:+.2?} roll={:+.2?} conf={:.2} lm={}",
                        f.frame_index,
                        f.capture_time.elapsed().as_secs_f64() * 1e3,
                        f.eyes[0][0], f.eyes[0][1], f.eyes[1][0], f.eyes[1][1],
                        f.face_rect[0], f.face_rect[1], f.face_rect[2], f.face_rect[3],
                        f.yaw, f.pitch, f.roll, f.confidence, f.landmarks_ok
                    );
                }
                last_face = Some(f);
            }
            Ok(None) => {
                if n.is_multiple_of(15) {
                    println!("(no face)");
                }
            }
            Err(_) => println!("(no frame for 500 ms)"),
        }
        n += 1;
        if last_stats.elapsed() >= Duration::from_secs(1) {
            println!("stats: {:?}", tracker.stats());
            last_stats = Instant::now();
        }
    }
    println!("final stats: {:?}", tracker.stats());

    match tracker.preview() {
        Some(p) => {
            let mut img = RgbaImage::from_raw(p.width, p.height, p.rgba).expect("preview size");
            img.save("/tmp/facetrack_preview.png")?;
            if let Some(f) = tracker.latest().or(last_face) {
                mark(&mut img, &f);
            }
            img.save("/tmp/facetrack_preview_marked.png")?;
            println!("preview {}x{} -> /tmp/facetrack_preview.png (+ _marked)", p.width, p.height);
        }
        None => println!("no preview frame received"),
    }
    if let Some(full) = tracker.snapshot(Duration::from_secs(1)) {
        let img = RgbaImage::from_raw(full.width, full.height, full.rgba).expect("snapshot size");
        img.save("/tmp/facetrack_full.png")?;
        println!("full frame {}x{} -> /tmp/facetrack_full.png", full.width, full.height);
    }
    tracker.stop();
    Ok(())
}

fn mark(img: &mut RgbaImage, f: &facetrack::FaceSample) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let [rx, ry, rw, rh] = f.face_rect;
    let (x0, y0, x1, y1) = ((rx * w) as i32, (ry * h) as i32, ((rx + rw) * w) as i32, ((ry + rh) * h) as i32);
    let g = Rgba([0, 255, 0, 255]);
    for x in x0..=x1 {
        put(img, x, y0, g);
        put(img, x, y1, g);
    }
    for y in y0..=y1 {
        put(img, x0, y, g);
        put(img, x1, y, g);
    }
    for (e, c) in f.eyes.iter().zip([Rgba([255, 0, 0, 255]), Rgba([0, 80, 255, 255])]) {
        let (cx, cy) = ((e[0] * w) as i32, (e[1] * h) as i32);
        for d in -3..=3 {
            put(img, cx + d, cy, c);
            put(img, cx, cy + d, c);
        }
    }
}

fn put(img: &mut RgbaImage, x: i32, y: i32, c: Rgba<u8>) {
    if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
        img.put_pixel(x as u32, y as u32, c);
    }
}
