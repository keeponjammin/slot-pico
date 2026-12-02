//! What an open floppy shows while slot gets the ports runtime: the disk
//! spins, and a drive's head steps in from the rim, track by track, writing
//! as it goes. Where it has not been yet the disk is still dull. Once all is
//! written it sweeps back out, as a drive does to check what it wrote, while
//! slot unpacks. It is drawn over the open floppy's board.

use crate::bitmaps;
use crate::floppy_cart::FLOPPY_CART_W;
use crate::hud::Millis;
use crate::slot_chrome::ease;
use crate::{CartFace, Draw, TexId};

/// In the floppy's own 300x314 pixels: the middle of the disk, and of its
/// steel hub, which sits a little off it.
const DISK_CENTRE: (f32, f32) = (149.6, 150.6);
const HUB_CENTRE: (f32, f32) = (148.6, 148.6);
const HUB_R: f32 = 38.5;
/// Track 0, at the rim of the recorded band, and the last track, inside it:
/// 39.5 and 20 mm from the middle of a 3.5" disk.
const TRACK_OUT: f32 = 129.0;
const TRACK_IN: f32 = 65.5;
const TRACKS: f32 = 80.0;
/// One turn of the disk. A drive turns five times a second; this reads as
/// turning without a blur.
const SPIN_MS: f32 = 1400.0;
/// The head: its size, and where on it the gap that writes is.
const HEAD_W: u32 = 22;
const HEAD_H: u32 = 18;
const HEAD_GAP: (f32, f32) = (11.0, 9.0);
const ARM_W: f32 = 5.0;

/// The pieces, as they are uploaded.
pub struct FloppyFetchFaces {
    pub matte: CartFace,
    pub inner: CartFace,
    pub hub: CartFace,
    pub head: CartFace,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct FloppyFetchTex {
    pub matte: TexId,
    pub inner: TexId,
    pub hub: TexId,
    pub head: TexId,
}

/// How far the getting is: `written` the download, 0 to 1, and `verified`
/// the unpacking after it.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct FloppyFetchView {
    pub written: f32,
    pub verified: f32,
}

pub fn floppy_fetch_faces() -> FloppyFetchFaces {
    FloppyFetchFaces {
        matte: matte(),
        inner: disk_crop(DISK_CENTRE, TRACK_IN),
        hub: disk_crop(HUB_CENTRE, HUB_R),
        head: head(),
    }
}

/// How far from the middle of the disk the head is, in the floppy's pixels.
/// It steps a track at a time as the download comes in, and glides back
/// out over the unpacking.
pub fn floppy_head_radius(view: FloppyFetchView) -> f32 {
    if view.verified > 0.0 {
        return TRACK_IN + (TRACK_OUT - TRACK_IN) * ease(view.verified.clamp(0.0, 1.0));
    }
    let track = (view.written.clamp(0.0, 1.0) * TRACKS).floor().min(TRACKS - 1.0);
    TRACK_OUT - (TRACK_OUT - TRACK_IN) * track / (TRACKS - 1.0)
}

/// The spinning disk, the band not yet written and the head, over an open
/// floppy's board drawn at `board` (x, y, w, h).
pub fn draw_floppy_fetch(
    board: (f32, f32, f32, f32),
    tex: FloppyFetchTex,
    view: FloppyFetchView,
    now: Millis,
    out: &mut Vec<Draw>,
) {
    let (bx, by, bw, _) = board;
    let k = bw / FLOPPY_CART_W as f32;
    let at = |(x, y): (f32, f32)| (bx + x * k, by + y * k);
    let (cx, cy) = at(DISK_CENTRE);
    let head = floppy_head_radius(view);

    // Not written yet: everything inside the head, down to the last track.
    if view.verified <= 0.0 && view.written < 1.0 {
        let r = head * k;
        out.push(Draw::Tex {
            x: cx - r,
            y: cy - r,
            w: 2.0 * r,
            h: 2.0 * r,
            tex: tex.matte,
            alpha: 1.0,
        });
    }
    // Inside the last track, as it is.
    let r = TRACK_IN * k;
    out.push(Draw::Tex {
        x: cx - r,
        y: cy - r,
        w: 2.0 * r,
        h: 2.0 * r,
        tex: tex.inner,
        alpha: 1.0,
    });
    // The hub turns, and with it the disk.
    let (hx, hy) = at(HUB_CENTRE);
    let r = HUB_R * k;
    let turn = (now as f32 % SPIN_MS) / SPIN_MS * std::f32::consts::TAU;
    out.push(Draw::Turned {
        x: hx - r,
        y: hy - r,
        w: 2.0 * r,
        h: 2.0 * r,
        tex: tex.hub,
        alpha: 1.0,
        turn,
    });
    // The head on its arm, which comes in through the opening at the top.
    let (gx, gy) = (cx, cy - head * k);
    let top = gy - HEAD_GAP.1 * k;
    for (dx, w, shade) in [(0.0, ARM_W, 0.62), (0.0, 1.4, 0.82), (ARM_W - 1.2, 1.2, 0.42)] {
        out.push(Draw::Rect {
            x: gx - ARM_W * k / 2.0 + dx * k,
            y: by,
            w: w * k,
            h: (top - by).max(0.0),
            colour: [shade, shade, shade * 1.03, 1.0],
        });
    }
    out.push(Draw::Tex {
        x: gx - HEAD_GAP.0 * k,
        y: top,
        w: HEAD_W as f32 * k,
        h: HEAD_H as f32 * k,
        tex: tex.head,
        alpha: 1.0,
    });
}

/// A disc of the disk around `centre`, `r` across, square and clear outside.
fn disk_crop(centre: (f32, f32), r: f32) -> CartFace {
    let disk = bitmaps::floppy_disk();
    let side = (2.0 * r).ceil() as u32 + 2;
    let half = side as f32 / 2.0;
    let mut rgba = vec![0u8; (side * side * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
            let cover = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let px = sample(disk, centre.0 + dx, centre.1 + dy);
            let i = ((y * side + x) * 4) as usize;
            rgba[i..i + 3].copy_from_slice(&px[..3]);
            rgba[i + 3] = (f32::from(px[3]) * cover).round() as u8;
        }
    }
    CartFace {
        rgba,
        w: side,
        h: side,
    }
}

/// The disk at (`x`, `y`), between its pixels.
fn sample(disk: &[u8], x: f32, y: f32) -> [u8; 4] {
    let w = crate::floppy_cart::FLOPPY_CART_W as i32;
    let h = crate::floppy_cart::FLOPPY_CART_H as i32;
    let (x, y) = (x - 0.5, y - 0.5);
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: i32, y: i32| {
        let (x, y) = (x.clamp(0, w - 1), y.clamp(0, h - 1));
        let i = ((y * w + x) * 4) as usize;
        [disk[i], disk[i + 1], disk[i + 2], disk[i + 3]]
    };
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
    std::array::from_fn(|i| {
        let top = f32::from(a[i]) * (1.0 - fx) + f32::from(b[i]) * fx;
        let bottom = f32::from(c[i]) * (1.0 - fx) + f32::from(d[i]) * fx;
        (top * (1.0 - fy) + bottom * fy).round() as u8
    })
}

/// The disk where nothing is written yet: a dull haze over it, lighter at
/// its edge, where the head writes.
fn matte() -> CartFace {
    let side = (2.0 * TRACK_OUT).ceil() as u32 + 2;
    let half = side as f32 / 2.0;
    let mut rgba = vec![0u8; (side * side * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
            let d = (dx * dx + dy * dy).sqrt();
            let cover = (TRACK_OUT - d + 0.5).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let edge = ((d / TRACK_OUT - 0.96) / 0.04).clamp(0.0, 1.0);
            let (dull, front) = ([128.0, 112.0, 96.0], [196.0, 180.0, 160.0]);
            let i = ((y * side + x) * 4) as usize;
            for c in 0..3 {
                rgba[i + c] = (dull[c] + (front[c] - dull[c]) * edge).round() as u8;
            }
            rgba[i + 3] = ((0.34 + 0.4 * edge) * cover * 255.0).round() as u8;
        }
    }
    CartFace {
        rgba,
        w: side,
        h: side,
    }
}

/// A drive's head: a steel block, lit along its top, with the dark gap
/// across it that writes.
fn head() -> CartFace {
    let mut rgba = vec![0u8; (HEAD_W * HEAD_H * 4) as usize];
    for y in 0..HEAD_H {
        for x in 0..HEAD_W {
            let edge = x == 0 || y == 0 || x == HEAD_W - 1 || y == HEAD_H - 1;
            let shade = if y == 1 {
                196.0
            } else if (8..=10).contains(&y) && (6..HEAD_W - 6).contains(&x) {
                28.0
            } else {
                120.0 - 40.0 * y as f32 / HEAD_H as f32
            };
            let shade = if edge { shade * 0.55 } else { shade };
            let i = ((y * HEAD_W + x) * 4) as usize;
            rgba[i] = shade as u8;
            rgba[i + 1] = shade as u8;
            rgba[i + 2] = (shade * 1.04).min(255.0) as u8;
            rgba[i + 3] = 255;
        }
    }
    CartFace {
        rgba,
        w: HEAD_W,
        h: HEAD_H,
    }
}
