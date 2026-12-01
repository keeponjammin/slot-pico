//! Ports come on 3.5" floppy disks.

use slot_store::{Cart, Outline, Platform, ShellChoice, ShellFinish};
use slot_ui::{
    board_face, cart_box, cart_face_with, cart_opened, label_size, shelf_shape, shutter_open,
    CartShape, FLOPPY_CART_H, FLOPPY_CART_W, FLOPPY_LABEL_H, FLOPPY_LABEL_W,
};

fn port(colour: Option<[u8; 3]>) -> Cart {
    Cart {
        platform: Platform::Ports,
        stem: "L'Abbaye des Morts".into(),
        rom: "Games/PORTS/L'Abbaye des Morts.sh".into(),
        label: None,
        title: String::new(),
        code: String::new(),
        shell: colour.map(|colour| ShellChoice {
            outline: Outline::Auto,
            colour,
            finish: ShellFinish::Solid,
        }),
        tags: Vec::new(),
    }
}

fn px(face: &slot_ui::CartFace, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * face.w + x) * 4) as usize;
    face.rgba[i..i + 4].try_into().unwrap()
}

#[test]
fn a_port_is_a_floppy() {
    assert_eq!(shelf_shape(&port(None)).0, CartShape::Floppy);
    assert_eq!(cart_box(Platform::Ports), (FLOPPY_CART_W, FLOPPY_CART_H));
    assert_eq!(label_size(&port(None)), (FLOPPY_LABEL_W, FLOPPY_LABEL_H));
}

#[test]
fn the_shell_takes_the_colour_and_the_shutter_stays_metal() {
    let art = vec![255u8; (FLOPPY_LABEL_W * FLOPPY_LABEL_H * 4) as usize];
    let red = cart_face_with(&port(Some([0xd0, 0x20, 0x20])), Some(art.clone()));
    let blue = cart_face_with(&port(Some([0x20, 0x40, 0xd0])), Some(art));
    assert_eq!((red.w, red.h), (FLOPPY_CART_W, FLOPPY_CART_H));

    // The plastic beside the label.
    let [r, g, b, a] = px(&red, 12, 200);
    assert_eq!(a, 255);
    assert!(r > g + 40 && r > b + 40, "a red floppy is red: {r},{g},{b}");
    let [r, _, b, _] = px(&blue, 12, 200);
    assert!(b > r + 40, "a blue floppy is blue");

    // The shutter, left of its hole: the same metal on both.
    assert_eq!(
        px(&red, 120, 50),
        px(&blue, 120, 50),
        "the shutter is not tinted"
    );
    let [r, g, b, a] = px(&red, 120, 50);
    assert_eq!(a, 255);
    assert!(
        r.abs_diff(b) < 30 && r.abs_diff(g) < 30,
        "metal is grey: {r},{g},{b}"
    );

    // Outside the disk, top right, where the corner is cut.
    assert_eq!(
        px(&red, FLOPPY_CART_W - 2, 1)[3],
        0,
        "the cut corner is empty"
    );
}

#[test]
fn a_floppy_turns_over_to_go_in_shutter_first() {
    use std::f32::consts::PI;
    let floppy = port(None);
    assert_eq!(
        slot_ui::turn_into_slot(&floppy, 0.0),
        0.0,
        "upright on the shelf"
    );
    assert!(
        (slot_ui::turn_into_slot(&floppy, 1.0) - PI).abs() < 1e-6,
        "upside down in the slot"
    );
    let half = slot_ui::turn_into_slot(&floppy, 0.5);
    assert!(half > 0.0 && half < PI);
    let mut gba = port(None);
    gba.platform = Platform::Gba;
    assert_eq!(
        slot_ui::turn_into_slot(&gba, 1.0),
        0.0,
        "a cart goes in as it stands"
    );
}

#[test]
fn the_shutter_opens_while_the_slot_holds_it_at_the_lip() {
    // The floppy rests on the lip from seat 0.40 and goes down from 0.74.
    assert_eq!(shutter_open(0.0), 0.0);
    assert_eq!(shutter_open(0.45), 0.0, "closed until it rests on the lip");
    let half = shutter_open(0.57);
    assert!(half > 0.3 && half < 0.7, "half way: {half}");
    assert_eq!(shutter_open(0.69), 1.0, "open before it goes down");
    assert_eq!(shutter_open(1.0), 1.0);
}

#[test]
fn an_open_floppy_shows_its_disk_through_the_opening() {
    let cart = port(Some([0x20, 0x40, 0xd0]));
    let face = cart_face_with(&cart, None);
    let open = cart_opened(&cart, &face).expect("a floppy opens");
    // Under the shutter's metal, left of its hole: the opening, clear.
    assert_eq!(px(&open, 154, 50)[3], 0, "the opening shows what is behind");
    // The label is left as it was.
    assert_eq!(px(&open, 150, 220), px(&face, 150, 220));
}

#[test]
fn a_floppy_opens_on_its_disk_in_its_own_colour() {
    let red = board_face(&port(Some([0xd0, 0x20, 0x20])));
    let blue = board_face(&port(Some([0x20, 0x40, 0xd0])));
    assert_eq!((red.w, red.h), (FLOPPY_CART_W, FLOPPY_CART_H));
    // The disk: the same brown oxide whatever the shell.
    let [r, g, b, a] = px(&red, 150, 60);
    assert_eq!(a, 255);
    assert!(r < 90 && r >= g && g >= b, "brown oxide: {r},{g},{b}");
    assert_eq!(px(&red, 150, 60), px(&blue, 150, 60));
    // The bottom half beside it, in the shell colour.
    let [r, g, b, a] = px(&red, 4, 300);
    assert_eq!(a, 255);
    assert!(r > g + 30 && r > b + 30, "the plastic is red: {r},{g},{b}");
}

#[test]
fn a_clear_floppy_stays_clear_as_its_shutter_opens() {
    let mut cart = port(Some([0x40, 0xa0, 0xd0]));
    if let Some(shell) = cart.shell.as_mut() {
        shell.finish = ShellFinish::Clear;
    }
    let face = cart_face_with(&cart, None);
    let open = cart_opened(&cart, &face).expect("a floppy opens");
    // The plastic beside the shutter's track, and above the label.
    for (x, y) in [(20, 60), (280, 60), (150, 118)] {
        let (was, is) = (px(&face, x, y)[3], px(&open, x, y)[3]);
        assert!(was < 255, "the clear shell is see-through at {x},{y}");
        assert!(
            is.abs_diff(was) <= 2,
            "open, it is as see-through at {x},{y}: {is} against {was}"
        );
    }
}

#[test]
fn a_floppys_label_is_paper_whatever_its_shell() {
    let art = vec![255u8; (FLOPPY_LABEL_W * FLOPPY_LABEL_H * 4) as usize];
    let paper = px(&cart_face_with(&port(None), None), 40, 150);
    for finish in [ShellFinish::Solid, ShellFinish::Clear, ShellFinish::Glitter] {
        let mut cart = port(Some([0x40, 0xa0, 0xd0]));
        if let Some(shell) = cart.shell.as_mut() {
            shell.finish = finish;
        }
        // Written on by hand, and printed.
        for face in [cart_face_with(&cart, None), cart_face_with(&cart, Some(art.clone()))] {
            for (x, y) in [(40, 150), (150, 220), (260, 290)] {
                assert_eq!(px(&face, x, y)[3], 255, "{finish:?}: the label is opaque at {x},{y}");
            }
        }
        // A corner of the paper no hand writes on: the paper's own colour,
        // not the shell's.
        let hand = cart_face_with(&cart, None);
        assert_eq!(px(&hand, 40, 150), paper, "{finish:?}: the paper is not tinted");
    }
}

#[test]
fn a_clear_floppy_opens_on_a_clear_bottom_half() {
    let mut clear = port(Some([0x40, 0xa0, 0xd0]));
    if let Some(shell) = clear.shell.as_mut() {
        shell.finish = ShellFinish::Clear;
    }
    let solid = board_face(&port(Some([0x40, 0xa0, 0xd0])));
    let clear = board_face(&clear);
    // The plastic in a corner, beside the disk.
    let (x, y) = (20, 300);
    assert_eq!(px(&solid, x, y)[3], 255, "a solid bottom half is opaque");
    let a = px(&clear, x, y)[3];
    assert!(a > 100 && a < 255, "a clear bottom half is see-through: {a}");
    // The disk lies in it as it is.
    assert_eq!(px(&clear, 150, 60), px(&solid, 150, 60));
}
