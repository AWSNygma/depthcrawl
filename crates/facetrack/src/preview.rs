//! Cheap BGRA -> small RGBA downscale for UI previews.

use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};

use crate::PreviewFrame;

pub(crate) const PREVIEW_WIDTH: u32 = 320;

/// Downscale a BGRA buffer to `PREVIEW_WIDTH` wide RGBA using a 2x2 box sample
/// around each nearest-neighbour source position. No mirroring is applied.
pub(crate) fn downscale_bgra(pb: &CVPixelBuffer) -> Option<PreviewFrame> {
    if CVPixelBufferGetPixelFormatType(pb) != kCVPixelFormatType_32BGRA {
        return None;
    }
    let lock = CVPixelBufferLockFlags::ReadOnly;
    if unsafe { CVPixelBufferLockBaseAddress(pb, lock) } != 0 {
        return None;
    }
    let out = (|| {
        let sw = CVPixelBufferGetWidth(pb);
        let sh = CVPixelBufferGetHeight(pb);
        let stride = CVPixelBufferGetBytesPerRow(pb);
        let base = CVPixelBufferGetBaseAddress(pb) as *const u8;
        if base.is_null() || sw < 2 || sh < 2 {
            return None;
        }
        // SAFETY: base address is locked and valid for stride*height bytes.
        let src = unsafe { std::slice::from_raw_parts(base, stride * sh) };
        Some(downscale_slice(src, sw, sh, stride, PREVIEW_WIDTH as usize))
    })();
    unsafe { CVPixelBufferUnlockBaseAddress(pb, lock) };
    out
}

/// Full-resolution BGRA -> RGBA copy.
pub(crate) fn full_frame_rgba(pb: &CVPixelBuffer) -> Option<PreviewFrame> {
    if CVPixelBufferGetPixelFormatType(pb) != kCVPixelFormatType_32BGRA {
        return None;
    }
    let lock = CVPixelBufferLockFlags::ReadOnly;
    if unsafe { CVPixelBufferLockBaseAddress(pb, lock) } != 0 {
        return None;
    }
    let w = CVPixelBufferGetWidth(pb);
    let h = CVPixelBufferGetHeight(pb);
    let stride = CVPixelBufferGetBytesPerRow(pb);
    let base = CVPixelBufferGetBaseAddress(pb) as *const u8;
    let out = (!base.is_null()).then(|| {
        // SAFETY: base address is locked and valid for stride*height bytes.
        let src = unsafe { std::slice::from_raw_parts(base, stride * h) };
        let mut rgba = Vec::with_capacity(w * h * 4);
        for row in src.chunks_exact(stride).take(h) {
            for px in row[..w * 4].as_chunks::<4>().0 {
                rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
            }
        }
        PreviewFrame { width: w as u32, height: h as u32, rgba }
    });
    unsafe { CVPixelBufferUnlockBaseAddress(pb, lock) };
    out
}

pub(crate) fn downscale_slice(src: &[u8], sw: usize, sh: usize, stride: usize, dw: usize) -> PreviewFrame {
    let dw = dw.min(sw).max(1);
    let dh = ((sh * dw + sw / 2) / sw).max(1);
    let mut rgba = vec![0u8; dw * dh * 4];
    for dy in 0..dh {
        let sy = (dy * sh / dh).min(sh - 2);
        let r0 = sy * stride;
        let r1 = r0 + stride;
        for dx in 0..dw {
            let sx = (dx * sw / dw).min(sw - 2) * 4;
            let o = (dy * dw + dx) * 4;
            for c in 0..3 {
                let s = src[r0 + sx + c] as u32
                    + src[r0 + sx + 4 + c] as u32
                    + src[r1 + sx + c] as u32
                    + src[r1 + sx + 4 + c] as u32;
                // BGRA -> RGBA: channel c (B,G,R) goes to 2-c.
                rgba[o + 2 - c] = ((s + 2) / 4) as u8;
            }
            rgba[o + 3] = 255;
        }
    }
    PreviewFrame { width: dw as u32, height: dh as u32, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downscale_keeps_orientation_and_swizzles() {
        // 8x4 BGRA image: left half pure blue, right half pure red; top row green marker.
        let (w, h) = (8usize, 4usize);
        let stride = w * 4 + 16; // padded rows like CVPixelBuffer
        let mut src = vec![0u8; stride * h];
        for y in 0..h {
            for x in 0..w {
                let p = y * stride + x * 4;
                let bgra = if x < w / 2 { [255, 0, 0, 255] } else { [0, 0, 255, 255] };
                src[p..p + 4].copy_from_slice(&bgra);
            }
        }
        let f = downscale_slice(&src, w, h, stride, 4);
        assert_eq!((f.width, f.height), (4, 2));
        // left pixel is blue (RGBA 0,0,255), right pixel is red (255,0,0)
        assert_eq!(&f.rgba[0..4], &[0, 0, 255, 255]);
        let last = ((f.width - 1) * 4) as usize;
        assert_eq!(&f.rgba[last..last + 4], &[255, 0, 0, 255]);
    }
}
