//! What Cart Studio's printer finds on the card for a PICO-8 cart or a port.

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

/// A PNG of `w` by `h` in one colour.
fn png_of(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&rgb.repeat((w * h) as usize))
            .unwrap();
    }
    out
}

/// A port as PortMaster installs one, with a screenshot, and a cover if
/// `cover` is.
fn port(root: &std::path::Path, cover: bool) -> Cart {
    let ports = root.join("Games/PORTS");
    std::fs::create_dir_all(ports.join("abbaye")).unwrap();
    let rom = ports.join("Abbaye.sh");
    std::fs::write(&rom, b"#!/bin/bash\n").unwrap();
    std::fs::write(
        ports.join("abbaye/port.json"),
        r#"{"items": ["Abbaye.sh", "abbaye"], "attr": {"image": {"screenshot": "screenshot.png"}}}"#,
    )
    .unwrap();
    std::fs::write(
        ports.join("abbaye/screenshot.png"),
        png_of(64, 48, [10, 200, 10]),
    )
    .unwrap();
    if cover {
        std::fs::write(
            ports.join("abbaye/cover.png"),
            png_of(64, 48, [200, 10, 10]),
        )
        .unwrap();
    }
    Cart {
        platform: Platform::Ports,
        stem: "Abbaye".into(),
        rom,
        label: None,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

fn middle(path: &std::path::Path) -> [u8; 3] {
    let (rgba, w, h) = slot_ui::decode_png(path).expect("a PNG");
    let at = (((h / 2) * w + w / 2) * 4) as usize;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

#[test]
fn a_port_offers_its_cover_and_portmasters_screenshot() {
    let d = TempDir::new().unwrap();
    let cart = port(d.path(), true);
    assert!(slot::studio::prints_from_card(&cart));
    let art = studio_art_on_card(d.path(), &cart);
    let real = art.real.expect("the port's art");
    assert_eq!(middle(&real), [200, 10, 10], "the cover");
    let shot = art.shot.expect("PortMaster's screenshot");
    assert_eq!(middle(&shot), [10, 200, 10]);
    assert_ne!(real, shot);

    // Worn already: only the screenshot is new.
    let worn = d.path().join("Labels/PORTS/Abbaye.png");
    std::fs::create_dir_all(worn.parent().unwrap()).unwrap();
    std::fs::write(&worn, std::fs::read(&real).unwrap()).unwrap();
    let art = studio_art_on_card(d.path(), &cart);
    assert_eq!(art.real, None);
    assert!(art.shot.is_some());
}

#[test]
fn a_port_without_a_cover_offers_its_screenshot_once() {
    let d = TempDir::new().unwrap();
    let cart = port(d.path(), false);
    let art = studio_art_on_card(d.path(), &cart);
    assert_eq!(
        middle(&art.real.expect("the screenshot is its art")),
        [10, 200, 10]
    );
    assert_eq!(art.shot, None, "the same picture twice");
}

#[test]
fn the_owners_screenshot_of_a_port_comes_first() {
    let d = TempDir::new().unwrap();
    let cart = port(d.path(), true);
    let shots = ShotDir::new(d.path(), Platform::Ports, "Abbaye");
    let mine = shots.path(&slot_store::shot_stamp(1_700_000_000_000));
    std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
    std::fs::write(&mine, b"png").unwrap();
    assert_eq!(studio_art_on_card(d.path(), &cart).shot, Some(mine));
}

#[test]
fn the_portmaster_cart_offers_its_own_label_back() {
    let d = TempDir::new().unwrap();
    slot::ports::stock_shelf(d.path());
    let rom = d.path().join("Games/PORTS/PortMaster.sh");
    let cart = Cart {
        platform: Platform::Ports,
        stem: "PortMaster".into(),
        label: None,
        rom,
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    };
    assert_eq!(
        studio_art_on_card(d.path(), &cart).real,
        None,
        "it wears it"
    );
    std::fs::remove_file(d.path().join("Labels/PORTS/PortMaster.png")).unwrap();
    let real = studio_art_on_card(d.path(), &cart).real.expect("its label");
    assert_eq!(std::fs::read(real).unwrap(), slot::ports::PORTMASTER_LABEL);
}
