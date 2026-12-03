mod common;

use std::io::Write as _;
use std::path::Path;

use slot::app::{App, Phase};
use slot::input::evdev::Keymap;
use slot::outside::Outside;
use slot::pico8::{self, Launch, Pad};
use slot_input::Btn;
use slot_store::{Core, Platform, SlotState};
use tempfile::TempDir;

fn install(root: &Path) {
    let dir = pico8::install_dir(root);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pico8_dyn"), b"\x7fELF").unwrap();
    std::fs::write(dir.join("pico8.dat"), b"dat").unwrap();
}

fn write_cart(root: &Path, name: &str, bytes: &[u8]) {
    let dir = pico8::carts_dir(root);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap();
}

fn p8_with_label(colour: char) -> String {
    let row: String = std::iter::repeat_n(colour, 128).collect();
    let rows = vec![row; 128].join("\n");
    format!("pico-8 cartridge // http://www.pico-8.com\nversion 41\n__lua__\nprint(1)\n__label__\n{rows}\n__map__\n")
}

fn png(width: u32, height: u32, px: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            rgba.extend_from_slice(&px(x, y));
        }
    }
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, width, height);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&rgba).unwrap();
    }
    out
}

#[test]
fn a_hand_off_reads_back_what_was_written() {
    for launch in [
        Launch::Splore,
        Launch::Cart("/mnt/sdcard/Games/PICO8/a b.p8.png".into()),
    ] {
        assert_eq!(Launch::decode(&launch.encode()), Some(launch));
    }
    assert_eq!(Launch::decode("pico8\ncart\n\n"), None);
    assert_eq!(Launch::decode("other\nsplore\n"), None);
}

#[test]
fn a_cart_runs_and_splore_opens_splore() {
    assert_eq!(Launch::Splore.args(), ["-splore"]);
    assert_eq!(Launch::Cart("/c/x.p8".into()).args(), ["-run", "/c/x.p8"]);
    assert_eq!(pico8::launch_for(Path::new("/c/SPLORE.P8")), Launch::Splore);
    assert_eq!(
        pico8::launch_for(Path::new("/c/celeste.p8")),
        Launch::Cart("/c/celeste.p8".into())
    );
}

#[test]
fn a_screenshot_of_the_owners_pico8_goes_with_the_carts_others() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let cart = Launch::Cart(pico8::carts_dir(root).join("celeste.p8.png"));
    let path = pico8::shot_path(root, &cart, 1_700_000_000_123).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"png").unwrap();

    // Where the shelf looks for the cart's screenshots, fake-08's included.
    let listed = slot_store::ShotDir::new(root, Platform::Pico8, "celeste")
        .list()
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path, path);
    assert!(listed[0].stamp.ends_with("-123"));
}

#[test]
fn splore_screenshots_go_under_the_splore_card() {
    let root = Path::new("/card");
    assert_eq!(pico8::shot_stem(&Launch::Splore).as_deref(), Some("Splore"));
    assert_eq!(
        pico8::shot_stem(&pico8::launch_for(Path::new("/card/Games/PICO8/Splore.p8"))),
        Platform::Pico8
            .stem_of(Path::new("Splore.p8"))
            .map(str::to_string)
    );
    let path = pico8::shot_path(root, &Launch::Splore, 0).unwrap();
    assert!(path.starts_with("/card/Screenshots/PICO8/Splore"));
}

#[test]
fn a_cart_without_a_pico8_name_gets_no_screenshot_path() {
    let cart = Launch::Cart("/card/Games/PICO8/notes.txt".into());
    assert_eq!(pico8::shot_stem(&cart), None);
    assert_eq!(pico8::shot_path(Path::new("/card"), &cart, 0), None);
}

#[test]
fn pico8_carts_are_p8_text_and_p8_png_pictures() {
    let p = Platform::Pico8;
    assert!(p.accepts(Path::new("celeste.p8")));
    assert!(p.accepts(Path::new("Celeste.P8.PNG")));
    assert!(!p.accepts(Path::new("screenshot.png")));
    assert!(!p.accepts(Path::new(".p8")));
    assert_eq!(p.stem_of(Path::new("celeste.p8.png")), Some("celeste"));
    assert_eq!(p.stem_of(Path::new("celeste.p8")), Some("celeste"));
    assert_eq!(
        Platform::Gba.stem_of(Path::new("Emerald.v1.gba")),
        Some("Emerald.v1")
    );
    assert!(!Platform::Gb.accepts(Path::new("celeste.p8")));
}

#[test]
fn pico8_carts_play_on_fake08_unless_set_to_the_owners_pico8() {
    let d = TempDir::new().unwrap();
    let gb = slot_store::Core::Mgba;
    assert_eq!(
        Core::pair(Platform::Pico8),
        [Core::Fake08, Core::Pico8],
        "the core picker flips between fake-08 and PICO-8"
    );
    assert_eq!(
        slot_store::core_for_platform(d.path(), "celeste", Platform::Pico8, gb),
        Core::Fake08
    );
    slot_store::write_selected_core(d.path(), Platform::Pico8, "celeste", Core::Pico8).unwrap();
    assert_eq!(
        slot_store::core_for_platform(d.path(), "celeste", Platform::Pico8, gb),
        Core::Pico8
    );
    assert!(Core::Pico8.runs_outside());
    assert!(!Core::Fake08.runs_outside());
    assert!(
        !Core::Mgba.runs(Platform::Pico8),
        "mGBA does not play PICO-8 carts"
    );
    assert!(!Core::Fake08.runs(Platform::Gbc));
}

#[test]
fn the_pico8_shelf_lists_carts_by_their_names() {
    let d = TempDir::new().unwrap();
    write_cart(d.path(), "celeste.p8.png", b"x");
    write_cart(d.path(), "jelpi.p8", b"x");
    write_cart(d.path(), "notes.txt", b"x");
    let carts = slot_store::scan(d.path()).unwrap();
    let stems: Vec<_> = carts
        .iter()
        .filter(|c| c.platform == Platform::Pico8)
        .map(|c| c.stem.as_str())
        .collect();
    assert_eq!(stems, ["celeste", "jelpi"]);
}

#[test]
fn a_p8_label_is_drawn_in_the_pico8_palette() {
    let rgba = pico8::label_from_p8(&p8_with_label('8')).unwrap();
    assert_eq!(rgba.len(), 128 * 128 * 4);
    assert_eq!(&rgba[..4], &[0xff, 0x00, 0x4d, 0xff]);
    let secret = pico8::label_from_p8(&p8_with_label('g')).unwrap();
    assert_eq!(&secret[..4], &[0x29, 0x18, 0x14, 0xff]);
}

#[test]
fn a_cart_without_a_captured_label_has_none() {
    assert_eq!(pico8::label_from_p8(&p8_with_label('0')), None);
    assert_eq!(pico8::label_from_p8("__lua__\nprint(1)\n"), None);
}

#[test]
fn a_png_cart_gives_the_picture_inside_its_label_window() {
    let cart = png(160, 205, |x, y| {
        match (16..144).contains(&x) && (24..152).contains(&y) {
            true => [0x29, 0xad, 0xff, 0xff],
            false => [0, 0, 0, 0xff],
        }
    });
    let rgba = pico8::label_from_png(&cart).unwrap();
    assert_eq!(rgba.len(), 128 * 128 * 4);
    assert!(rgba.chunks_exact(4).all(|p| p == [0x29, 0xad, 0xff, 0xff]));
    assert_eq!(pico8::label_from_png(&png(64, 64, |_, _| [0; 4])), None);
}

#[test]
fn the_splore_card_carries_a_label() {
    let text = String::from_utf8_lossy(pico8::SPLORE_CART);
    assert!(pico8::label_from_p8(&text).is_some());
}

#[test]
fn splore_is_stocked_once_and_stays_deleted() {
    let d = TempDir::new().unwrap();
    pico8::stock_shelf(d.path());
    let splore = pico8::carts_dir(d.path()).join("Splore.p8");
    assert!(!splore.exists(), "Splore without PICO-8 to run it");

    install(d.path());
    pico8::stock_shelf(d.path());
    assert!(splore.is_file());
    assert!(d.path().join("Labels/PICO8/Splore.png").is_file());

    std::fs::remove_file(&splore).unwrap();
    pico8::stock_shelf(d.path());
    assert!(!splore.exists(), "a deleted Splore came back");
}

#[test]
fn labels_are_written_once_for_carts_without_one() {
    let d = TempDir::new().unwrap();
    write_cart(d.path(), "red.p8", p8_with_label('8').as_bytes());
    write_cart(d.path(), "blank.p8", p8_with_label('0').as_bytes());
    let mine = d.path().join("Labels/PICO8/mine.png");
    write_cart(d.path(), "mine.p8", p8_with_label('8').as_bytes());
    std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
    std::fs::write(&mine, b"keep").unwrap();
    pico8::write_labels(d.path());
    let red = slot_ui::decode_png(&d.path().join("Labels/PICO8/red.png")).expect("red label");
    assert_eq!(&red.0[..4], &[0xff, 0x00, 0x4d, 0xff]);
    assert!(!d.path().join("Labels/PICO8/blank.png").exists());
    assert_eq!(std::fs::read(&mine).unwrap(), b"keep");
}

#[test]
fn the_raspberry_pi_zip_is_unpacked_into_bios() {
    let d = TempDir::new().unwrap();
    assert!(!pico8::installed(d.path()));
    let bios = d.path().join("BIOS");
    std::fs::create_dir_all(&bios).unwrap();
    let file = std::fs::File::create(bios.join("pico-8_0.2.6b_raspi.zip")).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    for (name, body) in [
        ("pico-8/pico8_dyn", "dyn"),
        ("pico-8/pico8_64", "64"),
        ("pico-8/pico8.dat", "dat"),
        ("pico-8/../escape", "no"),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    assert!(pico8::installed(d.path()));

    let (binary, arch) = pico8::unpack(d.path()).unwrap().unwrap();
    assert_eq!(binary, pico8::install_dir(d.path()).join("pico8_dyn"));
    assert_eq!(arch, pico8::Arch::Armhf);
    for escaped in ["BIOS/escape", "escape", "BIOS/PICO-8/escape"] {
        assert!(!d.path().join(escaped).exists(), "{escaped}");
    }
}

#[test]
fn the_64_bit_build_is_only_the_last_choice() {
    let d = TempDir::new().unwrap();
    let dir = d.path().join("pico-8");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pico8.dat"), b"").unwrap();
    std::fs::write(dir.join("pico8_64"), b"").unwrap();
    assert_eq!(
        pico8::find_binary(d.path()).unwrap().1,
        pico8::Arch::Aarch64
    );
    std::fs::write(dir.join("pico8"), b"").unwrap();
    assert_eq!(pico8::find_binary(d.path()).unwrap().0, dir.join("pico8"));
}

#[test]
fn pico8_plays_at_slots_volume() {
    let quiet = SlotState {
        volume: 50,
        volume_hp: 25,
        ..SlotState::default()
    };
    assert_eq!(pico8::volume(&quiet, false), 128);
    assert_eq!(pico8::volume(&quiet, true), 64);
    let muted = SlotState {
        muted: true,
        ..quiet
    };
    assert_eq!(pico8::volume(&muted, false), 0);
}

#[test]
fn pico8_runs_itself_so_it_finds_pico8_dat_beside_it() {
    let line = pico8::command_line(
        Path::new("/mnt/sdcard"),
        Path::new("/mnt/sdcard/BIOS/PICO-8/pico8_dyn"),
        pico8::Arch::Armhf,
        &Launch::Splore,
        200,
        true,
    );
    assert_eq!(line[0], "/mnt/sdcard/BIOS/PICO-8/pico8_dyn");
    assert_eq!(line[1], "-home");
    assert!(!line.iter().any(|a| a.contains("ld-linux")));
}

#[cfg(unix)]
#[test]
fn only_an_executable_binary_runs_directly() {
    use std::os::unix::fs::PermissionsExt as _;
    let d = TempDir::new().unwrap();
    let bin = d.path().join("pico8_dyn");
    std::fs::write(&bin, b"\x7fELF").unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!pico8::runs_directly(&bin));
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(pico8::runs_directly(&bin));
    assert!(!pico8::runs_directly(&d.path().join("missing")));
}

#[test]
fn sdl_is_pointed_at_the_first_gles_and_egl_it_can_find() {
    let d = TempDir::new().unwrap();
    let own = d.path().join("own");
    let lib32 = d.path().join("lib32");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(&lib32).unwrap();
    std::fs::write(lib32.join("libGLESv2.so.2"), b"").unwrap();
    std::fs::write(lib32.join("libEGL.so.1"), b"").unwrap();
    std::fs::write(own.join("libEGL.so.1"), b"").unwrap();
    let dirs = vec![own.clone(), lib32.clone()];
    assert_eq!(
        pico8::gl_drivers(&dirs),
        vec![
            ("SDL_VIDEO_GL_DRIVER", lib32.join("libGLESv2.so.2")),
            ("SDL_VIDEO_EGL_DRIVER", own.join("libEGL.so.1")),
        ]
    );
    assert!(pico8::gl_drivers(&[d.path().join("none")]).is_empty());
}

#[test]
fn pico8_runs_through_its_loader_with_its_folders_on_the_card() {
    let root = Path::new("/mnt/sdcard");
    let line = pico8::command_line(
        root,
        Path::new("/mnt/sdcard/BIOS/PICO-8/pico8_dyn"),
        pico8::Arch::Armhf,
        &Launch::Splore,
        200,
        false,
    );
    assert_eq!(line[0], "/lib/ld-linux-armhf.so.3");
    assert_eq!(line[1], "/mnt/sdcard/BIOS/PICO-8/pico8_dyn");
    let after = |flag: &str| {
        let at = line.iter().position(|a| a == flag).unwrap();
        line[at + 1].clone()
    };
    assert_eq!(after("-home"), "/mnt/sdcard/Saves/PICO8");
    assert_eq!(after("-root_path"), "/mnt/sdcard/Games/PICO8");
    assert_eq!(after("-volume"), "200");
    assert_eq!(line.last().unwrap(), "-splore");
    assert_eq!(
        pico8::sdl_shim(root),
        Path::new("/mnt/sdcard/System/pico8_sdl.so")
    );
    assert_eq!(
        pico8::library_path(Path::new("/i"), pico8::Arch::Armhf),
        "/i/lib:/usr/lib32:/usr/lib/arm-linux-gnueabihf"
    );
}

fn h700_pad() -> Pad {
    Pad {
        name: "H700 Gamepad".into(),
        bus: 0x19,
        vendor: 0x0001,
        product: 0x0002,
        version: 0x0100,
        keys: vec![
            114, 115, 0x130, 0x131, 0x132, 0x133, 0x134, 0x135, 0x136, 0x137, 0x138, 0x13a, 0x13b,
        ],
        axes: vec![0x02, 0x03, 0x05, 0x10, 0x11],
    }
}

#[test]
fn the_guid_is_the_one_sdl_builds_from_sysfs_ids() {
    assert_eq!(h700_pad().guid(), "19000000010000000200000000010000");
    let nameless_ids = Pad {
        vendor: 0,
        name: "gpio-keys".into(),
        ..h700_pad()
    };
    assert_eq!(nameless_ids.guid(), "190000006770696f2d6b657973000000");
}

#[test]
fn the_mapping_places_buttons_where_they_sit() {
    let line = h700_pad().mapping(Keymap::BaseOs).unwrap();
    let fields: Vec<&str> = line.trim_end_matches(',').split(',').collect();
    assert_eq!(fields[0], "19000000010000000200000000010000");
    assert_eq!(fields[1], "H700 Gamepad");
    // Buttons count from BTN_JOYSTICK up, then the keys below it.
    for want in [
        "a:b1",
        "b:b0",
        "x:b2",
        "y:b3",
        "leftshoulder:b4",
        "rightshoulder:b5",
        "back:b6",
        "start:b7",
        "lefttrigger:b9",
        "righttrigger:b10",
        "dpup:h0.1",
        "dpleft:h0.8",
        "leftx:a0",
        "lefty:a1",
        "platform:Linux",
    ] {
        assert!(fields.contains(&want), "{want} missing from {line}");
    }
    assert!(!line.contains("guide"), "MENU belongs to slot: {line}");
}

#[test]
fn a_device_with_no_face_buttons_gets_no_mapping() {
    let keys = Pad {
        keys: vec![114, 115, 116],
        ..h700_pad()
    };
    assert_eq!(keys.mapping(Keymap::BaseOs), None);
}

#[test]
fn the_mapping_is_read_from_sysfs() {
    let d = TempDir::new().unwrap();
    let dev = d.path().join("dev");
    let sys = d.path().join("sys");
    std::fs::create_dir_all(&dev).unwrap();
    std::fs::write(dev.join("event1"), b"").unwrap();
    let device = sys.join("event1/device");
    std::fs::create_dir_all(device.join("id")).unwrap();
    std::fs::create_dir_all(device.join("capabilities")).unwrap();
    std::fs::write(device.join("name"), "H700 Gamepad\n").unwrap();
    for (f, v) in [
        ("bustype", "0019"),
        ("vendor", "0001"),
        ("product", "0002"),
        ("version", "0100"),
    ] {
        std::fs::write(device.join("id").join(f), format!("{v}\n")).unwrap();
    }
    // 0x130..=0x13b without 0x139, in the 64-bit words sysfs prints.
    std::fs::write(
        device.join("capabilities/key"),
        "0 dff000000000000 0 0 0 0\n",
    )
    .unwrap();
    std::fs::write(device.join("capabilities/abs"), "3002c\n").unwrap();
    let lines = pico8::controller_mappings(Keymap::BaseOs, &dev, &sys);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("19000000010000000200000000010000,H700 Gamepad,a:b1,b:b0,"));
    assert!(lines[0].contains("leftx:a0,lefty:a1"), "{}", lines[0]);
    assert_eq!(
        pico8::joystick_devices(Keymap::BaseOs, &dev, &sys),
        dev.join("event1").display().to_string(),
    );
}

/// `SLOT_RUN` is one variable for the whole test binary: tests that hand off through it take
/// turns, or one reads the hand-off the other wrote.
static RUN_VAR: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn hand_off_through(dir: &Path) -> std::sync::MutexGuard<'static, ()> {
    let held = RUN_VAR.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    std::fs::create_dir_all(dir).unwrap();
    std::env::set_var(slot::loading_mark::RUN_VAR, dir);
    held
}

/// Plays `stem` on the owner's own PICO-8 instead of fake-08.
fn on_pico8(root: &Path, stem: &str) {
    slot_store::write_selected_core(root, Platform::Pico8, stem, Core::Pico8).unwrap();
}

fn to_pico8_shelf(a: &mut App) {
    for _ in 0..8 {
        if a.shelf_platform_name() == Some("PICO-8") {
            return;
        }
        common::through(a, Btn::R1);
        for _ in 0..60 {
            a.update(1.0 / 60.0);
        }
    }
    panic!("no PICO-8 shelf, on {:?}", a.shelf_platform_name());
}

#[test]
fn playing_a_pico8_cart_hands_the_device_over_and_comes_back_to_it() {
    let d = TempDir::new().unwrap();
    let run = d.path().join("run");
    let _turn = hand_off_through(&run);
    install(d.path());
    write_cart(d.path(), "celeste.p8", p8_with_label('c').as_bytes());
    write_cart(d.path(), "jelpi.p8", b"");
    on_pico8(d.path(), "jelpi");
    slot::root::ensure(d.path());
    // A second shelf, so there is a shelf to name.
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    assert_eq!(a.selected_stem(), Some("celeste"));
    common::through(&mut a, Btn::Right);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(a.selected_stem(), Some("jelpi"));
    common::through(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Inserting { cart, .. } if cart == "jelpi"),
        "a PICO-8 cart goes into the slot like any other, not straight to PICO-8: {:?}",
        a.phase()
    );
    let mut seated = false;
    let mut frames = 0;
    while a.handing_off().is_none() {
        assert!(
            a.screen_power() == 0.0 || seated,
            "the screen came on before the cart was seated"
        );
        a.update(1.0 / 60.0);
        frames += 1;
        assert!(frames < 120, "never handed off: {:?}", a.phase());
        seated |= a.seat() >= 1.0;
    }
    assert!(seated, "handed off before the cart was seated");
    assert_eq!(
        a.screen_power(),
        1.0,
        "PICO-8 is handed a screen powered on, as a game's would be, onto its boot screen"
    );
    assert!(a.panel_still().is_some(), "the boot screen is on the panel");
    let played = frames as f32 / 60.0;
    assert!(
        played >= slot::app::SEATED_AT - 1.0 / 60.0,
        "handed off after {played} s, before the cart was in, at {} s",
        slot::app::SEATED_AT
    );
    assert_eq!(
        a.take_hand_off(),
        Some(Outside::Pico8(Launch::Cart(pico8::carts_dir(d.path()).join("jelpi.p8"))))
    );
    assert!(
        !a.relaunching() && !run.join(pico8::NEXT_FILE).exists(),
        "slot stays up while PICO-8 plays, instead of quitting for the launcher"
    );
    let state = slot_store::read_slot_state(d.path());
    assert_eq!(
        (state.cart.as_deref(), state.cart_platform),
        (Some("jelpi"), Some(Platform::Pico8)),
        "the cart is in the slot while PICO-8 runs it"
    );
    assert_eq!(
        state.recents.first().map(|r| r.stem.as_str()),
        Some("jelpi")
    );

    // PICO-8 played, with slot stopped on the seated cart all along.
    assert_eq!(a.handing_off(), None, "handed the cart off twice");
    a.back_from_outside();
    assert!(
        matches!(a.phase(), Phase::Ejecting { cart, .. } if cart == "jelpi"),
        "coming back from PICO-8 ejects the cart instead of starting it again: {:?}",
        a.phase()
    );
    assert_eq!(
        (a.screen_power(), a.seat()),
        (0.0, 1.0),
        "slot comes back to the seated cart PICO-8 left on screen, not to the dark"
    );
    assert!(!a.relaunching());
    for _ in 0..120 {
        a.update(1.0 / 60.0);
        assert!(
            !a.relaunching() && a.handing_off().is_none(),
            "coming back handed the cart off again"
        );
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert_eq!(a.screen_power(), 0.0);
    assert_eq!(a.shelf_platform_name(), Some("PICO-8"));
    assert_eq!(a.selected_stem(), Some("jelpi"));
    assert_eq!(slot_store::read_slot_state(d.path()).cart, None);

    let a = App::boot(d.path());
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "once ejected, the next boot starts on the shelf: {:?}",
        a.phase()
    );
}

/// Plays `stem`, the selected cart on the PICO-8 shelf, up to the hand-off.
fn hand_off_selected(a: &mut App) -> Launch {
    common::through(a, Btn::A);
    for _ in 0..120 {
        if a.handing_off().is_some() {
            break;
        }
        a.update(1.0 / 60.0);
    }
    match a.take_hand_off() {
        Some(Outside::Pico8(launch)) => launch,
        other => panic!("never handed off to PICO-8: {other:?}, {:?}", a.phase()),
    }
}

fn one_pico8_cart(root: &Path) {
    install(root);
    write_cart(root, "celeste.p8", b"");
    on_pico8(root, "celeste");
    slot::root::ensure(root);
    std::fs::write(root.join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(root);
}

#[test]
fn slot_starting_while_pico8_had_the_cart_ejects_it() {
    let d = TempDir::new().unwrap();
    let _turn = hand_off_through(&d.path().join("run"));
    one_pico8_cart(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    hand_off_selected(&mut a);
    // The power went, or slot was stopped, while PICO-8 played.
    let mut a = App::boot(d.path());
    assert!(
        matches!(a.phase(), Phase::Ejecting { cart, .. } if cart == "celeste"),
        "slot starting with the cart still in PICO-8 ejects it: {:?}",
        a.phase()
    );
    assert_eq!((a.screen_power(), a.seat()), (0.0, 1.0));
    for _ in 0..120 {
        a.update(1.0 / 60.0);
        assert!(a.handing_off().is_none(), "the cart was handed off again");
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
}

#[test]
fn coming_back_from_pico8_keeps_the_levels_changed_while_it_played() {
    let d = TempDir::new().unwrap();
    let _turn = hand_off_through(&d.path().join("run"));
    one_pico8_cart(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    hand_off_selected(&mut a);
    // The volume keys and the brightness shortcuts work while PICO-8
    // plays, and what they set is saved.
    let mut disk = slot_store::read_slot_state(d.path());
    disk.volume = 15;
    disk.muted = true;
    disk.brightness = 2;
    slot_store::write_slot_state(d.path(), &disk).unwrap();
    a.back_from_outside();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    let after = slot_store::read_slot_state(d.path());
    assert_eq!(
        (after.volume, after.muted, after.brightness),
        (15, true, 2),
        "slot wrote back the levels it had before PICO-8"
    );
}

#[test]
fn a_frontend_that_cannot_run_pico8_hands_off_by_exiting() {
    let d = TempDir::new().unwrap();
    let run = d.path().join("run");
    let _turn = hand_off_through(&run);
    one_pico8_cart(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    let launch = hand_off_selected(&mut a);
    assert!(!a.relaunching());
    a.hand_off_by_relaunch(&Outside::Pico8(launch.clone()));
    assert!(a.relaunching());
    let next = std::fs::read_to_string(run.join(pico8::NEXT_FILE)).unwrap();
    assert_eq!(Launch::decode(&next), Some(launch));
}

#[test]
fn ejecting_a_pico8_cart_while_it_goes_in_keeps_slot_running() {
    let d = TempDir::new().unwrap();
    let run = d.path().join("run");
    let _turn = hand_off_through(&run);
    install(d.path());
    write_cart(d.path(), "celeste.p8", b"");
    on_pico8(d.path(), "celeste");
    slot::root::ensure(d.path());
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    common::through(&mut a, Btn::A);
    for _ in 0..10 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Inserting { .. }), "{:?}", a.phase());
    a.apply(slot_input::Action::Eject);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(
        !a.relaunching() && a.handing_off().is_none(),
        "an ejected cart was still handed to PICO-8"
    );
    assert!(!run.join(pico8::NEXT_FILE).exists());
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
}

#[test]
fn a_cart_set_to_pico8_plays_on_fake08_while_pico8_is_not_on_the_card() {
    let d = TempDir::new().unwrap();
    let run = d.path().join("run");
    let _turn = hand_off_through(&run);
    write_cart(d.path(), "celeste.p8", b"");
    on_pico8(d.path(), "celeste");
    slot::root::ensure(d.path());
    // A second shelf, so there is a shelf to name.
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    common::through(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Inserting { cart, .. } if cart == "celeste"),
        "{:?}",
        a.phase()
    );
    for _ in 0..120 {
        a.update(1.0 / 60.0);
        assert!(
            !a.relaunching() && a.handing_off().is_none(),
            "handed to a PICO-8 that is not there"
        );
    }
    assert!(!a.seated_outside());
    assert!(!run.join(pico8::NEXT_FILE).exists());
}

#[test]
fn without_pico8_its_chip_cannot_be_seated() {
    let d = TempDir::new().unwrap();
    write_cart(d.path(), "celeste.p8", b"");
    on_pico8(d.path(), "celeste");
    slot::root::ensure(d.path());
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    open_board(&mut a);
    assert_eq!(
        a.core_picker(),
        Some(Core::Fake08),
        "the board opens on the core the cart can play on"
    );
    a.apply(slot_input::Action::GbaDown(Btn::Right));
    a.update(1.0 / 60.0);
    assert_ne!(
        a.core_picker_chip().map(|c| c.shake),
        Some(0.0),
        "moving to PICO-8 did not shake"
    );
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(a.core_picker(), Some(Core::Fake08), "PICO-8 was seated");
}

#[test]
fn with_pico8_its_chip_can_be_seated() {
    let d = TempDir::new().unwrap();
    install(d.path());
    write_cart(d.path(), "celeste.p8", b"");
    slot::root::ensure(d.path());
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    assert_eq!(a.selected_stem(), Some("celeste"));
    open_board(&mut a);
    a.apply(slot_input::Action::GbaDown(Btn::Right));
    assert_eq!(a.core_picker(), Some(Core::Pico8));
}

/// Opens the core board and waits out its faces, which no renderer draws here.
fn open_board(a: &mut App) {
    a.apply(slot_input::Action::GbaDown(Btn::Start));
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
}

#[test]
fn splore_leaves_the_shelf_with_pico8_and_comes_back_with_it() {
    let d = TempDir::new().unwrap();
    install(d.path());
    write_cart(d.path(), "celeste.p8", b"");
    slot::root::ensure(d.path());
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let stems = |a: &App| -> Vec<String> {
        a.carts()
            .filter(|c| c.platform == Platform::Pico8)
            .map(|c| c.stem.clone())
            .collect()
    };
    let a = App::boot(d.path());
    assert_eq!(stems(&a), ["celeste", pico8::SPLORE]);

    std::fs::remove_dir_all(pico8::install_dir(d.path())).unwrap();
    let a = App::boot(d.path());
    assert_eq!(
        stems(&a),
        ["celeste"],
        "Splore with no PICO-8 to open it, or the carts gone with it"
    );
    assert!(
        pico8::carts_dir(d.path()).join("Splore.p8").is_file(),
        "the Splore card was deleted, not left off"
    );

    install(d.path());
    let a = App::boot(d.path());
    assert_eq!(stems(&a), ["celeste", pico8::SPLORE]);
}

#[test]
fn a_fake08_cart_goes_in_like_any_other_without_pico8_installed() {
    let d = TempDir::new().unwrap();
    let run = d.path().join("run");
    let _turn = hand_off_through(&run);
    write_cart(d.path(), "celeste.p8", b"");
    slot::root::ensure(d.path());
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    common::through(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Inserting { cart, .. } if cart == "celeste"),
        "fake-08 needs no PICO-8 of the owner's: {:?}",
        a.phase()
    );
    for _ in 0..120 {
        a.update(1.0 / 60.0);
        assert!(
            !a.relaunching() && a.handing_off().is_none(),
            "a fake-08 cart was handed to PICO-8"
        );
    }
    assert!(!a.seated_outside());
    assert!(!run.join(pico8::NEXT_FILE).exists());
}

#[test]
fn the_splore_card_always_opens_the_owners_pico8() {
    let d = TempDir::new().unwrap();
    let run = d.path().join("run");
    let _turn = hand_off_through(&run);
    install(d.path());
    slot::root::ensure(d.path());
    pico8::stock_shelf(d.path());
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    assert_eq!(a.selected_stem(), Some(pico8::SPLORE));
    assert_eq!(hand_off_selected(&mut a), Launch::Splore);
    assert!(!run.join(pico8::NEXT_FILE).exists());
    // Splore saved a cart to the shelf; coming back puts it there.
    write_cart(d.path(), "jelpi.p8", p8_with_label('j').as_bytes());
    a.back_from_outside();
    assert!(
        matches!(a.phase(), Phase::Ejecting { cart, .. } if cart == pico8::SPLORE),
        "{:?}",
        a.phase()
    );
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert_eq!(a.selected_stem(), Some(pico8::SPLORE));
    assert!(
        d.path().join("Labels/PICO8/jelpi.png").is_file(),
        "a cart new to the shelf gets its label"
    );
    assert!(
        a.shelf_stems().contains(&"jelpi"),
        "a cart new to the shelf is on it: {:?}",
        a.shelf_stems()
    );
}

#[test]
fn pico8_never_wears_the_game_boy_colors_bezel_or_overlay() {
    let d = TempDir::new().unwrap();
    write_cart(d.path(), "celeste.p8", b"");
    slot::root::ensure(d.path());
    common::clocked(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.bezel_gbc = slot_store::BezelPick::Default;
    state.overlay_gbc = Some("frame.png".into());
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let a = App::boot(d.path());
    assert_eq!(
        a.resolved_bezel(Platform::Gbc),
        slot_store::BezelPick::Default,
        "the Game Boy Color keeps its own"
    );
    assert_eq!(
        a.resolved_bezel(Platform::Pico8),
        slot_store::BezelPick::None,
        "PICO-8 draws its whole screen, so its power-on has nothing around it"
    );
    assert!(a.resolved_overlay(Platform::Pico8).is_none());
}

#[test]
fn the_in_game_menu_opens_over_a_fake08_cart_on_every_row() {
    let d = TempDir::new().unwrap();
    let (mut a, _turn) = playing_on_fake08(d.path());
    assert!(matches!(a.phase(), Phase::Playing { cart } if cart == "celeste"));
    a.apply(slot_input::Action::QuickMenu);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(a.in_game_menu(), Some(slot_ui::QuickRow::Resume));
    let hidden = a.in_game_hidden();
    for row in [
        slot_ui::QuickRow::Bezel,
        slot_ui::QuickRow::Overlay,
        slot_ui::QuickRow::Rewind,
        slot_ui::QuickRow::ColourCorrection,
        slot_ui::QuickRow::Blending,
        slot_ui::QuickRow::Stretch,
        slot_ui::QuickRow::GameSelect,
    ] {
        assert!(hidden.contains(&row), "{row:?} shows for PICO-8");
    }
    // Drawing a row asks for its value: PICO-8 once had no Scale or Shader of its own, and
    // the row asked itself again until the stack ran out, freezing slot as the menu opened.
    for row in slot_ui::QuickRow::ALL {
        let _ = a.quick_value(row);
    }
    for _ in 0..30 {
        let mut out = Vec::new();
        a.draw(&mut out);
        assert!(!out.is_empty());
        a.apply(slot_input::Action::GbaDown(Btn::Down));
        a.apply(slot_input::Action::GbaUp(Btn::Down));
        a.update(1.0 / 60.0);
    }
}

#[test]
fn pico8_keeps_its_own_screen_settings_apart_from_the_game_boy_colors() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    common::clocked(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.shader_gbc = slot_store::Shader::Lcd3x;
    state.scale_gbc = slot_store::Scale::Fit;
    state.pico8.shader = slot_store::Shader::Shimmerless;
    state.pico8.scale = slot_store::Scale::Fit;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let back = slot_store::read_slot_state(d.path());
    assert_eq!(back.pico8.shader, slot_store::Shader::Shimmerless);
    assert_eq!(back.pico8.scale, slot_store::Scale::Fit);
    assert_eq!(back.shader_gbc, slot_store::Shader::Lcd3x);
    let a = App::boot(d.path());
    assert_ne!(
        a.quick_value(slot_ui::QuickRow::Pico8Shader),
        a.quick_value(slot_ui::QuickRow::GbcShader),
        "PICO-8's shader is its own, not the Game Boy Color's"
    );
    assert_eq!(
        a.scale_choices(Platform::Pico8),
        vec![slot_store::Scale::Integer, slot_store::Scale::Fit],
        "PICO-8 has no SP frame to fit"
    );
    assert!(a.stretch_choices(Platform::Pico8).is_empty());
    assert!(!a.colour_correction_for(Platform::Pico8));
    assert_eq!(a.blending_for(Platform::Pico8), slot_store::Blending::Off);
    assert!(
        !slot_store::GameButton::of(Platform::Pico8).contains(&slot_store::GameButton::Select),
        "PICO-8 has no select button"
    );
}

/// A PICO-8 cart playing on fake-08 (the mock core stands in for it here). Holds the
/// `SLOT_RUN` turn, so no other test's loading mark lands in this one's run folder.
fn playing_on_fake08(root: &Path) -> (App, std::sync::MutexGuard<'static, ()>) {
    let turn = hand_off_through(&root.join("run"));
    write_cart(root, "celeste.p8", b"");
    slot::root::ensure(root);
    std::fs::write(root.join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(root);
    let mut state = slot_store::read_slot_state(root);
    state.cart = Some("celeste".into());
    state.cart_platform = Some(Platform::Pico8);
    state.clock_set = true;
    slot_store::write_slot_state(root, &state).unwrap();
    let mut a = App::boot(root);
    for _ in 0..600 {
        a.on_core_ready();
        a.update(1.0 / 60.0);
        if matches!(a.phase(), Phase::Playing { .. }) {
            break;
        }
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }), "{:?}", a.phase());
    (a, turn)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(slot_input::Action::GbaDown(btn));
    a.apply(slot_input::Action::GbaUp(btn));
    a.update(1.0 / 60.0);
}

fn down_to(a: &mut App, row: slot_ui::QuickRow) {
    for _ in 0..20 {
        if a.in_game_menu() == Some(row) {
            return;
        }
        press(a, Btn::Down);
    }
    panic!("never reached {row:?}, on {:?}", a.in_game_menu());
}

#[test]
fn pico8s_buttons_go_by_its_own_names_in_the_in_game_menu() {
    use slot_ui::{QuickMenuFaces, QuickRow, TexId};
    let d = TempDir::new().unwrap();
    let (mut a, _turn) = playing_on_fake08(d.path());
    let id = TexId::from_raw;
    let own = QuickRow::ALL.len();
    a.set_quick_menu_faces(QuickMenuFaces {
        labels: (0..own + QuickRow::PICO8_NAMED.len())
            .map(|i| [(id(10_000 + 2 * i), 80, 40), (id(10_001 + 2 * i), 80, 40)])
            .collect(),
        pointer: (id(700), 16, 40),
        values: Vec::new(),
        legend: [(id(400), 70); 8],
        legend_light: [(id(400), 70); 8],
        descriptions: [(id(410), 300, 44), (id(411), 340, 44)],
    });
    a.apply(slot_input::Action::QuickMenu);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    down_to(&mut a, QuickRow::Settings);
    press(&mut a, Btn::A);
    down_to(&mut a, QuickRow::PlayControls);
    press(&mut a, Btn::A);
    down_to(&mut a, QuickRow::GameA);
    let mut out = Vec::new();
    a.draw(&mut out);
    let drawn = |tex: TexId| {
        out.iter()
            .any(|d| matches!(d, slot_ui::Draw::Tex { tex: t, .. } if *t == tex))
    };
    let lit = |i: usize| id(10_001 + 2 * i);
    let dim = |i: usize| id(10_000 + 2 * i);
    assert_eq!(QuickRow::GameA.pico8_label(), Some("X Button"));
    assert_eq!(QuickRow::GameB.pico8_label(), Some("O Button"));
    assert_eq!(QuickRow::GameStart.pico8_label(), Some("Pause"));
    assert!(drawn(lit(own)), "the core's A is not called X on PICO-8");
    assert!(drawn(dim(own + 1)), "the core's B is not called O on PICO-8");
    assert!(drawn(dim(own + 2)), "Start is not called Pause on PICO-8");
    assert!(!drawn(lit(QuickRow::GameA.index())), "A still goes by the Game Boy's name");
    assert!(!drawn(dim(QuickRow::GameSelect.index())), "PICO-8 has no select");
}

#[test]
fn the_cart_waits_in_the_slot_while_pico8_is_still_quitting() {
    let d = TempDir::new().unwrap();
    let _turn = hand_off_through(&d.path().join("run"));
    one_pico8_cart(d.path());
    let mut a = App::boot(d.path());
    to_pico8_shelf(&mut a);
    hand_off_selected(&mut a);
    a.back_from_outside();
    a.set_outside_quitting(true);
    for _ in 0..180 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Ejecting { .. }) && a.seat() == 1.0,
        "the cart left the slot while PICO-8 still had the sound: {:?}",
        a.phase()
    );
    a.set_outside_quitting(false);
    let mut frames = 0;
    while !matches!(a.phase(), Phase::Shelf) {
        a.update(1.0 / 60.0);
        frames += 1;
        assert!(frames < 120, "never ejected: {:?}", a.phase());
    }
    assert!(
        frames < 60,
        "the eject took {frames} frames once PICO-8 had quit"
    );
}

fn favourites(root: &Path, text: &str) {
    let home = pico8::home_dir(root);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("favourites.txt"), text).unwrap();
}

fn bbs_cart(root: &Path, dir: &str, id: &str, bytes: &[u8]) {
    let dir = pico8::home_dir(root).join("bbs").join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{id}.p8.png")), bytes).unwrap();
}

/// Lines as PICO-8 writes them: a BBS cart, a numbered one, one PICO-8 took
/// for a local cart, and one no BBS id could be.
const FAVOURITES: &str = "\
|kalikan_menu-6        |kalikan_menu         |1794   |louiechapm       |                     |kalikan
|56576                 |56575                |1794   |krystman         |                     |mai-chan's sweet buns
|                     |                     |0      |                 |bbs/carts/dank_tomb-0.p8.png |dank_tomb-0
|../../escape          |x                    |0      |                 |                     |escape
";

#[test]
fn splore_favourites_are_read_with_their_titles() {
    let favs = pico8::parse_favourites(FAVOURITES);
    let got: Vec<(&str, &str)> = favs
        .iter()
        .map(|f| (f.id.as_str(), f.title.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("kalikan_menu-6", "kalikan"),
            ("56576", "mai-chan's sweet buns"),
            ("dank_tomb-0", "dank_tomb-0"),
        ]
    );
}

#[test]
fn bbs_carts_live_under_the_start_of_their_id() {
    assert_eq!(
        pico8::bbs_url("celeste_classic-2").as_deref(),
        Some("https://www.lexaloffle.com/bbs/cposts/ce/celeste_classic-2.p8.png")
    );
    assert_eq!(
        pico8::bbs_url("15133").as_deref(),
        Some("https://www.lexaloffle.com/bbs/cposts/1/15133.p8.png")
    );
    assert_eq!(pico8::bbs_url("../x"), None);
}

#[test]
fn a_favourite_is_named_on_the_shelf_by_its_title() {
    assert_eq!(
        pico8::shelf_name("mai-chan's sweet buns", "56576"),
        "Mai-chan's Sweet Buns"
    );
    assert_eq!(pico8::shelf_name("a/b: c?", "x-1"), "Ab C");
    assert_eq!(pico8::shelf_name("...", "x-1"), "x-1");
    assert_eq!(pico8::shelf_name("splore", "x-1"), "x-1");
}

#[test]
fn splore_favourites_go_on_the_shelf_once() {
    let d = TempDir::new().unwrap();
    favourites(d.path(), FAVOURITES);
    let cart = png(160, 205, |_, _| [0xff, 0, 0x4d, 0xff]);
    bbs_cart(d.path(), "carts", "kalikan_menu-6", &cart);
    bbs_cart(d.path(), "5", "56576", &cart);
    let mut asked = Vec::new();
    let added = pico8::shelve_favourites(d.path(), |id| {
        asked.push(id.to_string());
        pico8::Fetched::Cart(cart.clone())
    });
    assert_eq!(added, 3);
    assert_eq!(asked, ["dank_tomb-0"], "asked the BBS for a cart Splore had");
    let dir = pico8::carts_dir(d.path());
    for name in ["Kalikan", "Mai-chan's Sweet Buns", "Dank_tomb-0"] {
        assert!(dir.join(format!("{name}.p8.png")).is_file(), "{name}");
    }
    let carts = slot_store::scan(d.path()).unwrap();
    assert!(carts.iter().any(|c| c.stem == "Kalikan"));

    std::fs::remove_file(dir.join("Kalikan.p8.png")).unwrap();
    let again = pico8::shelve_favourites(d.path(), |_| panic!("asked the BBS again"));
    assert_eq!(again, 0);
    assert!(
        !dir.join("Kalikan.p8.png").exists(),
        "a favourite taken off the shelf came back"
    );

    pico8::stock_shelf(d.path());
    assert!(d
        .path()
        .join("Labels/PICO8/Mai-chan's Sweet Buns.png")
        .is_file());
}

#[test]
fn a_cart_unfavourited_in_splore_comes_off_the_shelf() {
    let d = TempDir::new().unwrap();
    let kalikan = png(160, 205, |_, _| [0xff, 0, 0x4d, 0xff]);
    let buns = png(160, 205, |_, _| [0, 0xff, 0x4d, 0xff]);
    bbs_cart(d.path(), "carts", "kalikan_menu-6", &kalikan);
    bbs_cart(d.path(), "5", "56576", &buns);
    favourites(d.path(), FAVOURITES);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    write_cart(d.path(), "mine.p8", b"pico-8 cartridge");
    pico8::write_labels(d.path());
    slot_store::write_selected_core(d.path(), Platform::Pico8, "Kalikan", Core::Pico8).unwrap();
    let dir = pico8::carts_dir(d.path());
    let label = d.path().join("Labels/PICO8/Kalikan.png");
    assert!(dir.join("Kalikan.p8.png").is_file());
    assert!(label.is_file());

    // Kalikan is unfavourited; the buns stay. One list without it might be
    // one cut short: it comes off once a second is without it too.
    favourites(d.path(), &FAVOURITES.lines().skip(1).collect::<Vec<_>>().join("\n"));
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(dir.join("Kalikan.p8.png").is_file(), "came off after one list");
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(!dir.join("Kalikan.p8.png").exists(), "the unfavourited cart stayed");
    assert!(!label.exists(), "its label stayed");
    assert_eq!(
        slot_store::read_selected_cores(d.path()).get("PICO8/Kalikan"),
        None,
        "its core stayed picked"
    );
    assert!(dir.join("Mai-chan's Sweet Buns.p8.png").is_file());
    assert!(dir.join("mine.p8").is_file(), "a cart the owner put there went");

    // Favourited again, it comes back.
    favourites(d.path(), FAVOURITES);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(dir.join("Kalikan.p8.png").is_file(), "a favourite again stayed off");
}

const BACKROOMS: &str = "|pico_backrooms-1 |pico_backrooms |0 |a | |pico_backrooms\n";
const OTHER: &str = "|other-0 |other |0 |a | |other\n";

fn shelved(root: &Path) -> String {
    std::fs::read_to_string(root.join("Config/pico8_favourites.txt")).unwrap_or_default()
}

fn record(root: &Path, text: &str) {
    std::fs::create_dir_all(root.join("Config")).unwrap();
    std::fs::write(root.join("Config/pico8_favourites.txt"), text).unwrap();
}

#[test]
fn a_favourite_shelved_before_slot_kept_its_file_still_comes_off() {
    let d = TempDir::new().unwrap();
    let cart = png(160, 205, |_, _| [0xff, 0, 0x4d, 0xff]);
    bbs_cart(d.path(), "carts", "pico_backrooms-1", &cart);
    bbs_cart(d.path(), "carts", "other-0", b"\x89PNG\r\n\x1a\nother");
    write_cart(d.path(), "Pico_backrooms.p8.png", &cart);
    // The owner's own copy, byte for byte, under a name of theirs.
    write_cart(d.path(), "Backrooms.p8.png", &cart);
    write_cart(d.path(), "Other.p8.png", b"\x89PNG\r\n\x1a\nother");
    record(d.path(), "pico_backrooms-1\nother-0\n");
    // At boot, while it is still a favourite, the cart slot wrote is found
    // under the name slot gave it.
    favourites(d.path(), &format!("{BACKROOMS}{OTHER}"));
    pico8::stock_shelf(d.path());
    assert_eq!(
        shelved(d.path()),
        "pico_backrooms-1\tPico_backrooms.p8.png\nother-0\tOther.p8.png\n"
    );
    favourites(d.path(), OTHER);
    pico8::shelve_favourites(d.path(), |_| panic!("asked the BBS"));
    pico8::shelve_favourites(d.path(), |_| panic!("asked the BBS"));
    let dir = pico8::carts_dir(d.path());
    assert!(!dir.join("Pico_backrooms.p8.png").exists());
    assert!(dir.join("Backrooms.p8.png").is_file(), "the owner's copy went");
    assert!(dir.join("Other.p8.png").is_file());
    assert_eq!(shelved(d.path()), "other-0\tOther.p8.png\n");
}

#[test]
fn a_favourite_shelved_before_slot_kept_its_file_leaves_a_copy_by_another_name() {
    let d = TempDir::new().unwrap();
    let cart = png(160, 205, |_, _| [0xff, 0, 0x4d, 0xff]);
    bbs_cart(d.path(), "carts", "pico_backrooms-1", &cart);
    bbs_cart(d.path(), "carts", "other-0", b"\x89PNG\r\n\x1a\nother");
    write_cart(d.path(), "Backrooms.p8.png", &cart);
    record(d.path(), "pico_backrooms-1\n");
    favourites(d.path(), &format!("{BACKROOMS}{OTHER}"));
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    favourites(d.path(), OTHER);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(
        pico8::carts_dir(d.path()).join("Backrooms.p8.png").is_file(),
        "a copy slot never named was taken for slot's"
    );
}

#[test]
fn an_empty_or_cut_short_favourites_list_takes_nothing_off() {
    let d = TempDir::new().unwrap();
    let cart = png(160, 205, |_, _| [0xff, 0, 0x4d, 0xff]);
    bbs_cart(d.path(), "carts", "kalikan_menu-6", &cart);
    bbs_cart(d.path(), "5", "56576", &cart);
    favourites(d.path(), FAVOURITES);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    let dir = pico8::carts_dir(d.path());
    let kalikan = dir.join("Kalikan.p8.png");
    let buns = dir.join("Mai-chan's Sweet Buns.p8.png");
    assert!(kalikan.is_file() && buns.is_file());
    // PICO-8 killed as it wrote the list: nothing of it, or a line cut off
    // before its id was whole.
    let cut = &FAVOURITES[..FAVOURITES.find("|56576").unwrap() + 4];
    for text in ["", "\n", cut, cut, "", ""] {
        favourites(d.path(), text);
        pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
        assert!(kalikan.is_file() && buns.is_file(), "{text:?} took a cart off");
    }
    assert!(!shelved(d.path()).contains("missed"));
}

#[test]
fn a_favourite_comes_off_after_two_lists_from_splore_in_a_row() {
    let d = TempDir::new().unwrap();
    let cart = png(160, 205, |_, _| [0xff, 0, 0x4d, 0xff]);
    bbs_cart(d.path(), "carts", "pico_backrooms-1", &cart);
    bbs_cart(d.path(), "carts", "other-0", b"\x89PNG\r\n\x1a\nother");
    favourites(d.path(), &format!("{BACKROOMS}{OTHER}"));
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    let backrooms = pico8::carts_dir(d.path()).join("Pico_backrooms.p8.png");
    assert!(backrooms.is_file());

    // Missed once, then back: the count starts again.
    favourites(d.path(), OTHER);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(shelved(d.path()).contains("pico_backrooms-1\tPico_backrooms.p8.png\tmissed\n"));
    favourites(d.path(), &format!("{BACKROOMS}{OTHER}"));
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(!shelved(d.path()).contains("missed"));
    favourites(d.path(), OTHER);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(backrooms.is_file(), "came off after one list");

    // The list read at boot, or left by a PICO-8 that was killed, does not
    // count: it may be the same one, or one cut short.
    pico8::stock_shelf(d.path());
    pico8::shelve_new_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(backrooms.is_file(), "a list that does not count took it off");
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(!backrooms.exists(), "two lists without it left it on");
}

#[test]
fn a_cart_the_owner_has_already_stays_theirs() {
    let d = TempDir::new().unwrap();
    let cart = png(160, 205, |_, _| [0xff, 0, 0x4d, 0xff]);
    bbs_cart(d.path(), "carts", "pico_backrooms-1", &cart);
    bbs_cart(d.path(), "carts", "other-0", b"\x89PNG\r\n\x1a\nother");
    // Copied in by hand under the very name slot would give it.
    write_cart(d.path(), "Pico_backrooms.p8.png", &cart);
    favourites(d.path(), &format!("{BACKROOMS}{OTHER}"));
    let added = pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert_eq!(added, 1, "only Other went on");
    assert_eq!(
        shelved(d.path()),
        "pico_backrooms-1\t\nother-0\tOther.p8.png\n"
    );
    favourites(d.path(), OTHER);
    for _ in 0..3 {
        pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    }
    let dir = pico8::carts_dir(d.path());
    assert!(dir.join("Pico_backrooms.p8.png").is_file(), "the owner's cart went");
    assert!(!dir.join("Pico_backrooms (pico_backrooms-1).p8.png").exists());
}

#[test]
fn a_favourites_list_slot_cannot_read_takes_nothing_off() {
    let d = TempDir::new().unwrap();
    let cart = png(160, 205, |_, _| [0xff, 0, 0x4d, 0xff]);
    bbs_cart(d.path(), "carts", "kalikan_menu-6", &cart);
    favourites(d.path(), FAVOURITES);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    let kalikan = pico8::carts_dir(d.path()).join("Kalikan.p8.png");
    assert!(kalikan.is_file());
    favourites(d.path(), "a list in some new format\n");
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(kalikan.is_file(), "an unreadable list took a cart off");
    std::fs::remove_file(pico8::home_dir(d.path()).join("favourites.txt")).unwrap();
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    assert!(kalikan.is_file(), "a missing list took a cart off");
}

/// A `.p8.png` hiding `code` at 0x4300 of its ROM, in the two low bits of each
/// pixel's channels, as PICO-8 saves one.
fn png_cart(code: &[u8]) -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x4300..0x4300 + code.len()].copy_from_slice(code);
    png(160, 205, |x, y| {
        let b = rom.get((y * 160 + x) as usize).copied().unwrap_or(0);
        let low = |v: u8, shift: u8| 0xa0 | (v >> shift & 3);
        [low(b, 4), low(b, 2), low(b, 0), 0xfc | (b >> 6)]
    })
}

/// A PXA stream as PICO-8 writes one, from literals and back-references.
enum Pxa<'a> {
    Text(&'a [u8]),
    Back { offset: usize, len: usize },
}

fn pxa(parts: &[Pxa]) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let put = |bits: &mut Vec<bool>, v: usize, n: usize| {
        for i in 0..n {
            bits.push(v >> i & 1 == 1);
        }
    };
    let mut mtf: Vec<u8> = (0..=255).collect();
    let mut length = 0;
    for part in parts {
        match part {
            Pxa::Text(text) => {
                for &ch in *text {
                    let n = mtf.iter().position(|&c| c == ch).unwrap();
                    mtf.remove(n);
                    mtf.insert(0, ch);
                    let mut nbits = 4;
                    while n >= (1 << (nbits + 1)) - 16 {
                        nbits += 1;
                    }
                    put(&mut bits, 1, 1);
                    for _ in 4..nbits {
                        put(&mut bits, 1, 1);
                    }
                    put(&mut bits, 0, 1);
                    put(&mut bits, n + 16 - (1 << nbits), nbits);
                    length += 1;
                }
            }
            Pxa::Back { offset, len } => {
                put(&mut bits, 0, 1);
                put(&mut bits, 0, 1); // 15-bit offset
                put(&mut bits, offset - 1, 15);
                let mut left = len - 3;
                while left >= 7 {
                    put(&mut bits, 7, 3);
                    left -= 7;
                }
                put(&mut bits, left, 3);
                length += len;
            }
        }
    }
    let mut body = vec![0u8; bits.len().div_ceil(8)];
    for (i, bit) in bits.iter().enumerate() {
        body[i / 8] |= (*bit as u8) << (i % 8);
    }
    let total = 8 + body.len();
    let mut out = b"\0pxa".to_vec();
    out.extend_from_slice(&[(length >> 8) as u8, length as u8, (total >> 8) as u8, total as u8]);
    out.extend(body);
    out
}

#[test]
fn a_carts_code_is_read_however_it_is_stored() {
    let text = concat!(
        "pico-8 cartridge // http://www.pico-8.com\nversion 41\n",
        "__lua__\nload(\"#two\")\n__gfx__\n00\n"
    );
    assert_eq!(
        pico8::cart_code(text.as_bytes()).as_deref(),
        Some("\nload(\"#two\")")
    );
    assert_eq!(
        pico8::cart_code(&png_cart(b"print(1)\0junk")).as_deref(),
        Some("print(1)")
    );
    let packed = pxa(&[
        Pxa::Text(b"load(\"#lvl\")\n"),
        Pxa::Back { offset: 13, len: 13 },
        Pxa::Text(b"-- the end"),
    ]);
    assert_eq!(
        pico8::cart_code(&png_cart(&packed)).as_deref(),
        Some("load(\"#lvl\")\nload(\"#lvl\")\n-- the end")
    );
    // The old compression: `pr` from the table, then a copy of both.
    let legacy = [b':', b'c', b':', 0, 0, 4, 0, 0, 0x1c, 0x1e, 0x3c, 0x02];
    assert_eq!(pico8::cart_code(&png_cart(&legacy)).as_deref(), Some("prpr"));
    assert_eq!(pico8::cart_code(b"\x89PNG not a picture"), None);
}

#[test]
fn the_bbs_carts_a_cart_loads_are_found_in_its_code() {
    let code = r##"
        load("#level_2")
        load '#level_3-1'
        load"#level_2"
        load ( "#boss" , "back to menu")
        reload(0x2000, 0x2000, 0x1000, "#notthis")
        load("local.p8")
        load("#"..name)
        overload("#nope")
    "##;
    assert_eq!(pico8::bbs_loads(code), ["level_2", "level_3-1", "boss"]);
}

#[test]
fn carts_a_shelf_game_loads_are_fetched_into_splores_folder() {
    let d = TempDir::new().unwrap();
    write_cart(
        d.path(),
        "Big Game.p8",
        b"pico-8 cartridge\n__lua__\nload(\"#big_game_2\")\n",
    );
    let second = png_cart(b"load(\"#big_game_3\")");
    let third = png_cart(b"print('the end')");
    let mut asked = Vec::new();
    let added = pico8::fetch_loaded_carts(
        d.path(),
        |name| {
            asked.push(name.to_string());
            pico8::Fetched::Cart(format!("lid:{name}-4\nmid:{name}\n").into_bytes())
        },
        |id| match id {
            "big_game_2-4" => pico8::Fetched::Cart(second.clone()),
            "big_game_3-4" => pico8::Fetched::Cart(third.clone()),
            _ => pico8::Fetched::Missing,
        },
    );
    assert_eq!(added, 2);
    assert_eq!(asked, ["big_game_2", "big_game_3"]);
    let bbs = pico8::home_dir(d.path()).join("bbs/carts");
    assert_eq!(std::fs::read(bbs.join("big_game_2-4.p8.png")).unwrap(), second);
    assert!(bbs.join("big_game_3-4.p8.png").is_file());
    assert!(std::fs::read_to_string(bbs.join("temp-big_game_2.nfo"))
        .unwrap()
        .starts_with("lid:big_game_2-4"));
    let shelf = slot_store::scan(d.path()).unwrap();
    assert_eq!(shelf.len(), 1, "a loaded cart went on the shelf");

    let again = pico8::fetch_loaded_carts(
        d.path(),
        |_| panic!("asked the BBS for a cart it had"),
        |_| panic!("fetched a cart it had"),
    );
    assert_eq!(again, 0);
}

#[test]
fn offline_no_loaded_cart_is_fetched_and_none_is_half_written() {
    let d = TempDir::new().unwrap();
    write_cart(d.path(), "Big Game.p8", b"pico-8 cartridge\n__lua__\nload(\"#a\") load(\"#b\")\n");
    let mut asked = 0;
    let added = pico8::fetch_loaded_carts(
        d.path(),
        |_| {
            asked += 1;
            pico8::Fetched::Offline
        },
        |_| panic!("fetched while offline"),
    );
    assert_eq!((added, asked), (0, 1));
    assert!(!pico8::home_dir(d.path()).join("bbs/carts").exists());
}

#[test]
fn offline_the_bbs_is_asked_once_and_the_rest_wait() {
    let d = TempDir::new().unwrap();
    favourites(
        d.path(),
        "|one-0 |one |0 |a | |one\n|two-0 |two |0 |a | |two\n",
    );
    let mut asked = 0;
    let added = pico8::shelve_favourites(d.path(), |_| {
        asked += 1;
        pico8::Fetched::Offline
    });
    assert_eq!((added, asked), (0, 1));
    let cart = png(160, 205, |_, _| [0, 0, 0, 0xff]);
    let added = pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Cart(cart.clone()));
    assert_eq!(added, 2, "favourites missed offline go on next time");
}

#[test]
fn a_favourite_does_not_overwrite_a_cart_of_the_same_name() {
    let d = TempDir::new().unwrap();
    write_cart(d.path(), "Kalikan.p8.png", b"mine");
    favourites(d.path(), FAVOURITES);
    let cart = png(160, 205, |_, _| [0, 0, 0, 0xff]);
    bbs_cart(d.path(), "carts", "kalikan_menu-6", &cart);
    pico8::shelve_favourites(d.path(), |_| pico8::Fetched::Missing);
    let dir = pico8::carts_dir(d.path());
    assert_eq!(std::fs::read(dir.join("Kalikan.p8.png")).unwrap(), b"mine");
    assert!(dir.join("Kalikan (kalikan_menu-6).p8.png").is_file());
}

fn args(line: &[&str]) -> Vec<String> {
    line.iter().map(|s| s.to_string()).collect()
}

#[test]
fn splores_wget_lines_are_read() {
    let get = pico8::Wget::parse(&args(&[
        "https://carts.lexaloffle.com/celeste-2.p8.png",
        "-q",
        "-O",
        "/home/bbs/temp.p8.png",
    ]))
    .unwrap();
    assert_eq!(get.url, "https://carts.lexaloffle.com/celeste-2.p8.png");
    assert_eq!(get.out.as_deref(), Some(Path::new("/home/bbs/temp.p8.png")));
    assert_eq!(get.post, None);

    let post = pico8::Wget::parse(&args(&[
        "http://www.lexaloffle.com/bbs/x.php",
        "-q",
        "-O",
        "out",
        "--post-file=/tmp/body",
    ]))
    .unwrap();
    assert_eq!(post.post.as_deref(), Some(Path::new("/tmp/body")));
    assert_eq!(pico8::Wget::parse(&args(&["-q", "-O", "x"])), None);
}

#[test]
fn the_wget_script_runs_slot_without_pico8s_libraries() {
    let script = pico8::wget_script(&args(&[
        "/lib/ld-linux-aarch64.so.1",
        "/mnt/sd card/System/slot",
    ]));
    assert!(script.starts_with("#!/bin/sh\n"));
    assert!(script.contains("unset LD_PRELOAD LD_LIBRARY_PATH"));
    assert!(script.contains(
        "exec '/lib/ld-linux-aarch64.so.1' '/mnt/sd card/System/slot' --wget \"$@\""
    ));
    assert!(pico8::wget_script(&args(&["/it's"])).contains(r"'/it'\''s'"));
}

#[test]
fn wget_goes_first_on_pico8s_path() {
    let path = pico8::path_with(Path::new("/run/pico8-bin"), Some("/usr/bin:/bin".as_ref()));
    assert_eq!(path, "/run/pico8-bin:/usr/bin:/bin");
}

/// Serves one request with `status` and `body`, and hands back what was asked.
fn serve_once(status: &str, body: &'static [u8]) -> (String, std::thread::JoinHandle<String>) {
    use std::io::{BufRead as _, BufReader, Read as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/bbs/cpost_lister3.php?max=32", listener.local_addr().unwrap());
    let status = status.to_string();
    let served = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut head = String::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = n.trim().parse().unwrap();
            }
            head.push_str(&line);
            if line == "\r\n" {
                break;
            }
        }
        let mut posted = vec![0; length];
        reader.read_exact(&mut posted).unwrap();
        let mut stream = stream;
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        stream.write_all(body).unwrap();
        head + &String::from_utf8_lossy(&posted)
    });
    (url, served)
}

#[test]
fn slot_fetches_for_splore_as_wget_would() {
    let d = TempDir::new().unwrap();
    let out = d.path().join("list.txt");
    let (url, served) = serve_once("200 OK", b"cart list");
    let code = pico8::wget(&args(&[&url, "-q", "-O", out.to_str().unwrap()]));
    assert_eq!(code, 0);
    assert_eq!(std::fs::read(&out).unwrap(), b"cart list");
    assert!(served.join().unwrap().starts_with("GET /bbs/cpost_lister3.php?max=32 "));

    let body = d.path().join("body");
    std::fs::write(&body, b"fav=1").unwrap();
    let (url, served) = serve_once("200 OK", b"ok");
    let post = format!("--post-file={}", body.display());
    assert_eq!(pico8::wget(&args(&[&url, "-q", "-O", out.to_str().unwrap(), &post])), 0);
    let asked = served.join().unwrap();
    assert!(asked.starts_with("POST "), "{asked}");
    assert!(asked.ends_with("fav=1"), "{asked}");

    let (url, served) = serve_once("404 Not Found", b"");
    assert_eq!(pico8::wget(&args(&[&url, "-O", out.to_str().unwrap()])), 8);
    served.join().unwrap();

    let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", gone.local_addr().unwrap());
    drop(gone);
    assert_eq!(pico8::wget(&args(&[&url, "-O", out.to_str().unwrap()])), 4);
}

#[test]
fn a_favourite_as_pico8_0_2_7_writes_it() {
    let line = "|molemole-1           |molemole             |1794   |adam_atomic      |                     |mole mole\n";
    assert_eq!(
        pico8::parse_favourites(line),
        [pico8::Favourite {
            id: "molemole-1".into(),
            title: "mole mole".into()
        }]
    );
    assert_eq!(pico8::shelf_name("mole mole", "molemole-1"), "Mole Mole");
}

#[test]
fn a_host_that_never_resolves_is_given_up_on() {
    let wait = std::time::Duration::from_millis(600);
    let began = std::time::Instant::now();
    assert!(!pico8::resolves("https://no-such-host.invalid/x", wait));
    assert!(began.elapsed() >= wait);
    assert!(pico8::resolves("http://127.0.0.1:9/x", wait));
    assert!(pico8::resolves("http://localhost/x", wait));
}

#[test]
fn the_crt_look_is_pico8s_own_and_is_kept() {
    use slot_store::Shader;
    assert!(Shader::PICO8.contains(&Shader::Crt));
    assert!(
        !Shader::GB.contains(&Shader::Crt) && !Shader::GBA.contains(&Shader::Crt),
        "the CRT look is PICO-8's own"
    );
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.pico8.shader = Shader::Crt;
    state.shader_gb = Shader::Crt;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let back = slot_store::read_slot_state(d.path());
    assert_eq!(back.pico8.shader, Shader::Crt);
    assert_ne!(back.shader_gb, Shader::Crt, "the Game Boy has no CRT look");
}

#[test]
fn a_cart_on_fake08_gets_the_crt_look_too() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.pico8.shader = slot_store::Shader::Crt;
    state.shader_gba = slot_store::Shader::Grid;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let (a, _turn) = playing_on_fake08(d.path());
    assert_eq!(a.screen_shader(), slot_store::Shader::Crt);
    assert_eq!(a.screen_effect(), slot_gfx::ScreenEffect::Crt);
}

#[test]
fn glass_is_pico8s_own_and_transparent_the_game_boys() {
    use slot_store::Shader;
    assert!(Shader::PICO8.contains(&Shader::Glass));
    assert!(!Shader::PICO8.contains(&Shader::Transparent));
    assert!(Shader::GB.contains(&Shader::Transparent));
    assert!(!Shader::GB.contains(&Shader::Glass) && !Shader::GBA.contains(&Shader::Glass));
    assert!(!Shader::GBA.contains(&Shader::Transparent));
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.pico8.shader = Shader::Glass;
    state.shader_gb = Shader::Transparent;
    state.shader_gbc = Shader::Transparent;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let back = slot_store::read_slot_state(d.path());
    assert_eq!(back.pico8.shader, Shader::Glass);
    assert_eq!(back.shader_gb, Shader::Transparent);
    assert_eq!(back.shader_gbc, Shader::Transparent);
    state.pico8.shader = Shader::Transparent;
    state.shader_gb = Shader::Glass;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let back = slot_store::read_slot_state(d.path());
    assert_ne!(
        back.pico8.shader,
        Shader::Transparent,
        "PICO-8 has no Transparent"
    );
    assert_ne!(back.shader_gb, Shader::Glass, "the Game Boy has no Glass");
}

#[test]
fn circuit_is_pico8s_own() {
    use slot_store::Shader;
    assert!(Shader::PICO8.contains(&Shader::Circuit));
    assert!(!Shader::GB.contains(&Shader::Circuit));
    assert!(!Shader::GBA.contains(&Shader::Circuit));
    assert_eq!(Shader::parse("circuit"), Some(Shader::Circuit));
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.pico8.shader = Shader::Circuit;
    state.shader_gb = Shader::Circuit;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let back = slot_store::read_slot_state(d.path());
    assert_eq!(back.pico8.shader, Shader::Circuit);
    assert_ne!(back.shader_gb, Shader::Circuit, "the Game Boy has no Circuit");
}

#[test]
fn a_cart_on_fake08_gets_circuit() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.pico8.shader = slot_store::Shader::Circuit;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let (a, _turn) = playing_on_fake08(d.path());
    assert_eq!(a.screen_shader(), slot_store::Shader::Circuit);
    assert_eq!(a.screen_effect(), slot_gfx::ScreenEffect::Circuit);
}

#[test]
fn tube_is_pico8s_own() {
    use slot_store::Shader;
    assert!(Shader::PICO8.contains(&Shader::Tube));
    assert!(!Shader::GB.contains(&Shader::Tube));
    assert!(!Shader::GBA.contains(&Shader::Tube));
    assert_eq!(Shader::parse("tube"), Some(Shader::Tube));
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.pico8.shader = Shader::Tube;
    state.shader_gb = Shader::Tube;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let back = slot_store::read_slot_state(d.path());
    assert_eq!(back.pico8.shader, Shader::Tube);
    assert_ne!(back.shader_gb, Shader::Tube, "the Game Boy has no Tube");
}

#[test]
fn a_cart_on_fake08_gets_tube() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.pico8.shader = slot_store::Shader::Tube;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let (a, _turn) = playing_on_fake08(d.path());
    assert_eq!(a.screen_shader(), slot_store::Shader::Tube);
    assert_eq!(a.screen_effect(), slot_gfx::ScreenEffect::Tube);
}

#[test]
fn a_cart_on_fake08_gets_glass() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    let mut state = slot_store::read_slot_state(d.path());
    state.pico8.shader = slot_store::Shader::Glass;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    let (a, _turn) = playing_on_fake08(d.path());
    assert_eq!(a.screen_shader(), slot_store::Shader::Glass);
    assert_eq!(a.screen_effect(), slot_gfx::ScreenEffect::Glass);
}

#[test]
fn an_answer_too_big_for_wget_is_the_servers_trouble_not_the_networks() {
    let d = TempDir::new().unwrap();
    let out = d.path().join("cart.p8.png");
    let big: &'static [u8] = Box::leak(vec![0u8; 9 << 20].into_boxed_slice());
    // The server may find slot hung up before it was done: its thread is
    // left to that.
    let (url, _) = serve_once("200 OK", big);
    let code = pico8::wget(&args(&[&url, "-q", "-O", out.to_str().unwrap()]));
    assert_eq!(code, 8, "Splore would take it for no network");
    assert!(!out.exists());
}

/// The first bytes of an ELF program for `machine`, little-endian.
fn elf(machine: u16) -> Vec<u8> {
    let mut header = b"\x7fELF\x01\x01\x01".to_vec();
    header.resize(16, 0);
    header.extend(2u16.to_le_bytes());
    header.extend(machine.to_le_bytes());
    header.resize(64, 0);
    header
}

const EM_ARM: u16 = 40;
const EM_X86_64: u16 = 62;

fn pico8_zip(path: &Path, entries: &[(&str, &[u8], u32)]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, body, mode) in entries {
        let opts = zip::write::SimpleFileOptions::default().unix_permissions(*mode);
        zip.start_file(*name, opts).unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap();
}

fn raspi_zip(path: &Path) {
    let arm = elf(EM_ARM);
    pico8_zip(
        path,
        &[
            ("pico-8/pico8_dyn", &arm, 0o644),
            ("pico-8/pico8", &arm, 0o644),
            ("pico-8/pico8.dat", b"dat", 0o644),
        ],
    );
}

#[test]
fn only_the_raspberry_pi_zip_counts_as_pico8() {
    let d = TempDir::new().unwrap();
    let bios = d.path().join("BIOS");
    let intel = elf(EM_X86_64);
    pico8_zip(
        &bios.join("pico-8_0.2.7_windows.zip"),
        &[
            ("pico-8/pico8.exe", b"MZ", 0o644),
            ("pico-8/pico8.dat", b"dat", 0o644),
        ],
    );
    pico8_zip(
        &bios.join("pico-8_0.2.7_osx.zip"),
        &[("PICO-8.app/Contents/MacOS/pico8", &intel, 0o755)],
    );
    pico8_zip(
        &bios.join("pico-8_0.2.7_amd64.zip"),
        &[
            ("pico-8/pico8", &intel, 0o755),
            ("pico-8/pico8.dat", b"dat", 0o644),
        ],
    );
    assert_eq!(pico8::find_zip(d.path()), None);
    assert!(!pico8::installed(d.path()), "no zip here runs on the handheld");
    assert!(matches!(pico8::unpack(d.path()), Ok(None)));

    let raspi = bios.join("pico-8_0.2.6b_raspi.zip");
    raspi_zip(&raspi);
    assert_eq!(pico8::find_zip(d.path()), Some(raspi));
    assert!(pico8::installed(d.path()));
}

#[test]
fn the_newest_raspberry_pi_zip_is_the_one() {
    let d = TempDir::new().unwrap();
    let bios = d.path().join("BIOS");
    for name in [
        "pico-8_0.2.9_raspi.zip",
        "pico-8_0.2.10_raspi.zip",
        "pico-8_0.2.10b_raspi.zip",
        "pico-8_0.2.2c_raspi.zip",
    ] {
        raspi_zip(&bios.join(name));
    }
    assert_eq!(
        pico8::find_zip(d.path()),
        Some(bios.join("pico-8_0.2.10b_raspi.zip"))
    );
    let v = pico8::zip_version;
    assert!(v("pico-8_0.2.9_raspi.zip") < v("pico-8_0.2.10_raspi.zip"));
    assert!(v("pico-8_0.2.6_raspi.zip") < v("pico-8_0.2.6b_raspi.zip"));
    assert!(v("pico-8_raspi.zip") < v("pico-8_0.1.0_raspi.zip"));
    assert_eq!(
        v("PICO-8_0.2.10_raspi.zip"),
        vec![(0, String::new()), (2, String::new()), (10, String::new())]
    );
}

#[test]
fn the_pc_build_unzipped_by_hand_is_not_pico8() {
    let d = TempDir::new().unwrap();
    let dir = pico8::install_dir(d.path());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pico8.dat"), b"dat").unwrap();
    std::fs::write(dir.join("pico8"), elf(EM_X86_64)).unwrap();
    assert_eq!(pico8::find_binary(&dir), None);
    assert!(!pico8::installed(d.path()));
    std::fs::write(dir.join("pico8"), elf(EM_ARM)).unwrap();
    assert_eq!(pico8::find_binary(&dir).unwrap().0, dir.join("pico8"));
    assert_eq!(pico8::elf_machine(&elf(EM_ARM)), Some(EM_ARM));
    assert_eq!(pico8::elf_machine(b"\x7fELF"), None);
    assert!(!pico8::for_another_machine(b"dyn"));
}

#[cfg(unix)]
#[test]
fn unpacked_binaries_run_as_themselves() {
    use std::os::unix::fs::PermissionsExt as _;
    let d = TempDir::new().unwrap();
    let arm = elf(EM_ARM);
    pico8_zip(
        &d.path().join("BIOS/pico-8_0.2.6b_raspi.zip"),
        &[
            ("pico-8/pico8_dyn", &arm, 0o644),
            ("pico-8/pico8.dat", b"dat", 0o644),
            ("pico-8/tool", b"#!/bin/sh\n", 0o755),
        ],
    );
    let (binary, _) = pico8::unpack(d.path()).unwrap().unwrap();
    assert!(pico8::runs_directly(&binary), "the binary can run itself");
    let dir = pico8::install_dir(d.path());
    assert!(pico8::runs_directly(&dir.join("tool")), "the zip's own mode is kept");
    assert!(!pico8::runs_directly(&dir.join("pico8.dat")));

    // One unpacked before slot kept the mode is put right.
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!pico8::runs_directly(&binary));
    pico8::unpack(d.path()).unwrap().unwrap();
    assert!(pico8::runs_directly(&binary));
}

#[test]
fn the_bbs_is_asked_within_the_time_given_and_never_again_for_a_missing_cart() {
    use std::time::Duration;
    let d = TempDir::new().unwrap();
    let budget = pico8::BbsBudget::new(d.path(), Duration::from_secs(60));
    let mut asked = Vec::new();
    let mut ask = |name: &str, answer: fn() -> pico8::Fetched| {
        budget.ask(name, |left| {
            assert!(left <= Duration::from_secs(60));
            asked.push(name.to_string());
            answer()
        })
    };
    let missing = || pico8::Fetched::Missing;
    assert!(matches!(ask("gone-0", missing), pico8::Fetched::Missing));
    assert!(matches!(ask("gone-0", || panic!("asked twice")), pico8::Fetched::Missing));
    assert!(matches!(ask("busy-0", || pico8::Fetched::Offline), pico8::Fetched::Offline));
    assert!(matches!(ask("here-0", || pico8::Fetched::Cart(vec![1])), pico8::Fetched::Cart(_)));
    assert_eq!(asked, ["gone-0", "busy-0", "here-0"]);
    budget.save();

    // Remembered the next time Splore closes; only what the BBS said it
    // does not have.
    let next = pico8::BbsBudget::new(d.path(), Duration::from_secs(60));
    assert!(matches!(
        next.ask("gone-0", |_| panic!("asked again")),
        pico8::Fetched::Missing
    ));
    assert!(matches!(
        next.ask("busy-0", |_| pico8::Fetched::Offline),
        pico8::Fetched::Offline
    ));

    // Out of time: nothing more is asked, and the shelf takes it as offline.
    let spent = pico8::BbsBudget::new(d.path(), Duration::ZERO);
    favourites(d.path(), FAVOURITES);
    let added = pico8::shelve_favourites(d.path(), |id| {
        spent.ask(id, |_| panic!("asked the BBS out of time"))
    });
    assert_eq!(added, 0);
}

#[test]
fn a_bbs_that_is_down_is_not_taken_for_a_missing_cart() {
    assert!(matches!(pico8::status_fetched(404), pico8::Fetched::Missing));
    assert!(matches!(pico8::status_fetched(410), pico8::Fetched::Missing));
    assert!(matches!(pico8::status_fetched(429), pico8::Fetched::Offline));
    assert!(matches!(pico8::status_fetched(503), pico8::Fetched::Offline));
}

#[test]
fn only_the_first_download_waits_for_the_network() {
    use std::time::Duration;
    let d = TempDir::new().unwrap();
    let file = d.path().join("network-wait");
    assert_eq!(pico8::take_network_wait(None), Duration::ZERO);
    assert_eq!(pico8::take_network_wait(Some(&file)), Duration::ZERO);
    pico8::give_network_wait(&file, Duration::from_secs(20)).unwrap();
    assert_eq!(pico8::take_network_wait(Some(&file)), Duration::from_secs(20));
    assert_eq!(pico8::take_network_wait(Some(&file)), Duration::ZERO);
    pico8::give_network_wait(&file, Duration::ZERO).unwrap();
    assert_eq!(pico8::take_network_wait(Some(&file)), Duration::ZERO);
    std::fs::write(&file, "9999\n").unwrap();
    assert!(pico8::take_network_wait(Some(&file)) <= Duration::from_secs(20));
}
