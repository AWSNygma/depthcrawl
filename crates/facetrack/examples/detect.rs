//! Run the Vision face pipeline on an image file and print the results.
//!
//! cargo run -p facetrack --example detect -- <image> [annotated_out.png]
//!
//! With an output path, draws the face rect (green) and eyes (red = eyes[0],
//! blue = eyes[1]) into a copy of the image using the normalized top-left
//! coordinates exactly as returned, so a correct overlay proves the convention.

use std::path::PathBuf;

use image::{Rgba, RgbaImage};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().unwrap_or_else(|| "crates/facetrack/testdata/obama_portrait.jpg".into()));
    let out = args.next().map(PathBuf::from);

    let t0 = std::time::Instant::now();
    let faces = facetrack::detect_in_image(&path)?;
    println!("{}: {} face(s) in {:.1} ms", path.display(), faces.len(), t0.elapsed().as_secs_f64() * 1e3);
    for f in &faces {
        println!(
            "  face#{} rect=[{:.4}, {:.4}, {:.4}, {:.4}] eyes=[({:.4}, {:.4}), ({:.4}, {:.4})] landmarks_ok={} conf={:.3} yaw={:?} pitch={:?} roll={:?}",
            f.frame_index,
            f.face_rect[0], f.face_rect[1], f.face_rect[2], f.face_rect[3],
            f.eyes[0][0], f.eyes[0][1], f.eyes[1][0], f.eyes[1][1],
            f.landmarks_ok, f.confidence, f.yaw, f.pitch, f.roll
        );
        let [x, y, w, h] = f.face_rect;
        println!(
            "    eye line at {:.3} of face height from top; eye offsets from centre {:.3} / {:.3} of width; eyes[0].x < eyes[1].x: {}",
            (0.5 * (f.eyes[0][1] + f.eyes[1][1]) - y) / h,
            (f.eyes[0][0] - (x + 0.5 * w)) / w,
            (f.eyes[1][0] - (x + 0.5 * w)) / w,
            f.eyes[0][0] < f.eyes[1][0]
        );
    }

    if let Some(out) = out {
        let mut img = image::open(&path)?.to_rgba8();
        for f in &faces {
            draw_faces(&mut img, f);
        }
        img.save(&out)?;
        println!("annotated -> {}", out.display());
    }
    Ok(())
}

pub fn draw_faces(img: &mut RgbaImage, f: &facetrack::FaceSample) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let [rx, ry, rw, rh] = f.face_rect;
    let green = Rgba([0, 255, 0, 255]);
    let (x0, y0, x1, y1) = ((rx * w) as i32, (ry * h) as i32, ((rx + rw) * w) as i32, ((ry + rh) * h) as i32);
    for x in x0..=x1 {
        put(img, x, y0, green);
        put(img, x, y1, green);
    }
    for y in y0..=y1 {
        put(img, x0, y, green);
        put(img, x1, y, green);
    }
    let r = (img.width().max(img.height()) / 120).max(2) as i32;
    for (eye, col) in f.eyes.iter().zip([Rgba([255, 0, 0, 255]), Rgba([0, 80, 255, 255])]) {
        let (cx, cy) = ((eye[0] * w) as i32, (eye[1] * h) as i32);
        for d in -r..=r {
            put(img, cx + d, cy, col);
            put(img, cx, cy + d, col);
        }
    }
}

fn put(img: &mut RgbaImage, x: i32, y: i32, c: Rgba<u8>) {
    if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
        img.put_pixel(x as u32, y as u32, c);
    }
}
