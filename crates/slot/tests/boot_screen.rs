use slot::boot_screen::{compose, Picture};

const W: u32 = 720;
const H: u32 = 480;

fn px(screen: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * W + x) * 4) as usize;
    [screen[i], screen[i + 1], screen[i + 2]]
}

fn solid(w: u32, h: u32, rgb: [u8; 3]) -> Picture {
    Picture {
        rgba: [rgb[0], rgb[1], rgb[2], 255].repeat((w * h) as usize),
        w,
        h,
        pixel_art: false,
    }
}

#[test]
fn the_picture_is_a_sharp_card_on_a_dark_blurred_copy_of_itself() {
    let boot = compose(Some(&solid(640, 480, [200, 40, 40])), "Alex vs Bus", W, H);
    assert_eq!((boot.w, boot.h), (W, H));
    assert_eq!(boot.screen.len(), (W * H * 4) as usize);
    let card = px(&boot.screen, W / 2, H * 3 / 10);
    assert_eq!(card, [200, 40, 40], "the card is the picture itself");
    let corner = px(&boot.screen, 4, 4);
    assert!(
        corner[0] > 30 && corner[0] < 110 && corner[1] < 30,
        "the ground is the picture, darkened: {corner:?}"
    );
    // A 4:3 picture fits the card by its height, and the ground shows beside it.
    let beside = px(&boot.screen, 40, H * 3 / 10);
    assert!(beside[0] < 110, "no card at the far left: {beside:?}");
}

#[test]
fn the_title_and_dots_are_written_below_the_card() {
    let plain = compose(Some(&solid(640, 480, [10, 10, 10])), "", W, H);
    let titled = compose(Some(&solid(640, 480, [10, 10, 10])), "Alex vs Bus", W, H);
    let band = (H * 72 / 100)..(H * 85 / 100);
    let bright = |s: &[u8]| {
        band.clone()
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .filter(|&(x, y)| px(s, x, y)[0] > 200)
            .count()
    };
    assert_eq!(bright(&plain.screen), 0);
    assert!(bright(&titled.screen) > 200, "the title is written, white");
    let dot = px(&titled.screen, W / 2, H * 915 / 1000);
    assert!(dot[0] > 200, "the middle dot is lit: {dot:?}");
}

#[test]
fn pixel_art_is_scaled_by_whole_steps_keeping_its_pixels_square() {
    // A PICO-8 label: 128 by 128, a checker of single pixels.
    let mut rgba = Vec::new();
    for y in 0..128u32 {
        for x in 0..128u32 {
            let v = if (x + y) % 2 == 0 { 255 } else { 0 };
            rgba.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let label = Picture {
        rgba,
        w: 128,
        h: 128,
        pixel_art: true,
    };
    let boot = compose(Some(&label), "Mole Mole", W, H);
    // Twice its size (256), centred, from a tenth of the way down.
    let (x0, y0) = ((W - 256) / 2, H / 10);
    let (cx, cy) = (x0 + 64, y0 + 64);
    assert_eq!(px(&boot.screen, cx, cy), px(&boot.screen, cx + 1, cy));
    assert_eq!(px(&boot.screen, cx, cy), px(&boot.screen, cx, cy + 1));
    assert_ne!(px(&boot.screen, cx, cy), px(&boot.screen, cx + 2, cy));
}

#[test]
fn without_a_picture_there_is_a_quiet_ground_and_the_title() {
    let boot = compose(None, "Splore", W, H);
    assert_eq!(px(&boot.screen, 4, 4), [0x14, 0x14, 0x18]);
}

#[test]
fn the_power_on_lights_the_same_screen_as_a_game_frame() {
    let boot = compose(Some(&solid(640, 480, [200, 40, 40])), "Alex vs Bus", W, H);
    let (w, h) = (slot_gfx::SRC_W, slot_gfx::SRC_H);
    assert_eq!(boot.still.len(), (w * h * 4) as usize);
    let i = (((h * 3 / 10) * w + w / 2) * 4) as usize;
    assert_eq!(
        &boot.still[i..i + 4],
        [40, 40, 200, 255],
        "the card, as BGRA"
    );
}
