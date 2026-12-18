//! Coordinate-convention checks on the public-domain portraits in testdata/.

use std::path::{Path, PathBuf};

fn testdata(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata").join(name)
}

fn check_basic(f: &facetrack::FaceSample) {
    let [x, y, w, h] = f.face_rect;
    assert!(f.landmarks_ok, "pupils expected on a frontal portrait");
    assert!(f.eyes[0][0] < f.eyes[1][0], "eyes must be sorted by x");
    for e in f.eyes {
        assert!(e[0] > x && e[0] < x + w, "eye x inside face rect");
        // top-left origin: eyes sit in the upper half of the face box
        assert!(e[1] > y && e[1] < y + 0.5 * h, "eye y in upper half of face rect: {e:?} vs {:?}", f.face_rect);
    }
    assert!(f.yaw.is_some() && f.roll.is_some() && f.pitch.is_some());
}

#[test]
fn portraits_have_sensible_eyes() {
    for name in ["obama_portrait.jpg", "biden_portrait.jpg"] {
        let faces = facetrack::detect_in_image(&testdata(name)).unwrap();
        assert_eq!(faces.len(), 1, "{name}");
        check_basic(&faces[0]);
    }
    // Known pupil positions measured by eye on obama_portrait.jpg (960x1199):
    // image-left pupil ~(427, 203) px, image-right pupil ~(527, 203) px.
    let f = &facetrack::detect_in_image(&testdata("obama_portrait.jpg")).unwrap()[0];
    let px = |e: [f32; 2]| (e[0] * 960.0, e[1] * 1199.0);
    let (l, r) = (px(f.eyes[0]), px(f.eyes[1]));
    assert!((l.0 - 427.0).abs() < 8.0 && (l.1 - 203.0).abs() < 8.0, "{l:?}");
    assert!((r.0 - 527.0).abs() < 8.0 && (r.1 - 203.0).abs() < 8.0, "{r:?}");
}

#[test]
fn flips_map_as_expected() {
    let src = image::open(testdata("obama_portrait.jpg")).unwrap();
    let base = &facetrack::detect_in_image(&testdata("obama_portrait.jpg")).unwrap()[0];
    let dir = std::env::temp_dir();

    // Horizontal mirror: x -> 1 - x, sorted order swaps, y unchanged.
    let hp = dir.join("facetrack_test_hflip.png");
    src.fliph().save(&hp).unwrap();
    let h = &facetrack::detect_in_image(&hp).unwrap()[0];
    check_basic(h);
    assert!((h.eyes[0][0] - (1.0 - base.eyes[1][0])).abs() < 0.01);
    assert!((h.eyes[1][0] - (1.0 - base.eyes[0][0])).abs() < 0.01);
    assert!((h.eyes[0][1] - base.eyes[1][1]).abs() < 0.01);

    // Pad the image at the top: y (top-left origin) must grow by exactly the padding.
    let (w, ht) = (src.width(), src.height());
    let mut padded = image::RgbaImage::from_pixel(w, ht + 300, image::Rgba([128, 128, 128, 255]));
    image::imageops::overlay(&mut padded, &src.to_rgba8(), 0, 300);
    let pp = dir.join("facetrack_test_padtop.png");
    padded.save(&pp).unwrap();
    let p = &facetrack::detect_in_image(&pp).unwrap()[0];
    let to_px = |v: f32, n: u32| v * n as f32;
    let dy = to_px(p.eyes[0][1], ht + 300) - to_px(base.eyes[0][1], ht);
    assert!((dy - 300.0).abs() < 6.0, "top padding moved eyes by {dy}px, expected 300");
}
