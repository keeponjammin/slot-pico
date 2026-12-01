use std::path::Path;

use slot::ports;
use slot_store::{BLUE_LIGHT_MAX, DIM_MAX};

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
