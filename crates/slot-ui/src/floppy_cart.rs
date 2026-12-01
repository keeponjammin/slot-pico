//! The 3.5" floppy disk ports come on: a shell slot tints in the shell
//! colour, as it tints carts, with a metal shutter over it that keeps its
//! own colour. The art is in `assets/floppy_*.png`, cut from renders by
//! `tools/floppy_cart.py`.

use crate::bitmaps;

/// A 3.5" disk is 90 by 94 mm.
pub const FLOPPY_CART_W: u32 = 300;
pub const FLOPPY_CART_H: u32 = 314;

/// The paper label, where a port's cover goes.
pub const FLOPPY_LABEL_X: u32 = 33;
pub const FLOPPY_LABEL_Y: u32 = 140;
pub const FLOPPY_LABEL_W: u32 = 235;
pub const FLOPPY_LABEL_H: u32 = 160;

/// How much of the disk shows above the slot once it is in, as tall as a
/// PICO-8 cart stands.
pub const FLOPPY_SEATED_H: u32 = 248;

/// The box a floppy fills on the shelf.
pub const FLOPPY_BOX: (u32, u32) = (300, 282);

/// The disk's outline: the shell's own alpha.
pub fn floppy_silhouette() -> Vec<u8> {
    let rgba = bitmaps::floppy_neutral();
    debug_assert_eq!(rgba.len(), (FLOPPY_CART_W * FLOPPY_CART_H * 4) as usize);
    rgba.iter().skip(3).step_by(4).copied().collect()
}

pub(crate) fn floppy_cart_mask() -> &'static [u8] {
    static MASK: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    MASK.get_or_init(floppy_silhouette)
}

/// How far the shutter slides to the left to open, to the end of its
/// track: its hole then lies over the opening, and the disk shows.
pub const FLOPPY_SHUTTER_SLIDE: f32 = 46.0;

/// The rows the shutter and its track take, down to the shoulder above the
/// label: all an open floppy changes.
const SHUTTER_ROWS: u32 = 112;

/// `face`, a floppy's, with its shutter slid away: the track and the opening
/// in it, which shows what is drawn behind. The label below is untouched,
/// whatever is on it. `shell` is the one `face` was painted in: the plastic
/// takes its colour and its finish, clear or glittery as the rest of it is.
pub(crate) fn floppy_opened(face: &crate::CartFace, shell: &crate::shell::Shell) -> crate::CartFace {
    let mut rgba = face.rgba.clone();
    let open = bitmaps::floppy_open();
    let n = (FLOPPY_CART_W * SHUTTER_ROWS * 4) as usize;
    for (i, (dst, src)) in rgba[..n]
        .chunks_exact_mut(4)
        .zip(open[..n].chunks_exact(4))
        .enumerate()
    {
        dst.copy_from_slice(src);
        let i = i as u32;
        crate::cart::paint_plastic(shell, i % FLOPPY_CART_W, i / FLOPPY_CART_W, dst);
    }
    crate::CartFace {
        rgba,
        w: face.w,
        h: face.h,
    }
}

/// `src` drawn over `dst`, both straight (not premultiplied) alpha.
fn over(dst: &mut [u8], src: &[u8]) {
    let (sa, da) = (u32::from(src[3]), u32::from(dst[3]));
    let out = sa * 255 + da * (255 - sa);
    if out == 0 {
        return;
    }
    for c in 0..3 {
        let mix = u32::from(src[c]) * sa * 255 + u32::from(dst[c]) * da * (255 - sa);
        dst[c] = ((mix + out / 2) / out) as u8;
    }
    dst[3] = ((out + 127) / 255) as u8;
}

/// The shutter alone, drawn over an open floppy at its slide.
pub fn floppy_shutter_face() -> crate::CartFace {
    crate::CartFace {
        rgba: bitmaps::floppy_shutter().to_vec(),
        w: FLOPPY_CART_W,
        h: FLOPPY_CART_H,
    }
}

/// Lays the metal shutter over a floppy's tinted shell. It is metal, so it
/// keeps its own colour whatever the shell's.
pub fn put_shutter(rgba: &mut [u8]) {
    let shutter = bitmaps::floppy_shutter();
    for (dst, src) in rgba.chunks_exact_mut(4).zip(shutter.chunks_exact(4)) {
        let a = u32::from(src[3]);
        if a == 0 {
            continue;
        }
        for c in 0..3 {
            dst[c] = ((u32::from(src[c]) * a + u32::from(dst[c]) * (255 - a) + 127) / 255) as u8;
        }
        dst[3] = dst[3].max(src[3]);
    }
}

/// An open floppy: its bottom half in the shell colour, the magnetic disk
/// lying in it. What shows when it opens, as a cart shows its board.
/// The plastic takes the shell's finish, so a clear floppy's bottom half is as
/// see-through as its top; the disk lies in it as it is.
pub(crate) fn floppy_board(shell: &crate::shell::Shell) -> crate::CartFace {
    let mut rgba = bitmaps::floppy_interior().to_vec();
    let disk = bitmaps::floppy_disk();
    for (i, ((dst, src), cover)) in rgba
        .chunks_exact_mut(4)
        .zip(disk.chunks_exact(4))
        .zip(floppy_cart_mask())
        .enumerate()
    {
        let i = i as u32;
        crate::cart::paint_plastic(shell, i % FLOPPY_CART_W, i / FLOPPY_CART_W, dst);
        dst[3] = ((u32::from(dst[3]) * u32::from(*cover) + 127) / 255) as u8;
        over(dst, src);
    }
    crate::CartFace {
        rgba,
        w: FLOPPY_CART_W,
        h: FLOPPY_CART_H,
    }
}
