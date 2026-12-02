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
fn the_shutter_slides_open_on_the_way_down() {
    assert_eq!(shutter_open(0.0), 0.0);
    assert_eq!(shutter_open(0.15), 0.0, "closed as it sets off");
    let half = shutter_open(0.375);
    assert!(half > 0.3 && half < 0.7, "half way: {half}");
    assert_eq!(shutter_open(0.6), 1.0, "open before it is in");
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
        for face in [
            cart_face_with(&cart, None),
            cart_face_with(&cart, Some(art.clone())),
        ] {
            for (x, y) in [(40, 150), (150, 220), (260, 290)] {
                assert_eq!(
                    px(&face, x, y)[3],
                    255,
                    "{finish:?}: the label is opaque at {x},{y}"
                );
            }
        }
        // A corner of the paper no hand writes on: the paper's own colour,
        // not the shell's.
        let hand = cart_face_with(&cart, None);
        assert_eq!(
            px(&hand, 40, 150),
            paper,
            "{finish:?}: the paper is not tinted"
        );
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
    assert!(
        a > 100 && a < 255,
        "a clear bottom half is see-through: {a}"
    );
    // The disk lies in it as it is.
    assert_eq!(px(&clear, 150, 60), px(&solid, 150, 60));
}

mod fetching {
    use slot_ui::{
        draw_floppy_fetch, floppy_fetch_faces, floppy_head_radius, Draw, FloppyFetchTex,
        FloppyFetchView, TexId,
    };

    fn view(written: f32, verified: f32) -> FloppyFetchView {
        FloppyFetchView { written, verified }
    }

    fn tex() -> FloppyFetchTex {
        FloppyFetchTex {
            matte: TexId::from_raw(1),
            inner: TexId::from_raw(2),
            hub: TexId::from_raw(3),
            head: TexId::from_raw(4),
        }
    }

    fn draws(v: FloppyFetchView, now: u64) -> Vec<Draw> {
        let mut out = Vec::new();
        draw_floppy_fetch((10.0, 20.0, 270.0, 282.6), tex(), v, now, &mut out);
        out
    }

    fn uses(out: &[Draw], id: TexId) -> bool {
        out.iter().any(|d| {
            matches!(d, Draw::Tex { tex, .. } | Draw::Turned { tex, .. } | Draw::Part { tex, .. } if *tex == id)
        })
    }

    #[test]
    fn the_head_steps_in_a_track_at_a_time_and_glides_back_out() {
        let start = floppy_head_radius(view(0.0, 0.0));
        let end = floppy_head_radius(view(0.999, 0.0));
        assert!(start > end + 50.0, "in from the rim: {start} to {end}");
        let mut last = start;
        for i in 0..=1000 {
            let r = floppy_head_radius(view(i as f32 / 1000.0, 0.0));
            assert!(r <= last, "it never steps back out while writing");
            last = r;
        }
        // 80 tracks: a small step does not move it, a track's worth does.
        assert_eq!(floppy_head_radius(view(0.001, 0.0)), start);
        assert!(floppy_head_radius(view(1.0 / 80.0, 0.0)) < start);
        // Unpacking: back out to the rim.
        assert!((floppy_head_radius(view(1.0, 0.01)) - end).abs() < 1.0);
        assert!((floppy_head_radius(view(1.0, 1.0)) - start).abs() < 0.01);
    }

    #[test]
    fn what_is_not_written_yet_is_dull_and_nothing_is_once_it_all_is() {
        assert!(uses(&draws(view(0.3, 0.0), 0), TexId::from_raw(1)));
        assert!(!uses(&draws(view(1.0, 0.5), 0), TexId::from_raw(1)));
        for v in [view(0.0, 0.0), view(1.0, 0.5)] {
            let out = draws(v, 0);
            assert!(uses(&out, TexId::from_raw(2)) && uses(&out, TexId::from_raw(3)) && uses(&out, TexId::from_raw(4)));
        }
    }

    #[test]
    fn the_hub_turns() {
        let turn = |now| {
            draws(view(0.5, 0.0), now)
                .iter()
                .find_map(|d| match d {
                    Draw::Turned { turn, .. } => Some(*turn),
                    _ => None,
                })
                .expect("the hub")
        };
        assert_ne!(turn(0), turn(300));
    }

    #[test]
    fn the_pieces_are_round_and_clear_outside() {
        let f = floppy_fetch_faces();
        for (name, face) in [("matte", &f.matte), ("inner", &f.inner), ("hub", &f.hub)] {
            assert_eq!(face.w, face.h, "{name} is square");
            assert_eq!(face.rgba[3], 0, "{name}'s corner is clear");
            let mid = ((face.h / 2 * face.w + face.w / 2) * 4 + 3) as usize;
            assert!(face.rgba[mid] > 0, "{name}'s middle is drawn");
        }
        // The head on its arm: clear beside the arm, solid on the head.
        assert_eq!(f.head.rgba[3], 0, "the head's corner is clear");
        let gap = ((274 * f.head.w + 29) * 4 + 3) as usize;
        assert_eq!(f.head.rgba[gap], 255, "the head's gap is solid");
    }
}
