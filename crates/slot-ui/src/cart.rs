use slot_store::gb::Class;
pub use slot_store::{clean_label, label_tags};
use slot_store::{Cart, Outline, Platform};

use crate::art;
use crate::bitmaps::{self, Mould};
use crate::board::{BOARD_H, BOARD_W};
use crate::floppy_cart::{
    floppy_cart_mask, put_shutter, FLOPPY_CART_H, FLOPPY_CART_W, FLOPPY_LABEL_H, FLOPPY_LABEL_W,
    FLOPPY_LABEL_X, FLOPPY_LABEL_Y, FLOPPY_SEATED_H,
};
use crate::pico8_cart::{
    pico8_cart_mask, print_strip, PICO8_CART_H, PICO8_CART_W, PICO8_LABEL_H, PICO8_LABEL_W,
    PICO8_LABEL_X, PICO8_LABEL_Y, PICO8_SEATED_H,
};
use crate::shell::{shell_for, Finish, Shell};
use crate::silhouette::{cart_mask, gb_cart_mask, GbShell};
use crate::text;

pub const CART_W: u32 = 360;
pub const CART_H: u32 = (CART_W * SEATED_H + SEATED_W / 2) / SEATED_W;

pub const GB_CART_W: u32 = 312;

pub const GB_CART_H: u32 = (GB_CART_W * GB_SEATED_H + SEATED_W / 2) / SEATED_W;

/// The GBA cart's label box, as drawn in `assets/gba_neutral.png`: x 48..312, y 50..186
/// of 360x212.
pub const fn label_panel(w: u32, h: u32) -> (u32, u32, u32, u32) {
    (
        (w * 133 + 500) / 1000,
        (h * 236 + 500) / 1000,
        (w * 867 + 500) / 1000,
        (h * 877 + 500) / 1000,
    )
}

pub const LABEL_WELL: [u8; 3] = [0x8d, 0x8d, 0x90];

pub const LABEL_X: u32 = label_panel(CART_W, CART_H).0;
pub const LABEL_Y: u32 = label_panel(CART_W, CART_H).1;
pub const LABEL_W: u32 = label_panel(CART_W, CART_H).2 - LABEL_X;
pub const LABEL_H: u32 = label_panel(CART_W, CART_H).3 - LABEL_Y;

pub const GB_LABEL_X: u32 = 44;
pub const GB_LABEL_Y: u32 = 95;
pub const GB_LABEL_W: u32 = 223;
pub const GB_LABEL_H: u32 = 199;

/// The Game Boy Color pak's label box: exactly the flat label well drawn in
/// `assets/gbc_neutral.png`, x 45..267, y 110..308 of 312x337. It is the same 223x199
/// well as the Game Boy's (x 44..266, y 95..293), 1px right and 15px lower.
pub const GBC_LABEL_X: u32 = 45;
pub const GBC_LABEL_Y: u32 = 110;
pub const GBC_LABEL_W: u32 = 223;
pub const GBC_LABEL_H: u32 = 199;

const PAD: u32 = 10;
const MAX_LINES: usize = 3;
const MIN_PX: f32 = 10.0;

pub struct CartFace {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

struct Spec {
    w: u32,
    h: u32,
    label: (u32, u32, u32, u32),
    mask: &'static [u8],
    mould: Mould,
    paint: &'static [u8],
}

/// The shape a cart sits in on the shelf, which decides its board, seats and shadow. A DS card
/// stands in a Game Boy Advance cart's place on the shelf.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum CartShape {
    Gba,
    Gb(GbShell),
    Pico8,
    /// A 3.5" floppy disk, which ports come on.
    Floppy,
}

impl CartShape {
    pub const ALL: [CartShape; 5] = [
        CartShape::Gba,
        CartShape::Gb(GbShell::Notched),
        CartShape::Gb(GbShell::Rounded),
        CartShape::Pico8,
        CartShape::Floppy,
    ];

    /// A cart that stands tall on the shelf, as a pak or a PICO-8 cart does, rather than lying
    /// wide as a GBA cart does.
    pub fn tall(self) -> bool {
        self != CartShape::Gba
    }

    fn shape(self) -> Shape {
        match self {
            CartShape::Gba => Shape::Gba,
            CartShape::Gb(shell) => Shape::Gb(shell),
            CartShape::Pico8 => Shape::Pico8,
            CartShape::Floppy => Shape::Floppy,
        }
    }
}

enum Shape {
    Gba,
    Gb(GbShell),
    Pico8,
    Floppy,
    #[cfg(feature = "nds")]
    Ds,
}

#[cfg(feature = "nds")]
pub const DS_LABEL_X: u32 = 15;
#[cfg(feature = "nds")]
pub const DS_LABEL_Y: u32 = 23;
#[cfg(feature = "nds")]
pub const DS_LABEL_W: u32 = 170;
#[cfg(feature = "nds")]
pub const DS_LABEL_H: u32 = 184;
#[cfg(feature = "nds")]
const DS_LABEL: (u32, u32, u32, u32) = (DS_LABEL_X, DS_LABEL_Y, DS_LABEL_W, DS_LABEL_H);

pub fn folder_gb_shell(cart: &Cart) -> Option<GbShell> {
    match cart.platform {
        Platform::Gba | Platform::Gbav | Platform::Pico8 => None,
        Platform::Ports => None,
        #[cfg(feature = "nds")]
        Platform::Nds => None,
        Platform::Gb | Platform::Gbc => Some(match cart.shell.map(|c| c.outline) {
            Some(Outline::Notched) => GbShell::Notched,
            Some(Outline::Rounded) => GbShell::Rounded,
            _ if cart.platform == Platform::Gbc => GbShell::Rounded,
            _ => GbShell::Notched,
        }),
    }
}

pub fn folder_is_clear(cart: &Cart) -> bool {
    cart.shell
        .is_some_and(|c| c.finish != slot_store::ShellFinish::Solid)
}

pub fn shelf_shape(cart: &Cart) -> (CartShape, bool) {
    let clear = |shell: Option<Shell>| match shell {
        Some(s) => s.finish != Finish::Solid,
        None => folder_is_clear(cart),
    };
    let shell = crate::shell::indexed_shell(cart);
    let outline = cart.shell.map(|c| c.outline);
    let shape = match (cart.platform, outline) {
        (Platform::Gba | Platform::Gbav, _) => CartShape::Gba,
        #[cfg(feature = "nds")]
        (Platform::Nds, _) => CartShape::Gba,
        (Platform::Pico8, _) => CartShape::Pico8,
        (Platform::Ports, _) => CartShape::Floppy,
        (_, Some(Outline::Notched)) => CartShape::Gb(GbShell::Notched),
        (_, Some(Outline::Rounded)) => CartShape::Gb(GbShell::Rounded),
        _ => match slot_store::header_index::peek_gb_header(&cart.rom).flatten() {
            Some(h) if h.class() == Class::ColourOnly => CartShape::Gb(GbShell::Rounded),
            Some(_) => CartShape::Gb(GbShell::Notched),
            None => folder_gb_shell(cart).map_or(CartShape::Gba, CartShape::Gb),
        },
    };
    (shape, clear(shell))
}

/// A cart's shape, read from its header where the shelf's index has not got it yet.
pub fn cart_shape(cart: &Cart) -> CartShape {
    match cart.platform {
        Platform::Pico8 => CartShape::Pico8,
        Platform::Ports => CartShape::Floppy,
        _ => gb_shell_of(cart).map_or(CartShape::Gba, CartShape::Gb),
    }
}

/// The Game Boy pak a cart is, if it is one.
pub fn gb_shell_of(cart: &Cart) -> Option<GbShell> {
    match cart.platform {
        Platform::Gba | Platform::Gbav | Platform::Pico8 => None,
        Platform::Ports => None,
        #[cfg(feature = "nds")]
        Platform::Nds => None,
        Platform::Gb | Platform::Gbc => Some(match cart.shell.map(|c| c.outline) {
            Some(Outline::Notched) => GbShell::Notched,
            Some(Outline::Rounded) => GbShell::Rounded,
            _ => match slot_store::gb::cached_class(&cart.rom) {
                Class::ColourOnly => GbShell::Rounded,
                Class::Original | Class::DualMode => GbShell::Notched,
            },
        }),
    }
}

pub fn label_rect(shape: CartShape) -> (f32, f32, f32, f32) {
    let s = spec(shape.shape());
    let (x, y, w, h) = s.label;
    (
        x as f32 / s.w as f32,
        y as f32 / s.h as f32,
        w as f32 / s.w as f32,
        h as f32 / s.h as f32,
    )
}

fn shape_of(cart: &Cart) -> Shape {
    #[cfg(feature = "nds")]
    if cart.platform == Platform::Nds {
        return Shape::Ds;
    }
    cart_shape(cart).shape()
}

fn spec(shape: Shape) -> Spec {
    match shape {
        Shape::Gba => Spec {
            w: CART_W,
            h: CART_H,
            label: (LABEL_X, LABEL_Y, LABEL_W, LABEL_H),
            mask: cart_mask(),
            mould: Mould::Gba,
            paint: bitmaps::gba_cart(),
        },
        Shape::Gb(shell) => Spec {
            w: GB_CART_W,
            h: GB_CART_H,
            label: match shell {
                GbShell::Notched => (GB_LABEL_X, GB_LABEL_Y, GB_LABEL_W, GB_LABEL_H),
                GbShell::Rounded => (GBC_LABEL_X, GBC_LABEL_Y, GBC_LABEL_W, GBC_LABEL_H),
            },
            mask: gb_cart_mask(shell),
            mould: match shell {
                GbShell::Notched => Mould::Notched,
                GbShell::Rounded => Mould::Rounded,
            },
            paint: match shell {
                GbShell::Notched => bitmaps::gb_cart(),
                GbShell::Rounded => bitmaps::gbc_cart(),
            },
        },
        Shape::Pico8 => Spec {
            w: PICO8_CART_W,
            h: PICO8_CART_H,
            label: (PICO8_LABEL_X, PICO8_LABEL_Y, PICO8_LABEL_W, PICO8_LABEL_H),
            mask: pico8_cart_mask(),
            mould: Mould::Pico8,
            paint: bitmaps::pico8_cart(),
        },
        Shape::Floppy => Spec {
            w: FLOPPY_CART_W,
            h: FLOPPY_CART_H,
            label: (FLOPPY_LABEL_X, FLOPPY_LABEL_Y, FLOPPY_LABEL_W, FLOPPY_LABEL_H),
            mask: floppy_cart_mask(),
            mould: Mould::Floppy,
            paint: bitmaps::floppy_neutral(),
        },
        #[cfg(feature = "nds")]
        Shape::Ds => Spec {
            w: bitmaps::DS_CART_W,
            h: bitmaps::DS_CART_H,
            label: DS_LABEL,
            mask: bitmaps::ds_cart_mask(),
            mould: Mould::Ds,
            paint: bitmaps::ds_cart(),
        },
    }
}

pub const SEATED_W: u32 = 240;
const SEATED_H: u32 = 141;
const GB_SEATED_H: u32 = 259;

pub fn seated_box(platform: Platform) -> (u32, u32) {
    match platform {
        Platform::Gba | Platform::Gbav => (SEATED_W, SEATED_H),
        #[cfg(feature = "nds")]
        Platform::Nds => (
            (SEATED_H * bitmaps::DS_CART_W + bitmaps::DS_CART_H / 2) / bitmaps::DS_CART_H,
            SEATED_H,
        ),
        Platform::Gb | Platform::Gbc => (SEATED_W, GB_SEATED_H),
        // Narrower than the slot, as tall as a pak stands: its own width, from its own shape.
        Platform::Pico8 => (
            (PICO8_SEATED_H * PICO8_CART_W + PICO8_CART_H / 2) / PICO8_CART_H,
            PICO8_SEATED_H,
        ),
        // A floppy stands as a PICO-8 cart does: its own width, from its own shape.
        Platform::Ports => (
            (FLOPPY_SEATED_H * FLOPPY_CART_W + FLOPPY_CART_H / 2) / FLOPPY_CART_H,
            FLOPPY_SEATED_H,
        ),
    }
}

pub fn cart_box(platform: Platform) -> (u32, u32) {
    let s = spec(match platform {
        Platform::Gba | Platform::Gbav => Shape::Gba,
        #[cfg(feature = "nds")]
        Platform::Nds => Shape::Ds,
        Platform::Gb | Platform::Gbc => Shape::Gb(GbShell::Notched),
        Platform::Pico8 => Shape::Pico8,
        Platform::Ports => Shape::Floppy,
    });
    (s.w, s.h)
}

pub fn cart_shadow() -> CartFace {
    shadow(CART_W, CART_H, cart_mask())
}

pub fn gb_cart_shadow(shell: GbShell) -> CartFace {
    shadow(GB_CART_W, GB_CART_H, gb_cart_mask(shell))
}

/// The shadow a cart of `shape` casts as it recedes on the shelf.
pub fn shape_shadow(shape: CartShape) -> CartFace {
    let s = spec(shape.shape());
    shadow(s.w, s.h, s.mask)
}

fn shadow(w: u32, h: u32, mask: &[u8]) -> CartFace {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for cover in mask {
        rgba.extend_from_slice(&[0, 0, 0, *cover]);
    }
    CartFace { rgba, w, h }
}

pub fn cart_face(cart: &Cart) -> CartFace {
    let (lw, lh) = label_size(cart);
    let art = cart.label.as_deref().and_then(|p| art::cover(p, lw, lh));
    cart_face_with(cart, art)
}

pub fn is_clear(cart: &Cart) -> bool {
    shell_for(cart).finish != Finish::Solid
}

/// Whether the shelf draws this cart's coloured interior under its plastic: any clear cart.
pub fn shows_interior(cart: &Cart) -> bool {
    is_clear(cart)
}

/// A floppy's `face` with its shutter slid open, for the slot to show as it
/// goes in. Nothing else opens.
pub fn cart_opened(cart: &Cart, face: &CartFace) -> Option<CartFace> {
    (shelf_shape(cart).0 == CartShape::Floppy)
        .then(|| crate::floppy_cart::floppy_opened(face, &shell_for(cart)))
}

/// The back plastic, with the game's colour blended onto it by the same overlay as the shells, at
/// 80% opacity. A GBA cart uses `gba_interior.png`, a Game Boy pak `gb_interior.png`, and a Game
/// Boy Color pak `gbc_interior.png`. Same size as that cart's board and face.
pub fn cart_interior(cart: &Cart) -> CartFace {
    let colour = shell_for(cart).colour;
    let (src, w, h, mask) = match cart_shape(cart) {
        CartShape::Gba => (bitmaps::gba_interior(), BOARD_W, BOARD_H, None),
        CartShape::Gb(shell) => {
            let s = spec(Shape::Gb(shell));
            let src = match shell {
                GbShell::Notched => bitmaps::gb_interior(),
                GbShell::Rounded => bitmaps::gbc_interior(),
            };
            (src, s.w, s.h, Some(s.mask))
        }
        CartShape::Pico8 => {
            let s = spec(Shape::Pico8);
            (bitmaps::pico8_interior(), s.w, s.h, Some(s.mask))
        }
        CartShape::Floppy => {
            let s = spec(Shape::Floppy);
            (bitmaps::floppy_interior(), s.w, s.h, Some(s.mask))
        }
    };
    let mut rgba = src.to_vec();
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        if let Some(mask) = mask {
            px[3] = ((px[3] as u32 * mask[i] as u32 + 127) / 255) as u8;
        }
        if px[3] == 0 {
            continue;
        }
        for c in 0..3 {
            px[c] = overlay(px[c], colour[c]);
        }
        px[3] = ((u32::from(px[3]) * u32::from(CLEAR_ALPHA) + 127) / 255) as u8;
    }
    CartFace { rgba, w, h }
}

/// The board a clear cart's plastic is drawn over, between the back and front shells. A GBA cart
/// gets `board.png`. A pak gets `gb_board.png`, cut to the notched or rounded outline. A
/// PICO-8 cart gets its own board, `pico8_board.png`, cut to its own outline.
pub fn cart_backing(shape: CartShape) -> CartFace {
    match shape {
        CartShape::Gba => CartFace {
            rgba: bitmaps::board().to_vec(),
            w: BOARD_W,
            h: BOARD_H,
        },
        CartShape::Gb(shell) => gb_backing(bitmaps::gb_board(), shell),
        CartShape::Pico8 => shaped_backing(bitmaps::pico8_board(), CartShape::Pico8),
        // A clear floppy shows its magnetic disk.
        CartShape::Floppy => shaped_backing(bitmaps::floppy_disk(), CartShape::Floppy),
    }
}

pub fn gb_backing(board: &[u8], shell: GbShell) -> CartFace {
    shaped_backing(board, CartShape::Gb(shell))
}

/// `board`, at a tall cart's size, cut to that cart's outline.
pub fn shaped_backing(board: &[u8], shape: CartShape) -> CartFace {
    let s = spec(shape.shape());
    let mut rgba = board.to_vec();
    for (px, cover) in rgba.chunks_exact_mut(4).zip(s.mask) {
        px[3] = ((px[3] as u32 * *cover as u32 + 127) / 255) as u8;
    }
    CartFace {
        rgba,
        w: s.w,
        h: s.h,
    }
}

pub fn label_size(cart: &Cart) -> (u32, u32) {
    let (_, _, lw, lh) = spec(shape_of(cart)).label;
    (lw, lh)
}

pub fn bare_face(cart: &Cart) -> CartFace {
    let s = spec(shape_of(cart));
    let mut face = shell_face_of(&s, &shell_for(cart), true);
    if cart.platform == Platform::Pico8 {
        print_strip(&mut face.rgba, face.w, &label_text(cart));
    }
    clip_to_silhouette(&s, &mut face);
    face
}

pub fn text_label(cart: &Cart, colour: [u8; 3]) -> Vec<u8> {
    generated_label(&spec(shape_of(cart)), &label_text(cart), colour)
}

fn hand_parts(s: &Spec, cart: &Cart) -> Option<(CartFace, crate::hand::Written)> {
    let font = crate::hand::hand_font()?;
    let face = shell_face_of(s, &shell_for(cart), true);
    let (lx, ly, lw, lh) = s.label;
    let c = (((ly + lh / 2) * s.w + lx + lw / 2) * 4) as usize;
    let recess = [face.rgba[c], face.rgba[c + 1], face.rgba[c + 2]];
    let written = font.write(&label_text(cart), &cart.tags, &cart.stem, lw, lh, recess);
    Some((face, written))
}

fn ink_rgba(colour: [u8; 3], coverage: &[u8]) -> Vec<u8> {
    coverage
        .iter()
        .flat_map(|a| [colour[0], colour[1], colour[2], *a])
        .collect()
}

/// A PICO-8 cart's title is printed on its strip, so nothing is written on it by hand.
fn printed(cart: &Cart) -> bool {
    cart.platform == Platform::Pico8
}

fn handwritten(s: &Spec, cart: &Cart) -> Option<CartFace> {
    #[cfg(feature = "nds")]
    if cart.platform == Platform::Nds {
        return None;
    }
    if printed(cart) {
        return None;
    }
    let (mut face, written) = hand_parts(s, cart)?;
    paste_ink(s, &mut face, written.colour, &written.ink);
    clip_to_silhouette(s, &mut face);
    Some(face)
}

pub fn writes_by_hand(cart: &Cart) -> bool {
    #[cfg(feature = "nds")]
    if cart.platform == Platform::Nds {
        return false;
    }
    !printed(cart) && cart.label.is_none() && crate::hand::hand_font().is_some()
}

pub struct HandReveal {
    pub blank: CartFace,
    pub ink: [u8; 3],
    pub frames: Vec<(Vec<u8>, [f32; 2])>,
    pub w: u32,
    pub h: u32,
}

pub fn hand_reveal(cart: &Cart, frames: u32) -> Option<HandReveal> {
    let s = spec(shape_of(cart));
    #[cfg(feature = "nds")]
    if cart.platform == Platform::Nds {
        return None;
    }
    if printed(cart) {
        return None;
    }
    let (mut blank, written) = hand_parts(&s, cart)?;
    clip_to_silhouette(&s, &mut blank);
    let frames = crate::hand::reveal(&written, frames)
        .into_iter()
        .map(|(cov, pen)| (ink_rgba(written.colour, &cov), pen))
        .collect();
    Some(HandReveal {
        blank,
        ink: written.colour,
        frames,
        w: written.w,
        h: written.h,
    })
}

pub fn cart_face_with(cart: &Cart, art: Option<Vec<u8>>) -> CartFace {
    let s = spec(shape_of(cart));
    if art.is_none() {
        if let Some(face) = handwritten(&s, cart) {
            return face;
        }
    }
    let mut face = shell_face(&s, &shell_for(cart));
    let label = match art {
        Some(rgba) => rgba,
        #[cfg(feature = "nds")]
        None if cart.platform == Platform::Nds => banner_label(&s, cart),
        None => {
            let title = label_text(cart);
            generated_label(&s, &title, label_colour(&title))
        }
    };
    paste_label(&s, &mut face, &label);
    if cart.platform == Platform::Pico8 {
        print_strip(&mut face.rgba, face.w, &label_text(cart));
    }
    clip_to_silhouette(&s, &mut face);
    face
}

fn clip_to_silhouette(s: &Spec, face: &mut CartFace) {
    for (px, cover) in face.rgba.chunks_exact_mut(4).zip(s.mask) {
        px[3] = ((px[3] as u32 * *cover as u32 + 127) / 255) as u8;
    }
}

pub fn label_colour(title: &str) -> [u8; 3] {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in title.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hsv_to_rgb((h % 360) as f32, 0.52, 0.74)
}

pub fn label_text(cart: &Cart) -> String {
    clean_label(&cart.stem)
}

fn luma(px: &[u8]) -> u32 {
    (px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8
}

fn shade_of(paint: &[u8], w: u32, h: u32, label: (u32, u32, u32, u32)) -> Vec<u32> {
    let (lx, ly, lw, lh) = label;
    let mut sum = 0u64;
    let mut n = 0u64;
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if paint[i + 3] < 128 {
                continue;
            }
            let on_label = (lx..lx + lw).contains(&x) && (ly..ly + lh).contains(&y);
            if on_label {
                continue;
            }
            sum += u64::from(luma(&paint[i..]));
            n += 1;
        }
    }
    let mean = (sum / n.max(1)).max(1) as u32;
    paint
        .chunks_exact(4)
        .map(|px| (luma(px) * 256 / mean).clamp(176, 256))
        .collect()
}

/// The neutral shell asset for a mould: 50% grey plastic with the console name embossed on the
/// shoulder and the grey label box. `clear` makes the see-through variant, which is its own
/// asset with a rim and a sheen. The game's colour is blended on by `overlay`.
pub fn neutral_shell(mould: Mould, clear: bool) -> Vec<u8> {
    let shape = match mould {
        Mould::Gba => Shape::Gba,
        Mould::Notched => Shape::Gb(GbShell::Notched),
        Mould::Rounded => Shape::Gb(GbShell::Rounded),
        Mould::Pico8 => Shape::Pico8,
        Mould::Floppy => Shape::Floppy,
        #[cfg(feature = "nds")]
        Mould::Ds => Shape::Ds,
    };
    let s = spec(shape);
    assert_eq!(
        s.paint.len(),
        (s.w * s.h * 4) as usize,
        "cartridge template is not {}x{}",
        s.w,
        s.h
    );
    let shade = shade_of(s.paint, s.w, s.h, s.label);
    let mut rgba = vec![0u8; (s.w * s.h * 4) as usize];
    let inside = |x: i64, y: i64| {
        (0..i64::from(s.w)).contains(&x)
            && (0..i64::from(s.h)).contains(&y)
            && s.mask[(y * i64::from(s.w) + x) as usize] >= 128
    };
    for (i, (dst, shade)) in rgba.chunks_exact_mut(4).zip(shade).enumerate() {
        let (x, y) = ((i as u32 % s.w) as i64, (i as u32 / s.w) as i64);
        let grey = if clear {
            // Glassy plastic: flat 50% grey body, a darker rim where the walls are thick, and a
            // faint lighter diagonal sheen across the face.
            let rim = (1..=CLEAR_RIM as i64).find(|d| {
                ![(x - d, y), (x + d, y), (x, y - d), (x, y + d)]
                    .iter()
                    .all(|&(px, py)| inside(px, py))
            });
            let sheen = (x + y - i64::from(s.w) / 3).abs() < i64::from(s.w) / 14;
            match (rim, sheen) {
                (Some(_), _) => NEUTRAL - 28,
                (None, true) => NEUTRAL + 24,
                (None, false) => NEUTRAL,
            }
        } else {
            // The mould's shading (256 is unshaded) falls below 50% grey.
            NEUTRAL - ((256 - shade.min(256)) / 2) as u8
        };
        dst.copy_from_slice(&[grey, grey, grey, 255]);
    }
    let mut face = CartFace {
        rgba,
        w: s.w,
        h: s.h,
    };
    clip_to_silhouette(&s, &mut face);
    dress(&s, &mut face.rgba);
    face.rgba
}

fn dress(s: &Spec, rgba: &mut [u8]) {
    let (x0, y0, lw, lh) = s.label;
    for y in y0..y0 + lh {
        for x in x0..x0 + lw {
            let i = ((y * s.w + x) * 4) as usize;
            if rgba[i + 3] == 0 {
                continue;
            }
            rgba[i..i + 3].copy_from_slice(&LABEL_WELL);
        }
    }
    let title = match s.mould {
        Mould::Gba => "GAME BOY ADVANCE",
        Mould::Notched => "GAME BOY",
        Mould::Rounded => "GAME BOY COLOR",
        Mould::Pico8 => "PICO-8",
        // A floppy carries no console's name.
        Mould::Floppy => return,
        #[cfg(feature = "nds")]
        Mould::Ds => "NINTENDO DS",
    };
    stamp_console(rgba, s.w, s.h, title, y0);
}

fn stamp_console(rgba: &mut [u8], w: u32, h: u32, title: &str, label_top: u32) {
    let Some(font) = text::label_font() else {
        return;
    };
    let band = label_top.max(1);
    let layout = text::fit_box(font, title, w as f32 * 0.72, band as f32, 2, 26.0, 9.0);
    let cov = text::coverage(w, band, &layout);
    let mut ink_top = band;
    let mut ink_bottom = 0u32;
    for y in 0..band {
        let row = &cov[(y * w) as usize..(y * w + w) as usize];
        if row.iter().any(|a| *a > 0) {
            ink_top = ink_top.min(y);
            ink_bottom = y;
        }
    }
    if ink_bottom < ink_top {
        return;
    }
    let text_h = ink_bottom - ink_top + 1;
    let dest_top = label_top.saturating_sub(3 + text_h);
    for y in ink_top..=ink_bottom {
        let dy = dest_top + (y - ink_top);
        if dy >= h {
            continue;
        }
        for x in 0..w {
            let a = cov[(y * w + x) as usize] as u32;
            if a == 0 {
                continue;
            }
            let i = ((dy * w + x) * 4) as usize;
            if rgba[i + 3] == 0 {
                continue;
            }
            let base = [rgba[i], rgba[i + 1], rgba[i + 2]];
            let ink = relief(base);
            for c in 0..3 {
                rgba[i + c] = ((ink[c] as u32 * a + base[c] as u32 * (255 - a)) / 255) as u8;
            }
        }
    }
}

/// The embossed name is a darker grey than the plastic around it; the overlay then darkens
/// whatever colour the game sets by the same proportion.
fn relief(px: [u8; 3]) -> [u8; 3] {
    px.map(|c| (c as u32 * 3 / 5) as u8)
}

const CLEAR_RIM: u32 = 5;

/// How much of a clear shell is opaque: 80%.
const CLEAR_ALPHA: u8 = 204;

/// The neutral shell's flat plastic: 50% grey, the level that leaves the game's colour as it is.
const NEUTRAL: u8 = 128;

/// Photoshop's Overlay blend of one channel: the neutral shell is the base layer and the game's
/// colour the blend layer. A base of 50% grey gives the colour exactly, a darker base darkens it
/// toward black and a lighter base lightens it toward white, so the shell's highlights, shadows
/// and embossed console name all follow whatever colour the game sets.
pub(crate) fn overlay(base: u8, colour: u8) -> u8 {
    let (base, colour) = (i32::from(base), i32::from(colour));
    let out = if base >= i32::from(NEUTRAL) {
        colour + ((255 - colour) * (base - i32::from(NEUTRAL)) + 63) / 127
    } else {
        colour - (colour * (i32::from(NEUTRAL) - base) + 64) / i32::from(NEUTRAL)
    };
    out.clamp(0, 255) as u8
}

fn shell_face(s: &Spec, shell: &Shell) -> CartFace {
    shell_face_of(s, shell, false)
}

fn shell_face_of(s: &Spec, shell: &Shell, bare: bool) -> CartFace {
    let clear = shell.finish != Finish::Solid;
    let src = bitmaps::shell_asset(s.mould, clear);
    assert_eq!(
        src.len(),
        (s.w * s.h * 4) as usize,
        "shell bitmap is not {}x{}",
        s.w,
        s.h
    );
    let mut rgba = src.to_vec();
    // The neutral asset is blended with the game's colour everywhere but the label box, which
    // stays the grey of the asset. A clear shell is its own asset with real transparency: what the
    // compositor drew underneath (the board) shows through and stays put while the shell moves.
    let (lx, ly, lw, lh) = s.label;
    // A floppy's label is a paper sticker, there whatever is on it: written on
    // by hand it is still paper, never the plastic under it.
    let paper = s.mould == Mould::Floppy;
    let in_label = |x: u32, y: u32| (lx..lx + lw).contains(&x) && (ly..ly + lh).contains(&y);
    for y in 0..s.h {
        for x in 0..s.w {
            let on_label = (!bare || paper) && in_label(x, y);
            let i = ((y * s.w + x) * 4) as usize;
            if !on_label {
                for c in 0..3 {
                    rgba[i + c] = overlay(rgba[i + c], shell.colour[c]);
                }
            }
            // The asset's own alpha is kept: its transparent corners and sides hold stray RGB
            // (often white), and only the alpha stops that being drawn.
            let own = u32::from(rgba[i + 3]);
            rgba[i + 3] = if on_label {
                255
            } else if clear {
                ((own * u32::from(CLEAR_ALPHA) + 127) / 255) as u8
            } else {
                own as u8
            };
        }
    }
    if shell.finish == Finish::Glitter {
        for y in 0..s.h {
            for x in 0..s.w {
                if !fleck(x, y) || (paper && in_label(x, y)) {
                    continue;
                }
                let i = ((y * s.w + x) * 4) as usize;
                if rgba[i + 3] == 0 {
                    continue;
                }
                let body = [rgba[i], rgba[i + 1], rgba[i + 2]];
                rgba[i..i + 3].copy_from_slice(&lerp(body, [0xff; 3], 100, 255));
                rgba[i + 3] = 255;
            }
        }
    }
    // A floppy's shutter is metal: it goes over the coloured plastic as it is.
    if s.mould == Mould::Floppy {
        put_shutter(&mut rgba);
    }
    CartFace {
        rgba,
        w: s.w,
        h: s.h,
    }
}

/// One pixel of a neutral shell asset, `px`, at (`x`, `y`), painted as
/// `shell_face_of` paints plastic: the shell's colour, see-through if it is
/// clear, and a fleck of glitter where one falls.
pub(crate) fn paint_plastic(shell: &Shell, x: u32, y: u32, px: &mut [u8]) {
    for (p, c) in px[..3].iter_mut().zip(shell.colour) {
        *p = overlay(*p, c);
    }
    if shell.finish != Finish::Solid {
        px[3] = ((u32::from(px[3]) * u32::from(CLEAR_ALPHA) + 127) / 255) as u8;
    }
    if shell.finish == Finish::Glitter && px[3] != 0 && fleck(x, y) {
        let body = [px[0], px[1], px[2]];
        px[..3].copy_from_slice(&lerp(body, [0xff; 3], 100, 255));
        px[3] = 255;
    }
}

fn fleck(x: u32, y: u32) -> bool {
    let mut h = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h.is_multiple_of(100)
}

fn lerp(a: [u8; 3], b: [u8; 3], num: u32, den: u32) -> [u8; 3] {
    let mut out = [0u8; 3];
    for c in 0..3 {
        out[c] = ((a[c] as u32 * (den - num) + b[c] as u32 * num) / den) as u8;
    }
    out
}

fn generated_label(s: &Spec, title: &str, bg: [u8; 3]) -> Vec<u8> {
    let (_, _, lw, lh) = s.label;
    let mut rgba = Vec::with_capacity((lw * lh * 4) as usize);
    for _ in 0..lw * lh {
        rgba.extend_from_slice(&[bg[0], bg[1], bg[2], 255]);
    }

    if let Some(font) = text::label_font() {
        let (max_px, max_h) = match s.mould {
            Mould::Gba => (lh as f32 / (MAX_LINES as f32 * 1.36), f32::INFINITY),
            _ => {
                let room = (lh - 2 * PAD) as f32;
                (room / MAX_LINES as f32, room)
            }
        };
        let layout = text::fit_box(
            font,
            title,
            (lw - 2 * PAD) as f32,
            max_h,
            MAX_LINES,
            max_px,
            MIN_PX,
        );
        text::draw_centred(&mut rgba, lw, lh, &layout, ink(bg));
    }
    rgba
}

#[cfg(feature = "nds")]
fn banner_label(s: &Spec, cart: &Cart) -> Vec<u8> {
    let banner = slot_store::read_banner(&cart.rom);
    let title = banner
        .as_ref()
        .map(|b| b.title.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| label_text(cart));
    let bg = label_colour(&title);
    let (_, _, lw, lh) = s.label;
    let icon_room = lh * 3 / 5;
    let top = Spec {
        label: (0, 0, lw, lh - icon_room),
        ..spec(Shape::Ds)
    };
    let text = generated_label(&top, &title, bg);
    let mut rgba = Vec::with_capacity((lw * lh * 4) as usize);
    for _ in 0..lw * icon_room {
        rgba.extend_from_slice(&[bg[0], bg[1], bg[2], 255]);
    }
    rgba.extend_from_slice(&text);
    if let Some(b) = banner {
        let scale = ((icon_room - PAD) / 32).min((lw - 2 * PAD) / 32).max(1);
        let (x0, y0) = (
            (lw - 32 * scale) / 2,
            (icon_room - 32 * scale) / 2 + PAD / 2,
        );
        for y in 0..32 * scale {
            for x in 0..32 * scale {
                let src = (((y / scale) * 32 + x / scale) * 4) as usize;
                let px = &b.icon_rgba[src..src + 4];
                if px[3] == 0 {
                    continue;
                }
                let dst = (((y0 + y) * lw + x0 + x) * 4) as usize;
                rgba[dst..dst + 4].copy_from_slice(px);
            }
        }
    }
    rgba
}

fn ink(bg: [u8; 3]) -> [u8; 3] {
    let luma = 0.2126 * bg[0] as f32 + 0.7152 * bg[1] as f32 + 0.0722 * bg[2] as f32;
    if luma > 140.0 {
        [0x1a, 0x18, 0x16]
    } else {
        [0xf4, 0xf1, 0xea]
    }
}

fn paste_ink(s: &Spec, face: &mut CartFace, colour: [u8; 3], coverage: &[u8]) {
    paste_label(s, face, &ink_rgba(colour, coverage));
    let (lx, ly, lw, lh) = s.label;
    for y in 0..lh {
        for x in 0..lw {
            let a = coverage[(y * lw + x) as usize] as u32;
            let d = (((y + ly) * s.w + x + lx) * 4 + 3) as usize;
            let under = face.rgba[d] as u32;
            face.rgba[d] = (a + under * (255 - a) / 255).min(255) as u8;
        }
    }
}

fn paste_label(s: &Spec, face: &mut CartFace, label: &[u8]) {
    let (lx, ly, lw, lh) = s.label;
    for y in 0..lh {
        for x in 0..lw {
            let src = ((y * lw + x) * 4) as usize;
            let a = label[src + 3] as u32;
            if a == 0 {
                continue;
            }
            let d = (((y + ly) * s.w + x + lx) * 4) as usize;
            for c in 0..3 {
                face.rgba[d + c] =
                    ((label[src + c] as u32 * a + face.rgba[d + c] as u32 * (255 - a) + 127) / 255)
                        as u8;
            }
        }
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    ]
}
