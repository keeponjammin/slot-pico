use slot_store::Platform;

#[cfg(not(feature = "nds"))]
#[test]
fn every_platform_has_a_directory() {
    let names: Vec<&str> = Platform::ALL.iter().map(|p| p.dir_name()).collect();
    assert_eq!(names, vec!["GBA", "GBAV", "GBC", "GB", "PICO8", "PORTS"]);
}

#[cfg(not(feature = "nds"))]
#[test]
fn every_platform_is_a_shelf_of_its_own() {
    assert_eq!(
        Platform::ALL,
        [
            Platform::Gba,
            Platform::Gbav,
            Platform::Gbc,
            Platform::Gb,
            Platform::Pico8,
            Platform::Ports
        ]
    );
    for (i, p) in Platform::ALL.iter().enumerate() {
        assert!(
            !Platform::ALL[..i].contains(p),
            "{p:?} is named twice in the ring, so two shelves would hold one platform"
        );
    }
}

#[test]
fn each_platform_takes_only_its_own_extensions() {
    assert!(Platform::Gba.accepts(std::path::Path::new("Metroid Fusion.gba")));
    assert!(!Platform::Gba.accepts(std::path::Path::new("Tetris.gb")));
    assert!(Platform::Gb.accepts(std::path::Path::new("Tetris.gb")));
    assert!(Platform::Gb.accepts(std::path::Path::new("Tetris.gbc")));
    assert!(!Platform::Gb.accepts(std::path::Path::new("Metroid Fusion.gba")));
    assert!(Platform::Gba.accepts(std::path::Path::new("Shrek.GBA")));
    assert!(Platform::Gbav.accepts(std::path::Path::new("Shrek.gba")));
    assert!(!Platform::Gbav.accepts(std::path::Path::new("Tetris.gb")));
}

#[test]
fn gba_video_runs_on_gba_hardware() {
    assert_eq!(Platform::Gbav.hardware(), Platform::Gba);
    assert_eq!(Platform::Gbav.picture(), Platform::Gba.picture());
    for p in [Platform::Gba, Platform::Gb, Platform::Gbc] {
        assert_eq!(p.hardware(), p);
    }
}

#[cfg(feature = "nds")]
#[test]
fn nds_is_a_platform_with_its_own_folder() {
    use std::path::Path;
    assert_eq!(Platform::Nds.dir_name(), "NDS");
    assert_eq!(Platform::Nds.name(), "Nintendo DS");
    assert_eq!(Platform::Nds.picture(), (256, 192));
    assert_eq!(Platform::Nds.hardware(), Platform::Nds);
    assert!(Platform::Nds.accepts(Path::new("Mario Kart DS.NDS")));
    assert!(!Platform::Gba.accepts(Path::new("Mario Kart DS.nds")));
    assert!(!Platform::Nds.accepts(Path::new("Emerald.gba")));
    assert_eq!(
        Platform::ALL,
        [
            Platform::Nds,
            Platform::Gba,
            Platform::Gbav,
            Platform::Gbc,
            Platform::Gb,
            Platform::Pico8,
            Platform::Ports
        ]
    );
}

#[cfg(not(feature = "nds"))]
#[test]
fn an_sp_build_has_no_nds_platform() {
    assert!(Platform::ALL.iter().all(|p| p.dir_name() != "NDS"));
}

#[test]
fn pico8_is_a_platform_with_its_own_folder() {
    use std::path::Path;
    assert_eq!(Platform::Pico8.dir_name(), "PICO8");
    assert_eq!(Platform::Pico8.name(), "PICO-8");
    assert_eq!(Platform::Pico8.picture(), (128, 128));
    assert_eq!(Platform::Pico8.hardware(), Platform::Pico8);
    assert!(Platform::Pico8.accepts(Path::new("celeste.p8.png")));
    assert!(!Platform::Gba.accepts(Path::new("celeste.p8")));
    assert_eq!(Platform::ALL.last(), Some(&Platform::Ports));
}

#[test]
fn ports_are_scripts_on_a_shelf_of_their_own() {
    assert_eq!(Platform::Ports.dir_name(), "PORTS");
    assert_eq!(Platform::Ports.name(), "Ports");
    assert_eq!(Platform::Ports.hardware(), Platform::Ports);
    assert!(Platform::Ports.accepts(std::path::Path::new("L'Abbaye des Morts.sh")));
    assert_eq!(
        Platform::Ports.stem_of(std::path::Path::new("L'Abbaye des Morts.sh")),
        Some("L'Abbaye des Morts")
    );
    assert!(!Platform::Ports.accepts(std::path::Path::new("abbayedesmorts")));
    assert!(!Platform::Pico8.accepts(std::path::Path::new("game.sh")));
}
