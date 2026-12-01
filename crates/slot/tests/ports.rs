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
