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
    assert_eq!(a.core_picker(), None, "with nothing to get it over, the floppy stays shut");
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
    std::fs::write(ports::runtime_dir(root).join("VERSION"), b"").unwrap();
    assert!(
        !ports::installed(root),
        "files the card lost power over, at no length, are no runtime"
    );
    std::fs::write(ports::runtime_dir(root).join(ports::WHOLE), b"whole\n").unwrap();
    assert!(
        ports::installed(root),
        "marked whole once it was on the card"
    );
}

#[test]
fn a_runtime_from_before_the_mark_still_plays_but_one_cut_off_does_not() {
    let d = TempDir::new().unwrap();
    let root = d.path();
    let dir = ports::runtime_dir(root);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::create_dir_all(dir.join("PortMaster")).unwrap();
    std::fs::write(ports::bash(root), b"bash").unwrap();
    std::fs::write(dir.join("PortMaster/control.txt"), b"control").unwrap();
    assert!(!ports::installed(root), "no VERSION: cut off as it went in");
    std::fs::write(dir.join("VERSION"), b"slot ports runtime 4\n").unwrap();
    assert!(
        ports::installed(root),
        "a runtime unpacked before slot marked them, whole, plays on"
    );
    std::fs::write(ports::bash(root), b"").unwrap();
    assert!(
        !ports::installed(root),
        "an empty bash is a card that lost power"
    );

    ports::unpack_runtime(root, &current_runtime_zip()).unwrap();
    assert!(
        dir.join(ports::WHOLE).is_file(),
        "a new runtime is marked whole"
    );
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
    // mod_slot.txt is slot's own, whatever the runtime brought.
    assert_eq!(ports::restore_control(d.path()), 1);
    assert_eq!(ports::restore_control(d.path()), 0, "nothing more to put back");
    let pm = ports::portmaster_dir(d.path());
    std::fs::write(pm.join("control.txt"), b"PortMaster's own control").unwrap();
    std::fs::remove_file(pm.join("mod_slot.txt")).unwrap();
    assert_eq!(ports::restore_control(d.path()), 2);
    assert_eq!(
        std::fs::read(pm.join("control.txt")).unwrap(),
        b"slot's control"
    );
    assert_eq!(std::fs::read(pm.join("mod_slot.txt")).unwrap(), ports::MOD_SLOT);

    // The first runtime kept no copies of control.txt: only slot's mod goes in.
    let old = TempDir::new().unwrap();
    ports::unpack_runtime(old.path(), &runtime_zip()).unwrap();
    assert_eq!(ports::restore_control(old.path()), 1);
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
    install_port(
        d.path(),
        "Alex vs Bus.sh",
        "alexvsbus",
        Some(&png_of(64, 48, [10, 200, 10])),
    );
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
    assert_eq!(
        labelled_soon(&mut a, "Alex vs Bus"),
        Some(true),
        "it wears its art once it is cut"
    );
    assert_eq!(
        a.carts()
            .find(|c| c.stem == "Abombniball")
            .map(|c| c.label.is_some()),
        Some(false),
        "no art: written by hand"
    );
}

/// Whether the port `stem` on the shelf wears a label once the labels
/// being written, on a thread of their own, are.
fn labelled_soon(a: &mut App, stem: &str) -> Option<bool> {
    let labelled = |a: &App| {
        a.carts()
            .find(|c| c.stem == stem)
            .map(|c| c.label.is_some())
    };
    for _ in 0..500 {
        if labelled(a) == Some(true) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        a.update(1.0 / 60.0);
    }
    labelled(a)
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
    assert!(ports::boot_picture(&ports.join("Bare.sh")).is_none());
    install_port(
        d.path(),
        "Abbaye.sh",
        "abbaye",
        Some(include_bytes!("fixtures/solid_scan.jpg")),
    );
    assert!(
        ports::boot_picture(&ports.join("Abbaye.sh")).is_some(),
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
        ports::boot_picture(&ports.join("PortMaster.sh")).is_some(),
        "PortMaster powers on with its label"
    );
    assert_eq!(
        ports::title(&ports.join("Alex vs Bus.sh")).as_deref(),
        Some("alexvsbus"),
        "the title port.json gives"
    );
    assert_eq!(ports::title(&ports.join("Old.sh")), None);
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
    for _ in 0..240 {
        if a.handing_off().is_some() {
            break;
        }
        a.update(1.0 / 60.0);
    }
    assert!(
        a.handing_off().is_some(),
        "the port was never handed the device"
    );
    assert_eq!(
        a.screen_power(),
        1.0,
        "the screen powered on before the port had it"
    );
    assert!(a.panel_still().is_some(), "the boot screen is on the panel");
    // As the frontend does: the boot screen goes in a texture once.
    let (id, ..) = a.boot_screen().unwrap();
    a.set_boot_face(id, slot_gfx::TexId::from_raw(907));
    let (_, screen, w, h) = a.boot_screen().unwrap();
    let px = |x: u32, y: u32| &screen[((y * w + x) * 4) as usize..][..3];
    let card = px(w / 2, h * 3 / 10);
    assert!(
        card[0] > 150 && card[1] < 60,
        "the screenshot, sharp, in the middle: {card:?}"
    );
    let mut out = Vec::new();
    a.draw(&mut out);
    assert!(
        out.iter().any(|d| matches!(
            d,
            slot_gfx::Draw::Tex { tex, alpha, .. } if *tex == slot_gfx::TexId::from_raw(907) && *alpha >= 1.0
        )),
        "the whole boot screen is drawn over the panel, sharp"
    );
}

/// The colour in the middle of a label PNG, and its size.
fn middle_of(png: &[u8]) -> ((u32, u32), [u8; 3]) {
    let (rgba, w, h) = slot_ui::decode_png_bytes(png).expect("a PNG");
    let at = (((h / 2) * w + w / 2) * 4) as usize;
    ((w, h), [rgba[at], rgba[at + 1], rgba[at + 2]])
}

#[test]
fn a_port_wears_its_cover_or_else_its_screenshot_on_its_label() {
    let d = TempDir::new().unwrap();
    let root = d.path();
    let ports = ports::ports_dir(root);
    let labels = root.join("Labels/PORTS");
    install_port(
        root,
        "Abbaye.sh",
        "abbaye",
        Some(&png_of(64, 48, [10, 10, 200])),
    );
    std::fs::write(
        ports.join("abbaye/cover.png"),
        png_of(64, 48, [200, 10, 10]),
    )
    .unwrap();
    install_port(
        root,
        "Alex vs Bus.sh",
        "alexvsbus",
        Some(&png_of(64, 48, [10, 200, 10])),
    );
    install_port(root, "Bare.sh", "bare", None);
    // An older port, with a JPEG its port.json does not name.
    std::fs::create_dir_all(ports.join("old")).unwrap();
    std::fs::write(ports.join("Old.sh"), b"#!/bin/bash\n").unwrap();
    std::fs::write(
        ports.join("old/port.json"),
        r#"{"items": ["Old.sh", "old"], "attr": {}}"#,
    )
    .unwrap();
    std::fs::write(
        ports.join("old/screenshot.jpg"),
        include_bytes!("fixtures/solid_scan.jpg"),
    )
    .unwrap();

    // A newer port.json lists its covers.
    install_port(
        root,
        "Sprout.sh",
        "sprout",
        Some(&png_of(64, 48, [10, 200, 10])),
    );
    std::fs::create_dir_all(ports.join("sprout/art")).unwrap();
    std::fs::write(
        ports.join("sprout/art/box.png"),
        png_of(64, 48, [200, 200, 10]),
    )
    .unwrap();
    std::fs::write(
        ports.join("sprout/port.json"),
        r#"{"items": ["Sprout.sh", "sprout/"], "attr": {"image": {"screenshot": "screenshot.png", "covers": ["art/box.png"], "thumbnail": null}}}"#,
    )
    .unwrap();

    ports::stock_shelf(root);
    let mut written: Vec<String> = ports::write_labels(root)
        .into_iter()
        .map(|(stem, label)| {
            assert_eq!(label, labels.join(format!("{stem}.png")));
            stem
        })
        .collect();
    written.sort();
    assert_eq!(written, ["Abbaye", "Alex vs Bus", "Old", "Sprout"]);
    assert!(ports::write_labels(root).is_empty(), "each is written once");
    let size = (ports::LABEL_W, ports::LABEL_H);
    let sprout = std::fs::read(labels.join("Sprout.png")).expect("a label from the cover");
    assert_eq!(
        middle_of(&sprout),
        (size, [200, 200, 10]),
        "the cover it lists"
    );
    assert_eq!(
        size,
        (slot_ui::FLOPPY_LABEL_W * 2, slot_ui::FLOPPY_LABEL_H * 2)
    );
    let cover = std::fs::read(labels.join("Abbaye.png")).expect("a label from the cover");
    assert_eq!(
        middle_of(&cover),
        (size, [200, 10, 10]),
        "the cover, not the screenshot"
    );
    let shot = std::fs::read(labels.join("Alex vs Bus.png")).expect("a label from the screenshot");
    assert_eq!(middle_of(&shot), (size, [10, 200, 10]));
    assert_eq!(
        middle_of(&std::fs::read(labels.join("Old.png")).unwrap()).0,
        size
    );
    assert!(
        !labels.join("Bare.png").exists(),
        "no art, so written by hand"
    );
    assert_eq!(
        std::fs::read(labels.join("PortMaster.png")).unwrap(),
        ports::PORTMASTER_LABEL,
        "PortMaster keeps its own"
    );

    // A label the owner put on stays.
    std::fs::write(labels.join("Alex vs Bus.png"), png_of(4, 4, [1, 2, 3])).unwrap();
    ports::write_labels(root);
    assert_eq!(
        std::fs::read(labels.join("Alex vs Bus.png")).unwrap(),
        png_of(4, 4, [1, 2, 3])
    );
}

#[test]
fn a_ports_art_is_cropped_to_its_floppys_label() {
    let d = TempDir::new().unwrap();
    let root = d.path();
    // A screenshot of 4:3 with a red band along the top, which a label of
    // 235 by 160 crops off.
    let (w, h) = (64u32, 48u32);
    let mut rgb = Vec::new();
    for y in 0..h {
        for _ in 0..w {
            rgb.extend(if y < 2 { [250, 0, 0] } else { [0, 0, 250] });
        }
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&rgb)
            .unwrap();
    }
    slot::root::ensure(root);
    install_port(root, "Abbaye.sh", "abbaye", Some(&png));
    std::fs::write(root.join("Games/GBA/Emerald.gba"), [0u8; 512]).unwrap();
    common::clocked(root);
    let mut a = App::boot(root);
    assert_eq!(
        labelled_soon(&mut a, "Abbaye"),
        Some(true),
        "it wears its screenshot"
    );
    let cart = a
        .carts()
        .find(|c| c.stem == "Abbaye")
        .expect("the port is on the shelf")
        .clone();
    let art = slot::label_cache::label_art(root, &cart).expect("art on its label");
    let (lw, lh) = (slot_ui::FLOPPY_LABEL_W, slot_ui::FLOPPY_LABEL_H);
    assert_eq!(slot_ui::label_size(&cart), (lw, lh));
    assert_eq!(art.len(), (lw * lh * 4) as usize);
    let top = &art[(lw / 2 * 4) as usize..][..3];
    assert!(
        top[2] > 200 && top[0] < 40,
        "the band is cropped off: {top:?}"
    );

    install_port(root, "Bare.sh", "bare", None);
    let a = App::boot(root);
    let bare = a.carts().find(|c| c.stem == "Bare").expect("on the shelf");
    assert_eq!(bare.label, None, "written on by hand");
}

#[test]
fn a_ports_message_comes_through_mod_slot_and_goes_again() {
    let d = TempDir::new().unwrap();
    let mod_slot = d.path().join("mod_slot.txt");
    std::fs::write(&mod_slot, ports::MOD_SLOT).unwrap();
    let message = d.path().join("message");
    let run = |what: &str| {
        let ok = std::process::Command::new("bash")
            .arg("-c")
            .arg(format!("source '{}'; {what}", mod_slot.display()))
            .env("SLOT_PORT_MESSAGE", &message)
            .status()
            .unwrap()
            .success();
        assert!(ok, "{what} failed");
    };
    assert_eq!(ports::read_message(&message), None, "none before the port says one");
    run("pm_message 'Game files not found. See README.md for installation instructions.'");
    assert_eq!(
        ports::read_message(&message).as_deref(),
        Some("Game files not found. See README.md for installation instructions.")
    );
    // Written beside it and moved over it, so never seen half written.
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2, "nothing left beside it");
    run("pm_platform_helper ./game");
    assert_eq!(ports::read_message(&message), None, "the game starting closes it");
    run("pm_message 'Patching' && pm_message_close");
    assert_eq!(ports::read_message(&message), None);
}

#[test]
fn a_port_that_stops_before_it_draws_shows_what_it_last_said() {
    let crash = "Starting.\n/mnt/sdcard/Games/PORTS/Apotris.sh: line 31:  9630 Segmentation fault      (core dumped) ./Apotris.aarch64\n\n";
    assert_eq!(
        ports::last_words(crash).as_deref(),
        Some("Segmentation fault      (core dumped) ./Apotris.aarch64")
    );
    let lib = "\x1b[32mloading\x1b[0m\n./game: error while loading shared libraries: libfoo.so.1: cannot open shared object file: No such file or directory\n";
    assert_eq!(
        ports::last_words(lib).as_deref(),
        Some("./game: error while loading shared libraries: libfoo.so.1: cannot open shared object file: No such file or directory")
    );
    assert_eq!(ports::last_words("\x1b[1m\x1b[0m\n   \n---\n"), None, "nothing worth showing");
}

#[test]
fn a_ports_message_goes_on_a_dark_band_over_the_loading_dots() {
    let (w, h) = (720usize, 480usize);
    let stride = w * 4;
    let grey = vec![120u8; stride * h];
    let mut rows = grey.clone();
    slot::boot_screen::message_into(&mut rows, stride, w, h, "Game files not found.");
    let px = |rows: &[u8], x: usize, y: usize| rows[y * stride + x * 4];
    // Above the band, where the title is, nothing changes.
    assert_eq!(&rows[..stride * 410], &grey[..stride * 410]);
    // The band's edge is darker, and there is white writing on it.
    assert!(px(&rows, 60, 445) < 60, "the band is dark");
    let band = &rows[stride * 413..stride * 472];
    assert!(band.chunks_exact(4).any(|p| p[0] > 200), "there is writing");
}

/// A stand-in for a game: bash under another name, as the game's own
/// binary would be, running `body`.
#[cfg(unix)]
fn game_in(dir: &Path) -> std::path::PathBuf {
    let game = dir.join("game");
    let bash = ["/bin/bash", "/usr/bin/bash"]
        .into_iter()
        .find(|b| Path::new(b).is_file())
        .expect("bash");
    std::fs::copy(bash, &game).unwrap();
    game
}

/// Runs `script` with bash in a process group of its own, as slot runs a
/// port, with `$D` the folder and `$GAME` the stand-in.
#[cfg(unix)]
fn port_group(dir: &Path, script: &str) -> (std::process::Child, i32) {
    use std::os::unix::process::CommandExt as _;
    let child = std::process::Command::new("bash")
        .arg("-c")
        .arg(script)
        .env("D", dir)
        .env("GAME", game_in(dir))
        .env("SLOT_PORT_MESSAGE", dir.join("message"))
        .stdin(std::process::Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap();
    let pgid = child.id() as i32;
    (child, pgid)
}

#[cfg(unix)]
fn wait_for(path: &Path, text: &str) {
    let began = std::time::Instant::now();
    while !std::fs::read_to_string(path).is_ok_and(|t| t.contains(text)) {
        assert!(began.elapsed().as_secs() < 10, "{text} never came");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// What `watch` and `play` do with a port asked to quit: tick it until its
/// script has ended, then wait for the rest of its group.
#[cfg(unix)]
fn quit(child: &mut std::process::Child, pgid: i32, mut q: ports::Quitting) -> ports::Quitting {
    let mut kills = 0;
    while child.try_wait().unwrap().is_none() {
        kills += usize::from(q.tick());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    ports::drain(pgid, Some(&mut q));
    kills += usize::from(q.tick());
    assert!(kills <= 1, "killed {kills} times");
    assert!(!ports::running(pgid), "the whole group is gone");
    q
}

#[cfg(unix)]
#[test]
fn a_port_asked_to_quit_saves_and_its_script_tidies_up_after_it() {
    let d = TempDir::new().unwrap();
    let out = d.path().join("out");
    // As a port: logging through tee, the game in the foreground with
    // gptokeyb beside it, and tidying up once the game is gone.
    let script = r#"
        exec > >(tee "$D/log") 2>&1
        "$GAME" -c 'while :; do sleep 0.05; done' &
        "$GAME" -c 'trap "sleep 0.5; echo saved >> \"$D/out\"; exit 0" TERM
                    echo ready >> "$D/out"
                    while :; do sleep 0.05; done'
        echo "unmounting"
        echo tidied >> "$D/out"
    "#;
    let (mut child, pgid) = port_group(d.path(), script);
    wait_for(&out, "ready");
    let began = std::time::Instant::now();
    let q = quit(&mut child, pgid, ports::Quitting::asked(pgid));
    assert!(!q.killed(), "it quit in its grace");
    assert!(began.elapsed() >= std::time::Duration::from_millis(500), "it had time to save");
    assert!(began.elapsed() < ports::QUIT_GRACE);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "ready\nsaved\ntidied\n");
    assert!(child.wait().unwrap().success(), "the script ended by itself");
    wait_for(&d.path().join("log"), "unmounting");
}

#[cfg(unix)]
#[test]
fn a_port_that_will_not_quit_is_killed_once_after_its_grace() {
    let d = TempDir::new().unwrap();
    let out = d.path().join("out");
    let script = r#"
        "$GAME" -c 'trap "" TERM; echo ready >> "$D/out"; while :; do sleep 0.05; done'
        echo tidied >> "$D/out"
    "#;
    let (mut child, pgid) = port_group(d.path(), script);
    wait_for(&out, "ready");
    let grace = std::time::Duration::from_millis(300);
    let began = std::time::Instant::now();
    let q = quit(&mut child, pgid, ports::Quitting::begin(pgid, grace));
    assert!(q.killed());
    assert!(began.elapsed() >= grace);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "ready\n");
}

#[cfg(unix)]
#[test]
fn what_a_port_left_running_goes_with_it() {
    let d = TempDir::new().unwrap();
    // gptokeyb, which the script forgot to stop.
    let script = r#"
        "$GAME" -c 'echo ready >> "$D/out"; while :; do sleep 0.05; done' &
        while [ ! -s "$D/out" ]; do sleep 0.01; done
    "#;
    let (mut child, pgid) = port_group(d.path(), script);
    assert!(child.wait().unwrap().success());
    assert!(ports::running(pgid), "gptokeyb runs on");
    ports::drain(pgid, None);
    assert!(!ports::running(pgid));
}

#[cfg(unix)]
#[test]
fn a_port_left_running_by_a_slot_that_died_is_stopped_as_slot_starts() {
    let d = TempDir::new().unwrap();
    let note = d.path().join("group");
    let (mut port, pgid) = port_group(d.path(), r#"echo ready > "$D/out"; sleep 30"#);
    wait_for(&d.path().join("out"), "ready");
    ports::record_group(&note, pgid);
    assert!(ports::reap_orphan(&note));
    assert!(!note.exists(), "the note goes with it");
    assert!(!ports::running(pgid));
    port.wait().unwrap();

    // Nothing to stop: the group is gone, or the note says nothing.
    ports::record_group(&note, pgid);
    assert!(!ports::reap_orphan(&note));
    assert!(!note.exists());
    std::fs::write(&note, "not a group").unwrap();
    assert!(!ports::reap_orphan(&note));
    assert!(!ports::reap_orphan(&note), "no note");

    // A group that is no port, with the number a port had: left alone.
    use std::os::unix::process::CommandExt as _;
    let mut other = std::process::Command::new("sleep")
        .arg("30")
        .env_remove("SLOT_PORT_MESSAGE")
        .process_group(0)
        .spawn()
        .unwrap();
    let other_group = other.id() as i32;
    ports::record_group(&note, other_group);
    assert!(!ports::reap_orphan(&note));
    assert!(ports::running(other_group), "not a port's");
    other.kill().unwrap();
    other.wait().unwrap();
}

#[test]
fn a_ports_last_words_are_read_from_the_end_of_its_log_whatever_it_printed() {
    let d = TempDir::new().unwrap();
    let log = d.path().join("ports.log");
    let mut bytes = b"Starting\n\xff\xfe\x00 binary noise\n".to_vec();
    bytes.extend(b"./game: error while loading shared libraries: lib\xe9.so\n");
    std::fs::write(&log, &bytes).unwrap();
    let tail = ports::log_tail(&log).unwrap();
    assert_eq!(
        ports::last_words(&tail).as_deref(),
        Some("./game: error while loading shared libraries: lib\u{fffd}.so")
    );

    // Of a long log, only the end is read.
    let mut long = std::fs::File::create(&log).unwrap();
    for _ in 0..20_000 {
        long.write_all(b"frame took 16 ms\n").unwrap();
    }
    long.write_all(b"Segmentation fault\n").unwrap();
    drop(long);
    let tail = ports::log_tail(&log).unwrap();
    assert!(tail.len() as u64 <= ports::LOG_TAIL);
    assert_eq!(ports::last_words(&tail).as_deref(), Some("Segmentation fault"));
    assert_eq!(ports::log_tail(&d.path().join("none")), None);
}

#[test]
fn a_ports_log_is_cut_back_to_its_end_once_it_grows_too_big() {
    let d = TempDir::new().unwrap();
    let log = d.path().join("ports.log");
    // The port's end of it, which appends.
    let mut port = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .unwrap();
    let cap = 3 * ports::LOG_TAIL;
    for _ in 0..(cap / 16) {
        port.write_all(b"frame took 16ms").unwrap();
        port.write_all(b"\n").unwrap();
    }
    assert!(!ports::cap_log(&log, cap), "not over it yet");
    port.write_all(b"still going\n").unwrap();
    assert!(ports::cap_log(&log, cap));
    assert_eq!(std::fs::metadata(&log).unwrap().len(), ports::LOG_TAIL);
    let tail = ports::log_tail(&log).unwrap();
    assert_eq!(ports::last_words(&tail).as_deref(), Some("still going"));
    // What the port writes next comes after what was kept.
    port.write_all(b"Segmentation fault\n").unwrap();
    let all = std::fs::read_to_string(&log).unwrap();
    assert!(all.ends_with("still going\nSegmentation fault\n"));
    assert_eq!(all.len() as u64, ports::LOG_TAIL + 19);
    assert!(!ports::cap_log(&log, cap));
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).into()
}

#[test]
fn each_runtime_zip_is_checked_against_its_own_releases_checksum() {
    let [own, newest] = ports::runtime_urls("1.16.0.9");
    assert_eq!(ports::checksum_url(&own), format!("{own}.sha256"));
    assert_eq!(
        ports::checksum_url(&newest),
        "https://github.com/keeponjammin/slot-pico/releases/latest/download/ports-runtime.zip.sha256"
    );
    let sum = sha256(&current_runtime_zip());
    let hex: String = sum.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        ports::parse_checksum(&format!("{hex}  ports-runtime.zip\n")),
        Some(sum),
        "as sha256sum writes it"
    );
    assert_eq!(ports::parse_checksum(&hex.to_uppercase()), Some(sum));
    assert_eq!(ports::parse_checksum("Not Found"), None);
    assert_eq!(ports::parse_checksum(&hex[..62]), None);
    assert_eq!(ports::parse_checksum(&format!("+{}", &hex[1..])), None);
}

#[test]
fn a_download_that_is_not_the_releases_zip_is_thrown_away() {
    let d = TempDir::new().unwrap();
    let file = d.path().join("ports-runtime.zip");
    let zip = current_runtime_zip();
    std::fs::write(&file, &zip).unwrap();
    let mut other = sha256(&zip);
    other[0] ^= 1;
    assert!(ports::check_download(&file, &other).is_err());
    assert!(!file.exists(), "it is got again whole");
    assert!(!ports::installed(d.path()));

    std::fs::write(&file, &zip).unwrap();
    assert_eq!(ports::check_download(&file, &sha256(&zip)), Ok(()));
    let read = std::io::BufReader::new(std::fs::File::open(&file).unwrap());
    assert!(ports::unpack_runtime_from(d.path(), read, &mut |_, _| {}).is_ok());
    assert!(ports::installed(d.path()));
}

#[test]
fn a_runtime_that_cannot_take_the_old_ones_place_leaves_it_as_it_was() {
    let d = TempDir::new().unwrap();
    ports::unpack_runtime(d.path(), &current_runtime_zip()).unwrap();
    let pm = ports::portmaster_dir(d.path());
    std::fs::create_dir_all(pm.join("config")).unwrap();
    std::fs::write(pm.join("config/config.json"), b"mine").unwrap();
    std::fs::write(pm.join("libs/love_11.5.squashfs"), b"runtime").unwrap();
    // Where the old runtime would step aside, something that is no folder.
    let dir = ports::runtime_dir(d.path());
    std::fs::write(dir.with_extension("old"), b"in the way").unwrap();

    assert!(ports::unpack_runtime(d.path(), &current_runtime_zip()).is_err());
    assert_eq!(
        std::fs::read(pm.join("config/config.json")).unwrap(),
        b"mine"
    );
    assert_eq!(
        std::fs::read(pm.join("libs/love_11.5.squashfs")).unwrap(),
        b"runtime"
    );
    assert!(ports::installed(d.path()), "the old runtime still plays");
    assert!(!dir.with_extension("part").exists());
}

#[test]
fn a_runtime_cut_off_as_it_was_replaced_is_put_right_as_slot_starts() {
    let d = TempDir::new().unwrap();
    ports::unpack_runtime(d.path(), &current_runtime_zip()).unwrap();
    let dir = ports::runtime_dir(d.path());
    let (old, part) = (dir.with_extension("old"), dir.with_extension("part"));
    let pm = ports::portmaster_dir(d.path());
    std::fs::write(pm.join("mine"), b"mine").unwrap();

    // Cut off once the old one stepped aside, the new one half in: the old
    // one comes back.
    std::fs::rename(&dir, &old).unwrap();
    std::fs::create_dir_all(part.join("bin")).unwrap();
    std::fs::write(part.join("bin/bash"), b"half").unwrap();
    assert!(!ports::installed(d.path()));
    ports::stock_shelf(d.path());
    assert!(ports::installed(d.path()));
    assert_eq!(std::fs::read(pm.join("mine")).unwrap(), b"mine");
    assert!(!old.exists());
    assert!(!part.exists());

    // Cut off as what PortMaster got moved over to the new one: it goes on
    // moving, and the new one's own files win.
    std::fs::create_dir_all(old.join("PortMaster/config")).unwrap();
    std::fs::write(old.join("PortMaster/config/config.json"), b"mine").unwrap();
    std::fs::write(old.join("PortMaster/pugwash"), b"old pugwash").unwrap();
    ports::stock_shelf(d.path());
    assert_eq!(
        std::fs::read(pm.join("config/config.json")).unwrap(),
        b"mine"
    );
    assert_eq!(std::fs::read(pm.join("pugwash")).unwrap(), b"new pugwash");
    assert!(!old.exists());
}

/// `zip` with every file's size in its central directory made `size`: a
/// zip that says it unpacks to more than it holds.
fn claiming(mut zip: Vec<u8>, size: u32) -> Vec<u8> {
    let mut i = 0;
    while i + 46 <= zip.len() {
        if zip[i..i + 4] == [0x50, 0x4b, 0x01, 0x02] {
            zip[i + 24..i + 28].copy_from_slice(&size.to_le_bytes());
            i += 46;
        } else {
            i += 1;
        }
    }
    zip
}

#[test]
fn a_zip_whose_files_would_be_one_on_the_card_or_too_big_is_refused() {
    let d = TempDir::new().unwrap();
    let runtime = [
        ("BIOS/PORTS/bin/bash", b"bash" as &[u8]),
        ("BIOS/PORTS/PortMaster/control.txt", b"control"),
    ];
    let with = |more: &[(&'static str, &'static [u8])]| {
        let mut entries = runtime.to_vec();
        entries.extend_from_slice(more);
        zip_of(&entries)
    };
    let refused = |zip: &[u8]| {
        let unpacked = ports::unpack_runtime(d.path(), zip);
        assert!(!ports::installed(d.path()));
        assert!(!ports::runtime_dir(d.path()).with_extension("part").exists());
        unpacked.expect_err("unpacked")
    };
    let files = refused(&with(&[
        ("BIOS/PORTS/lib/libfoo.so", b"one"),
        ("BIOS/PORTS/lib/LIBFOO.so", b"two"),
    ]));
    assert!(files.contains("one file"), "{files}");
    let folders = refused(&with(&[
        ("BIOS/PORTS/lib/a.so", b"one"),
        ("BIOS/PORTS/Lib/b.so", b"two"),
    ]));
    assert!(folders.contains("one file"), "{folders}");
    let big = refused(&claiming(
        with(&[("BIOS/PORTS/lib/big.so", b"small")]),
        ports::ENTRY_MAX as u32 + 1,
    ));
    assert!(big.contains("too big"), "{big}");

    assert!(ports::unpack_runtime(d.path(), &with(&[])).is_ok());
}

/// A body that breaks off once it has sent what it holds.
struct CutOff(std::io::Cursor<Vec<u8>>);

impl std::io::Read for CutOff {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.0.read(buf)? {
            0 => Err(std::io::ErrorKind::ConnectionReset.into()),
            n => Ok(n),
        }
    }
}

#[test]
fn a_download_cut_off_goes_on_from_where_it_was() {
    let d = TempDir::new().unwrap();
    let path = d.path().join("runtime.zip");
    let file: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    // What an earlier try got before it was cut off.
    std::fs::write(&path, &file[..30_000]).unwrap();
    let mut asked = Vec::new();
    let mut open = |from: u64| -> Result<ports::Answer, String> {
        asked.push(from);
        let from = from as usize;
        if from >= file.len() {
            return Ok(ports::Answer::Past);
        }
        let to = (from + 25_000).min(file.len());
        let body: Box<dyn std::io::Read> = match asked.len() {
            // The second piece breaks off a way in.
            2 => Box::new(CutOff(std::io::Cursor::new(
                file[from..from + 10_000].to_vec(),
            ))),
            _ => Box::new(std::io::Cursor::new(file[from..to].to_vec())),
        };
        Ok(ports::Answer::From {
            size: Some(file.len() as u64),
            body,
        })
    };
    let mut seen = 0;
    let got = ports::download(
        &path,
        &mut open,
        &mut |got, size| {
            assert_eq!(size, Some(100_000));
            seen = got;
        },
        ports::STALL,
        ports::DOWNLOAD_CAP,
    );
    assert_eq!(got, Ok(100_000));
    assert_eq!(seen, 100_000);
    assert_eq!(asked, [30_000, 55_000, 65_000, 90_000]);
    assert_eq!(std::fs::read(&path).unwrap(), file);

    // All of it already in: the server has nothing past it.
    let mut open = |from: u64| -> Result<ports::Answer, String> {
        assert_eq!(from, 100_000);
        Ok(ports::Answer::Past)
    };
    let got = ports::download(
        &path,
        &mut open,
        &mut |_, _| {},
        ports::STALL,
        ports::DOWNLOAD_CAP,
    );
    assert_eq!(got, Ok(100_000));
    assert_eq!(std::fs::read(&path).unwrap(), file);
}

#[test]
fn a_server_that_takes_no_ranges_sends_it_all_again() {
    let d = TempDir::new().unwrap();
    let path = d.path().join("runtime.zip");
    std::fs::write(&path, b"from an earlier try, and longer").unwrap();
    let file = b"the whole of it".to_vec();
    let mut open = |_| -> Result<ports::Answer, String> {
        Ok(ports::Answer::Whole {
            size: None,
            body: Box::new(std::io::Cursor::new(file.clone())),
        })
    };
    let got = ports::download(
        &path,
        &mut open,
        &mut |_, _| {},
        ports::STALL,
        ports::DOWNLOAD_CAP,
    );
    assert_eq!(got, Ok(file.len() as u64));
    assert_eq!(std::fs::read(&path).unwrap(), file);
}

#[test]
fn a_download_that_brings_nothing_for_too_long_is_given_up() {
    let d = TempDir::new().unwrap();
    let path = d.path().join("runtime.zip");
    let mut tries = 0;
    let mut open = |_| -> Result<ports::Answer, String> {
        tries += 1;
        Err("timed out".into())
    };
    let began = std::time::Instant::now();
    let got = ports::download(
        &path,
        &mut open,
        &mut |_, _| {},
        std::time::Duration::from_millis(300),
        ports::DOWNLOAD_CAP,
    );
    assert_eq!(got, Err("timed out".into()));
    assert!(tries >= 1);
    assert!(began.elapsed() < std::time::Duration::from_secs(5));
}

/// Moves along the shelf to the cart `stem`.
fn select(a: &mut App, stem: &str) {
    for btn in [Btn::Right, Btn::Left] {
        for _ in 0..4 {
            if a.selected_stem() == Some(stem) {
                return;
            }
            common::through(a, btn);
            for _ in 0..30 {
                a.update(1.0 / 60.0);
            }
        }
    }
    assert_eq!(a.selected_stem(), Some(stem));
}

#[test]
fn no_port_starts_while_the_runtime_is_being_replaced() {
    // A server that takes the request and never answers: the runtime stays
    // on its way.
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    std::env::set_var(
        ports::RELEASES_VAR,
        format!("http://{}", server.local_addr().unwrap()),
    );
    let d = TempDir::new().unwrap();
    slot::root::ensure(d.path());
    // An older runtime: ports play with it, PortMaster gets a new one.
    ports::unpack_runtime(d.path(), &runtime_zip()).unwrap();
    std::fs::write(
        ports::ports_dir(d.path()).join("Abbaye.sh"),
        b"#!/bin/bash\n",
    )
    .unwrap();
    two_games(d.path());
    common::clocked(d.path());
    std::fs::create_dir_all(d.path().join("run")).unwrap();
    std::env::set_var(slot::loading_mark::RUN_VAR, d.path().join("run"));
    let mut a = App::boot(d.path());
    common::connect(&mut a);
    to_ports_shelf(&mut a);
    let settle = |a: &mut App| {
        for _ in 0..30 {
            a.update(1.0 / 60.0);
        }
    };

    select(&mut a, ports::PORTMASTER);
    common::through(&mut a, Btn::A);
    settle(&mut a);
    assert_eq!(a.toast(), Some(Toast::PortsFetching));
    assert!(a.core_picker().is_some(), "its floppy opens on the drive");
    common::through(&mut a, Btn::B);
    settle(&mut a);
    assert_eq!(
        a.core_picker(),
        None,
        "B closes it, the runtime keeps coming"
    );

    select(&mut a, "Abbaye");
    common::through(&mut a, Btn::A);
    settle(&mut a);
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "a port waits for the runtime coming in: {:?}",
        a.phase()
    );
    assert!(a.handing_off().is_none());
    assert_eq!(a.toast(), Some(Toast::PortsFetching));
    assert!(
        a.core_picker().is_some(),
        "its floppy opens on the drive, to go in once the runtime is"
    );
    drop(server);
}
