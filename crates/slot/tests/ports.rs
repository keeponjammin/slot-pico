mod common;

use std::io::Write as _;
use std::path::Path;

use slot::app::{App, Phase};
use slot::ports;
use slot_input::Btn;
use slot_store::{BLUE_LIGHT_MAX, DIM_MAX};
use slot_ui::Toast;
use tempfile::TempDir;

/// A zip of `(name, contents)`, a name ending in `/` a folder.
fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut out);
    let opts = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        match name.strip_suffix('/') {
            Some(dir) => zip.add_directory(dir, opts).unwrap(),
            None => {
                zip.start_file(*name, opts).unwrap();
                zip.write_all(bytes).unwrap();
            }
        }
    }
    zip.finish().unwrap();
    out.into_inner()
}

fn runtime_zip() -> Vec<u8> {
    zip_of(&[
        ("BIOS/", b""),
        ("BIOS/PORTS/", b""),
        ("BIOS/PORTS/bin/bash", b"bash"),
        ("BIOS/PORTS/lib/libSDL2-2.0.so.0", b"sdl"),
        ("BIOS/PORTS/PortMaster/control.txt", b"control"),
        ("BIOS/PORTS/VERSION", b"new"),
    ])
}

#[test]
fn the_runtime_comes_from_the_release_slot_is_or_else_the_newest() {
    let [own, newest] = ports::runtime_urls("1.16.0.9");
    assert_eq!(
        own,
        "https://github.com/keeponjammin/slot-pico/releases/download/v1.16.0.9/ports-runtime.zip"
    );
    assert_eq!(
        newest,
        "https://github.com/keeponjammin/slot-pico/releases/latest/download/ports-runtime.zip"
    );
}

#[test]
fn the_runtime_unpacks_in_place_of_the_old_one() {
    let d = TempDir::new().unwrap();
    let old = ports::runtime_dir(d.path());
    std::fs::create_dir_all(old.join("lib")).unwrap();
    std::fs::write(old.join("lib/stale.so"), b"old").unwrap();
    std::fs::write(old.join("VERSION"), b"old").unwrap();

    assert_eq!(ports::unpack_runtime(d.path(), &runtime_zip()), Ok(4));
    assert!(ports::installed(d.path()));
    assert_eq!(std::fs::read(old.join("VERSION")).unwrap(), b"new");
    assert!(
        !old.join("lib/stale.so").exists(),
        "the old runtime is gone"
    );
    assert!(!old.with_extension("part").exists());
    assert!(!old.with_extension("old").exists());
}

#[test]
fn a_zip_that_is_not_the_runtime_leaves_the_card_alone() {
    let d = TempDir::new().unwrap();
    let elsewhere = zip_of(&[
        ("BIOS/PORTS/bin/bash", b"bash"),
        ("BIOS/PORTS/PortMaster/control.txt", b"control"),
        ("System/slot", b"not ours to write"),
    ]);
    assert!(ports::unpack_runtime(d.path(), &elsewhere).is_err());
    assert!(!d.path().join("System/slot").exists());
    assert!(!ports::runtime_dir(d.path()).exists());

    let climbing = zip_of(&[("BIOS/PORTS/../../escape", b"x")]);
    assert!(ports::unpack_runtime(d.path(), &climbing).is_err());
    assert!(!d.path().parent().unwrap().join("escape").exists());

    let partial = zip_of(&[("BIOS/PORTS/lib/libSDL2-2.0.so.0", b"sdl")]);
    assert!(ports::unpack_runtime(d.path(), &partial).is_err());
    assert!(!ports::runtime_dir(d.path()).exists());
    assert!(!ports::runtime_dir(d.path()).with_extension("part").exists());

    assert!(ports::unpack_runtime(d.path(), b"not a zip").is_err());
}

fn to_ports_shelf(a: &mut App) {
    for _ in 0..10 {
        if a.shelf_platform_name() == Some("Ports") {
            return;
        }
        common::through(a, Btn::R1);
        for _ in 0..60 {
            a.update(1.0 / 60.0);
        }
    }
    panic!("no Ports shelf, on {:?}", a.shelf_platform_name());
}

#[test]
fn a_port_without_the_runtime_or_wifi_says_so_and_stays_on_the_shelf() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    std::fs::write(
        ports::ports_dir(d.path()).join("Abbaye.sh"),
        b"#!/bin/bash\n",
    )
    .unwrap();
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_ports_shelf(&mut a);
    assert_eq!(a.selected_stem(), Some("Abbaye"));
    common::through(&mut a, Btn::A);
    for _ in 0..10 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(a.toast(), Some(Toast::PortsNeedWifi));
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "the cart stays on the shelf: {:?}",
        a.phase()
    );
    assert!(a.handing_off().is_none());
}

#[test]
fn a_port_with_the_runtime_goes_into_the_slot_and_is_handed_off() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    ports::unpack_runtime(d.path(), &runtime_zip()).unwrap();
    let script = ports::ports_dir(d.path()).join("Abbaye.sh");
    std::fs::write(&script, b"#!/bin/bash\n").unwrap();
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    std::fs::create_dir_all(d.path().join("run")).unwrap();
    std::env::set_var(slot::loading_mark::RUN_VAR, d.path().join("run"));
    let mut a = App::boot(d.path());
    to_ports_shelf(&mut a);
    common::through(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Inserting { cart, .. } if cart == "Abbaye"),
        "a port goes into the slot like any cart: {:?}",
        a.phase()
    );
    for _ in 0..120 {
        if a.handing_off().is_some() {
            break;
        }
        a.update(1.0 / 60.0);
    }
    assert_eq!(
        a.take_hand_off(),
        Some(slot::outside::Outside::Port(script))
    );
}

#[test]
fn start_opens_a_floppy_on_its_disk_and_either_button_closes_it() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    std::fs::write(
        ports::ports_dir(d.path()).join("Abbaye.sh"),
        b"#!/bin/bash
",
    )
    .unwrap();
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_ports_shelf(&mut a);
    let settle = |a: &mut App| {
        for _ in 0..30 {
            a.update(1.0 / 60.0);
        }
    };

    for close in [Btn::A, Btn::B] {
        common::through(&mut a, Btn::Start);
        settle(&mut a);
        assert!(a.core_picker().is_some(), "START opens the floppy");
        // Nothing to pick: left and right leave it as it is.
        let open = a.core_picker();
        common::through(&mut a, Btn::Left);
        common::through(&mut a, Btn::Right);
        assert_eq!(a.core_picker(), open);
        common::through(&mut a, close);
        settle(&mut a);
        assert_eq!(a.core_picker(), None, "{close:?} closes it");
        assert!(
            matches!(a.phase(), Phase::Shelf),
            "{close:?} only closes it, the port stays on the shelf: {:?}",
            a.phase()
        );
    }
    assert!(
        slot_store::read_selected_cores(d.path()).is_empty(),
        "a port has no core to write"
    );
}

#[test]
fn the_runtime_and_ports_have_their_own_folders() {
    let root = Path::new("/card");
    assert_eq!(ports::runtime_dir(root), Path::new("/card/BIOS/PORTS"));
    assert_eq!(ports::ports_dir(root), Path::new("/card/Games/PORTS"));
    assert_eq!(ports::bash(root), Path::new("/card/BIOS/PORTS/bin/bash"));
}

#[test]
fn a_port_cannot_run_without_the_runtime() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path();
    assert!(!ports::installed(root));
    std::fs::create_dir_all(ports::runtime_dir(root).join("bin")).unwrap();
    std::fs::write(ports::bash(root), b"").unwrap();
    assert!(!ports::installed(root), "bash alone is not the runtime");
    std::fs::create_dir_all(ports::runtime_dir(root).join("PortMaster")).unwrap();
    std::fs::write(ports::runtime_dir(root).join("PortMaster/control.txt"), b"").unwrap();
    assert!(ports::installed(root));
}

#[test]
fn a_port_finds_portmaster_and_the_pad_through_its_environment() {
    let root = Path::new("/card");
    let env = ports::environment(
        root,
        &["map one".into(), "map two".into()],
        "/dev/input/event1",
    );
    let get = |k: &str| {
        env.iter()
            .find(|(key, _)| *key == k)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(get("SLOT_ROOT"), Some("/card"));
    assert_eq!(get("XDG_DATA_HOME"), Some("/card/BIOS/PORTS"));
    assert_eq!(get("HOME"), Some("/card/Saves/PORTS"));
    assert_eq!(get("SDL_GAMECONTROLLERCONFIG"), Some("map one\nmap two"));
    assert_eq!(get("SDL_JOYSTICK_DEVICE"), Some("/dev/input/event1"));
    let no_pads = ports::environment(root, &[], "");
    assert!(no_pads.iter().all(|(k, _)| *k != "SDL_JOYSTICK_DEVICE"));
}

#[test]
fn the_line_out_follows_slots_volume_curve() {
    assert_eq!(ports::lineout_step(0), 0, "silent is silent");
    assert_eq!(ports::lineout_step(100), ports::LINEOUT_MAX);
    // Half volume is a quarter of the amplitude, 12 dB down: 8 steps.
    assert_eq!(ports::lineout_step(50), ports::LINEOUT_MAX - 8);
    assert_eq!(
        ports::lineout_step(1),
        1,
        "the quietest volume is still heard"
    );
    let steps: Vec<u8> = (0..=100).map(ports::lineout_step).collect();
    assert!(
        steps.windows(2).all(|w| w[0] <= w[1]),
        "louder never goes quieter"
    );
}

#[test]
fn blue_light_and_dim_go_to_the_display_engine() {
    assert_eq!(ports::colour_temperature(0), 0);
    assert_eq!(
        ports::colour_temperature(BLUE_LIGHT_MAX),
        ports::COLOUR_TEMPERATURE_MAX
    );
    assert_eq!(ports::enhance_bright(0), ports::ENHANCE_BRIGHT_NORMAL);
    let dims: Vec<u8> = (0..=DIM_MAX).map(ports::enhance_bright).collect();
    assert!(
        dims.windows(2).all(|w| w[0] >= w[1]),
        "dimmer never goes brighter"
    );
    assert!(*dims.last().unwrap() > 0, "dimmest still shows the game");
}

/// The runtime of this slot's generation, with what the PortMaster cart
/// needs of it.
fn current_runtime_zip() -> Vec<u8> {
    let version = format!(
        "slot ports runtime {}\nSDL2 2.32.10\n",
        ports::RUNTIME_GENERATION
    );
    zip_of(&[
        ("BIOS/PORTS/bin/bash", b"bash"),
        ("BIOS/PORTS/bin/python3", b"python"),
        ("BIOS/PORTS/PortMaster/control.txt", b"slot's control"),
        ("BIOS/PORTS/PortMaster/mod_slot.txt", b"slot's mod"),
        ("BIOS/PORTS/PortMaster/pugwash", b"new pugwash"),
        ("BIOS/PORTS/PortMaster/libs/", b""),
        ("BIOS/PORTS/PortMaster/slot/control.txt", b"slot's control"),
        ("BIOS/PORTS/PortMaster/slot/mod_slot.txt", b"slot's mod"),
        ("BIOS/PORTS/PortMaster/slot/launch_hooks.txt", b"hooks"),
        ("BIOS/PORTS/VERSION", version.as_bytes()),
    ])
}

#[test]
fn the_portmaster_cart_is_stocked_once_with_its_label_and_stays_deleted() {
    let d = TempDir::new().unwrap();
    let cart = ports::ports_dir(d.path()).join("PortMaster.sh");
    let label = d.path().join("Labels/PORTS/PortMaster.png");
    ports::stock_shelf(d.path());
    assert_eq!(std::fs::read(&cart).unwrap(), ports::PORTMASTER_CART);
    assert_eq!(std::fs::read(&label).unwrap(), ports::PORTMASTER_LABEL);
    assert!(ports::is_portmaster(&cart));
    assert!(ports::is_portmaster(Path::new(
        "/card/Games/PORTS/portmaster.SH"
    )));
    assert!(!ports::is_portmaster(Path::new(
        "/card/Games/PORTS/Abbaye.sh"
    )));

    std::fs::remove_file(&label).unwrap();
    ports::stock_shelf(d.path());
    assert!(label.is_file(), "the cart gets its label back");

    std::fs::remove_file(&cart).unwrap();
    std::fs::remove_file(&label).unwrap();
    ports::stock_shelf(d.path());
    assert!(!cart.exists(), "a deleted PortMaster came back");
    assert!(!label.exists(), "no label for a cart that is gone");
}

#[test]
fn the_portmaster_cart_opens_portmasters_app_and_is_left_alone_by_it() {
    let text = String::from_utf8_lossy(ports::PORTMASTER_CART);
    assert!(text.starts_with("#!/bin/bash\n"));
    assert!(
        text.contains("PORTMASTER NO TOUCHY"),
        "PortMaster would sign it as a port"
    );
    assert!(text.contains("utils/pm_launch.txt\" slot"));
    assert!(!text.contains('\r'));
}

#[test]
fn the_portmaster_label_is_a_floppy_label_at_twice_its_size() {
    let decoder = png::Decoder::new(std::io::Cursor::new(ports::PORTMASTER_LABEL));
    let reader = decoder.read_info().unwrap();
    let info = reader.info();
    assert_eq!(
        (info.width, info.height),
        (slot_ui::FLOPPY_LABEL_W * 2, slot_ui::FLOPPY_LABEL_H * 2)
    );
}

#[test]
fn ports_run_with_any_runtime_and_portmaster_with_this_slots_generation() {
    let d = TempDir::new().unwrap();
    let port = Path::new("/card/Games/PORTS/Abbaye.sh");
    let portmaster = Path::new("/card/Games/PORTS/PortMaster.sh");
    assert_eq!(ports::runtime_generation(d.path()), 0);
    assert!(!ports::ready_for(d.path(), port));
    assert!(!ports::ready_for(d.path(), portmaster));

    ports::unpack_runtime(d.path(), &runtime_zip()).unwrap();
    assert_eq!(
        ports::runtime_generation(d.path()),
        1,
        "the first runtime named none"
    );
    assert!(ports::ready_for(d.path(), port));
    assert!(
        !ports::ready_for(d.path(), portmaster),
        "PortMaster needs Python"
    );

    ports::unpack_runtime(d.path(), &current_runtime_zip()).unwrap();
    assert_eq!(
        ports::runtime_generation(d.path()),
        ports::RUNTIME_GENERATION
    );
    assert!(ports::ready_for(d.path(), port));
    assert!(ports::ready_for(d.path(), portmaster));
}

#[test]
fn a_new_runtime_keeps_what_portmaster_got_since() {
    let d = TempDir::new().unwrap();
    ports::unpack_runtime(d.path(), &current_runtime_zip()).unwrap();
    let pm = ports::portmaster_dir(d.path());
    std::fs::create_dir_all(pm.join("config")).unwrap();
    std::fs::write(pm.join("config/config.json"), b"{\"disclaimer\": true}").unwrap();
    std::fs::write(pm.join("libs/love_11.5.squashfs"), b"runtime").unwrap();
    std::fs::write(pm.join("pugwash"), b"updated pugwash").unwrap();
    std::fs::write(pm.join("control.txt"), b"PortMaster's own control").unwrap();

    ports::unpack_runtime(d.path(), &current_runtime_zip()).unwrap();
    assert_eq!(
        std::fs::read(pm.join("config/config.json")).unwrap(),
        b"{\"disclaimer\": true}"
    );
    assert_eq!(
        std::fs::read(pm.join("libs/love_11.5.squashfs")).unwrap(),
        b"runtime"
    );
    assert_eq!(
        std::fs::read(pm.join("pugwash")).unwrap(),
        b"new pugwash",
        "what the runtime brings wins"
    );
    assert_eq!(
        std::fs::read(pm.join("control.txt")).unwrap(),
        b"slot's control"
    );
    assert!(!ports::runtime_dir(d.path()).with_extension("old").exists());
}

#[test]
fn slots_control_txt_is_put_back_after_portmaster_updated_itself() {
    let d = TempDir::new().unwrap();
    ports::unpack_runtime(d.path(), &current_runtime_zip()).unwrap();
    assert_eq!(ports::restore_control(d.path()), 0, "nothing to put back");
    let pm = ports::portmaster_dir(d.path());
    std::fs::write(pm.join("control.txt"), b"PortMaster's own control").unwrap();
    std::fs::remove_file(pm.join("mod_slot.txt")).unwrap();
    assert_eq!(ports::restore_control(d.path()), 2);
    assert_eq!(
        std::fs::read(pm.join("control.txt")).unwrap(),
        b"slot's control"
    );
    assert_eq!(
        std::fs::read(pm.join("mod_slot.txt")).unwrap(),
        b"slot's mod"
    );

    // The first runtime kept no copies: there is nothing to put back.
    let old = TempDir::new().unwrap();
    ports::unpack_runtime(old.path(), &runtime_zip()).unwrap();
    assert_eq!(ports::restore_control(old.path()), 0);
}

#[test]
fn portmasters_app_reads_the_pad_by_its_labels() {
    let positional = "19002cb4010000000100000000010000,ANBERNIC-keys,a:b1,b:b0,x:b2,y:b3,back:b6,start:b7,leftshoulder:b4,dpup:h0.1,platform:Linux,";
    assert_eq!(
        ports::as_labelled(positional),
        "19002cb4010000000100000000010000,ANBERNIC-keys,b:b1,a:b0,y:b2,x:b3,back:b6,start:b7,leftshoulder:b4,dpup:h0.1,platform:Linux,"
    );
    assert_eq!(
        ports::as_labelled(&ports::as_labelled(positional)),
        positional
    );

    let env = ports::environment(Path::new("/card"), &[positional.to_string()], "");
    let get = |k: &str| {
        env.iter()
            .find(|(key, _)| *key == k)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(get("SDL_GAMECONTROLLERCONFIG").as_deref(), Some(positional));
    assert_eq!(
        get("SLOT_GUI_GAMECONTROLLERCONFIG"),
        Some(ports::as_labelled(positional))
    );
}

#[test]
fn the_portmaster_cart_gets_this_slots_runtime_first() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    ports::unpack_runtime(d.path(), &runtime_zip()).unwrap();
    two_games(d.path());
    common::clocked(d.path());
    let mut a = App::boot(d.path());
    to_ports_shelf(&mut a);
    assert_eq!(a.selected_stem(), Some(ports::PORTMASTER));
    common::through(&mut a, Btn::A);
    for _ in 0..10 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(
        a.toast(),
        Some(Toast::PortsNeedWifi),
        "an older runtime has no Python for PortMaster"
    );
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert!(a.handing_off().is_none());
}

#[test]
fn ports_installed_in_portmaster_are_on_the_shelf_once_it_quits() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    ports::unpack_runtime(d.path(), &current_runtime_zip()).unwrap();
    two_games(d.path());
    common::clocked(d.path());
    std::fs::create_dir_all(d.path().join("run")).unwrap();
    std::env::set_var(slot::loading_mark::RUN_VAR, d.path().join("run"));
    let mut a = App::boot(d.path());
    to_ports_shelf(&mut a);
    assert_eq!(a.shelf_stems(), [ports::PORTMASTER]);
    common::through(&mut a, Btn::A);
    for _ in 0..120 {
        if a.handing_off().is_some() {
            break;
        }
        a.update(1.0 / 60.0);
    }
    let cart = ports::ports_dir(d.path()).join("PortMaster.sh");
    assert_eq!(a.take_hand_off(), Some(slot::outside::Outside::Port(cart)));

    // PortMaster installs a port: its script, and its folder.
    std::fs::write(
        ports::ports_dir(d.path()).join("Abombniball.sh"),
        b"#!/bin/bash\n",
    )
    .unwrap();
    std::fs::create_dir_all(ports::ports_dir(d.path()).join("abombniball")).unwrap();
    a.back_from_outside();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    assert_eq!(a.selected_stem(), Some(ports::PORTMASTER));
    assert!(
        a.shelf_stems().contains(&"Abombniball"),
        "the new port is on the shelf: {:?}",
        a.shelf_stems()
    );
}

/// Two games besides the PortMaster cart, which it needs to be on a shelf.
fn two_games(root: &Path) {
    std::fs::write(root.join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    std::fs::write(root.join("Games/GBA/Fusion.gba"), [0u8; 512]).unwrap();
}

fn has_portmaster(a: &App) -> bool {
    a.carts()
        .any(|c| c.platform == slot_store::Platform::Ports && c.stem == ports::PORTMASTER)
}

#[test]
fn the_portmaster_cart_joins_a_shelf_but_never_makes_one() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    common::clocked(d.path());
    assert!(
        !has_portmaster(&App::boot(d.path())),
        "an empty card stays empty"
    );

    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    let a = App::boot(d.path());
    assert!(!has_portmaster(&a), "a card of one game stays one");
    assert_eq!(a.carts().count(), 1);

    std::fs::write(d.path().join("Games/GBA/Fusion.gba"), [0u8; 512]).unwrap();
    assert!(has_portmaster(&App::boot(d.path())));
    assert!(
        ports::ports_dir(d.path()).join("PortMaster.sh").is_file(),
        "its file stays on the card throughout"
    );

    let mut state = slot_store::read_slot_state(d.path());
    state.kid_mode = slot_store::KidMode::Shelves;
    slot_store::write_slot_state(d.path(), &state).unwrap();
    assert!(
        !has_portmaster(&App::boot(d.path())),
        "PortMaster is no game for kid mode"
    );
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

/// A port as PortMaster installs one: its script, and its folder with a
/// `port.json` naming the script and the screenshot.
fn install_port(root: &Path, script: &str, dir: &str, shot: Option<&[u8]>) {
    let ports = ports::ports_dir(root);
    std::fs::create_dir_all(ports.join(dir)).unwrap();
    std::fs::write(ports.join(script), b"#!/bin/bash\n").unwrap();
    let info = serde_json::json!({
        "version": 4,
        "name": format!("{dir}.zip"),
        "items": [script, dir],
        "attr": {"title": dir, "image": {"screenshot": "screenshot.png"}},
    });
    std::fs::write(ports.join(dir).join("port.json"), info.to_string()).unwrap();
    if let Some(png) = shot {
        std::fs::write(ports.join(dir).join("screenshot.png"), png).unwrap();
    }
}

#[test]
fn a_ports_screenshot_is_the_one_its_port_json_names() {
    let d = TempDir::new().unwrap();
    install_port(
        d.path(),
        "Alex vs Bus.sh",
        "alexvsbus",
        Some(&png_of(4, 3, [9, 9, 9])),
    );
    install_port(d.path(), "Bare.sh", "bare", None);
    let ports = ports::ports_dir(d.path());
    assert_eq!(
        ports::screenshot(&ports.join("Alex vs Bus.sh")),
        Some(ports.join("alexvsbus/screenshot.png"))
    );
    assert_eq!(
        ports::screenshot(&ports.join("ALEX VS BUS.SH")),
        Some(ports.join("alexvsbus/screenshot.png")),
        "FAT does not mind the case"
    );
    assert_eq!(ports::screenshot(&ports.join("Bare.sh")), None);
    assert_eq!(ports::screenshot(&ports.join("Unknown.sh")), None);
    assert!(ports::boot_still(&ports.join("Bare.sh")).is_none());
    install_port(
        d.path(),
        "Abbaye.sh",
        "abbaye",
        Some(include_bytes!("fixtures/solid_scan.jpg")),
    );
    assert!(
        ports::boot_still(&ports.join("Abbaye.sh")).is_some(),
        "many ports come with a JPEG"
    );
    // An older port.json names no screenshot, as L'Abbaye des Morts's does.
    std::fs::create_dir_all(ports.join("old")).unwrap();
    std::fs::write(ports.join("Old.sh"), b"#!/bin/bash\n").unwrap();
    std::fs::write(
        ports.join("old/port.json"),
        r#"{"items": ["Old.sh", "old"], "attr": {"image": {}}}"#,
    )
    .unwrap();
    std::fs::write(
        ports.join("old/screenshot.jpg"),
        include_bytes!("fixtures/solid_scan.jpg"),
    )
    .unwrap();
    assert_eq!(
        ports::screenshot(&ports.join("Old.sh")),
        Some(ports.join("old/screenshot.jpg"))
    );
    assert!(
        ports::boot_still(&ports.join("PortMaster.sh")).is_some(),
        "PortMaster powers on with its label"
    );
}

#[test]
fn a_four_by_three_screenshot_is_fitted_to_the_panel_with_black_beside_it() {
    let (w, h) = (slot_gfx::SRC_W as usize, slot_gfx::SRC_H as usize);
    let red = [255u8, 0, 0, 255].repeat(640 * 480);
    let still = ports::still_of(&red, 640, 480).unwrap();
    assert_eq!(still.len(), w * h * 4);
    let px = |x: usize, y: usize| &still[(y * w + x) * 4..][..4];
    assert_eq!(px(0, h / 2), [0, 0, 0, 255], "black at the left");
    assert_eq!(px(w - 1, h / 2), [0, 0, 0, 255], "black at the right");
    assert_eq!(px(w / 2, 0), [0, 0, 255, 255], "red, as BGRA, to the top");
    assert_eq!(px(w / 2, h - 1), [0, 0, 255, 255], "and to the bottom");

    let wide = [0u8, 255, 0, 255].repeat(320 * 90);
    let still = ports::still_of(&wide, 320, 90).unwrap();
    let px = |x: usize, y: usize| &still[(y * w + x) * 4..][..4];
    assert_eq!(px(w / 2, 0), [0, 0, 0, 255], "black above a wide one");
    assert_eq!(px(0, h / 2), [0, 255, 0, 255], "which reaches both sides");
    assert!(ports::still_of(&[], 0, 0).is_none());
}

#[test]
fn a_port_powers_on_on_its_screenshot_before_it_is_handed_the_device() {
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    ports::unpack_runtime(d.path(), &runtime_zip()).unwrap();
    install_port(
        d.path(),
        "Abbaye.sh",
        "abbaye",
        Some(&png_of(64, 48, [200, 10, 10])),
    );
    std::fs::write(d.path().join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(d.path());
    std::fs::create_dir_all(d.path().join("run")).unwrap();
    std::env::set_var(slot::loading_mark::RUN_VAR, d.path().join("run"));
    let mut a = App::boot(d.path());
    to_ports_shelf(&mut a);
    assert_eq!(a.selected_stem(), Some("Abbaye"));
    common::through(&mut a, Btn::A);
    let mut lit_on_the_still = false;
    for _ in 0..240 {
        if a.handing_off().is_some() {
            break;
        }
        if a.panel_still().is_some() && a.screen_power() >= 1.0 {
            lit_on_the_still = true;
        }
        a.update(1.0 / 60.0);
        // The screenshot is read on a thread of its own.
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(
        a.handing_off().is_some(),
        "the port was never handed the device"
    );
    assert!(
        lit_on_the_still,
        "the screen came on, on the screenshot, before the hand-off"
    );
    let still = a.panel_still().expect("the screenshot stays on screen");
    assert_eq!(&still[..4], [0, 0, 0, 255], "black beside a 4:3 picture");
}
