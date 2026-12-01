//! What Cart Studio's printer finds on the card for a PICO-8 cart.

use slot::art::jobs::studio_art_on_card;
use slot_store::{Cart, Platform, ShotDir};
use tempfile::TempDir;

fn p8_with_label(colour: char) -> String {
    let row: String = std::iter::repeat_n(colour, 128).collect();
    let rows = vec![row; 128].join("\n");
    format!("pico-8 cartridge // http://www.pico-8.com\nversion 41\n__lua__\nprint(1)\n__label__\n{rows}\n__map__\n")
}

fn pico8_cart(root: &std::path::Path) -> Cart {
    let rom = root.join("Games/PICO8/celeste.p8");
    std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
    std::fs::write(&rom, p8_with_label('8')).unwrap();
    Cart {
        platform: Platform::Pico8,
        stem: "celeste".into(),
        rom,
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

#[test]
fn the_cart_s_own_label_is_offered_unless_it_is_worn() {
    let d = TempDir::new().unwrap();
    let cart = pico8_cart(d.path());
    let art = studio_art_on_card(d.path(), &cart);
    let real = art.real.expect("the cart carries a label");
    let png = std::fs::read(&real).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    assert_eq!(art.shot, None, "no screenshots yet");

    // Worn already: printing it again would change nothing.
    let worn = d.path().join("Labels/PICO8/celeste.png");
    std::fs::create_dir_all(worn.parent().unwrap()).unwrap();
    std::fs::write(&worn, &png).unwrap();
    assert_eq!(studio_art_on_card(d.path(), &cart).real, None);
}

#[test]
fn the_newest_screenshot_is_offered() {
    let d = TempDir::new().unwrap();
    let cart = pico8_cart(d.path());
    let shots = ShotDir::new(d.path(), Platform::Pico8, "celeste");
    let older = shots.path(&slot_store::shot_stamp(1_700_000_000_000));
    let newer = shots.path(&slot_store::shot_stamp(1_700_000_100_000));
    std::fs::create_dir_all(older.parent().unwrap()).unwrap();
    std::fs::write(&older, b"png").unwrap();
    std::fs::write(&newer, b"png").unwrap();
    assert_eq!(studio_art_on_card(d.path(), &cart).shot, Some(newer));
}
