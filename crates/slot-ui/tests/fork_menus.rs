//! The fork's own quick-menu rows, values and banners: what PICO-8 and Ports add to upstream's
//! menus. Upstream's tests in quick_menu.rs and toast.rs leave these out.

use slot_store::GbColors;
use slot_ui::{toast_face, QuickRow, QuickValue, Toast};

#[test]
fn the_screen_page_ends_on_pico8_with_its_own_shader_and_scale() {
    assert_eq!(
        QuickRow::ScreenGeneral.page(),
        QuickRow::SCREEN_WITH_PICO8,
        "the Screen page is the fork's"
    );
    assert_eq!(
        QuickRow::SCREEN_WITH_PICO8.map(QuickRow::label),
        [
            "General",
            "Game Boy Advance",
            "Game Boy Color",
            "Game Boy",
            "PICO-8"
        ]
    );
    assert_eq!(
        QuickRow::SCREEN_PICO8.map(QuickRow::label),
        ["Shader", "Scale"]
    );
    assert_eq!(QuickRow::Screen.child(), Some(QuickRow::ScreenGeneral));
    assert_eq!(QuickRow::ScreenPico8.child(), Some(QuickRow::Pico8Shader));
    assert_eq!(QuickRow::Pico8Scale.parent(), Some(QuickRow::ScreenPico8));
    assert_eq!(QuickRow::ScreenPico8.parent(), Some(QuickRow::Screen));
    assert!(QuickRow::ScreenPico8.opens());
    assert!(
        QuickRow::ScreenPico8.centred(),
        "PICO-8 sits centred with the other platforms"
    );
    assert!(QuickRow::ScreenGb.centred());
    assert!(!QuickRow::Pico8Shader.centred());
    assert!(!QuickRow::Pico8Shader.opens());
}

#[test]
fn the_gameplay_page_ends_on_the_pico8_core() {
    assert_eq!(
        QuickRow::GAME_WITH_PICO8.map(QuickRow::label),
        [
            "Fast Forward",
            "Fast Forward Sound",
            "Rewind",
            "Rumble",
            "Left Stick as D-Pad",
            "Resume on Insert",
            "Resume on Power On",
            "PICO-8 Core"
        ]
    );
    assert_eq!(QuickRow::Pico8Core.parent(), Some(QuickRow::Game));
    assert!(!QuickRow::Pico8Core.opens());
}

#[test]
fn every_row_on_the_forks_pages_is_on_that_page() {
    for page in [
        &QuickRow::SCREEN_WITH_PICO8[..],
        &QuickRow::GAME_WITH_PICO8[..],
        &QuickRow::SCREEN_PICO8[..],
    ] {
        for &row in page {
            assert_eq!(row.page(), page, "{row:?}");
        }
    }
}

#[test]
fn of_the_forks_rows_only_pico8_opens_a_page() {
    let opens: Vec<QuickRow> = QuickRow::ALL
        .into_iter()
        .filter(|r| r.is_fork() && r.opens())
        .collect();
    assert_eq!(opens, [QuickRow::ScreenPico8]);
}

#[test]
fn the_forks_rows_and_values_each_answer_to_their_place_in_all() {
    assert_eq!(QuickRow::FORK.len(), 4);
    for row in QuickRow::FORK {
        assert_eq!(QuickRow::ALL[row.index()], row);
    }
    assert_eq!(
        QuickRow::ALL.iter().filter(|r| r.is_fork()).count(),
        QuickRow::FORK.len()
    );
    for (i, v) in QuickValue::ALL.iter().enumerate() {
        assert_eq!(
            v.index(),
            i,
            "{v:?} is declared out of step with QuickValue::ALL"
        );
    }
    for v in QuickValue::FORK {
        assert_eq!(QuickValue::ALL[v.index()], v);
    }
}

#[test]
fn the_forks_values_read_as_the_menu_prints_them() {
    assert_eq!(
        QuickValue::FORK.map(QuickValue::text),
        ["CRT", "Transparent", "Glass", "Circuit", "Tube", "fake-08", "PICO-8"]
    );
}

#[test]
fn pico8s_pad_names_its_own_buttons() {
    assert_eq!(
        QuickRow::PICO8_NAMED.map(|r| r.pico8_label()),
        [
            Some("X Button"),
            Some("O Button"),
            Some("Pause"),
            Some("Turbo X"),
            Some("Turbo O")
        ]
    );
    assert_eq!(QuickRow::GameSelect.pico8_label(), None);
    assert_eq!(
        slot_ui::pico8_label_faces().len(),
        QuickRow::PICO8_NAMED.len()
    );
}

#[test]
fn the_forks_banners_follow_all_of_upstreams() {
    let all = Toast::all();
    let fork = [
        Toast::ShaderCrt,
        Toast::ShaderTransparent,
        Toast::ShaderGlass,
        Toast::ShaderCircuit,
        Toast::ShaderTube,
        Toast::PortsFetching,
        Toast::PortsReady,
        Toast::PortsFetchFailed,
        Toast::PortsNeedWifi,
    ];
    assert_eq!(
        all[all.len() - fork.len()..],
        fork,
        "every face is uploaded by its place in this list"
    );
    assert!(all[..all.len() - fork.len()].iter().all(|t| !t.is_fork()));
    assert_eq!(
        all[all.len() - fork.len() - 1],
        Toast::Duplicate(*QuickRow::ALL.iter().rfind(|r| r.binds()).unwrap()),
        "the fork's banners come after the duplicate warnings"
    );
    assert!(GbColors::all().count() > 0);
    for (i, t) in all.iter().enumerate() {
        assert_eq!(t.index(), i, "{t:?} does not answer to its own place");
    }
    for t in fork {
        let f = toast_face(t);
        assert!(
            f.rgba.chunks(4).any(|p| p[3] > 0),
            "{t:?} rastered to a blank banner"
        );
    }
}

#[test]
fn the_forks_banners_read_as_they_happen() {
    assert_eq!(Toast::ShaderCrt.text(), "Shader: CRT");
    assert_eq!(Toast::ShaderTransparent.text(), "Shader: Transparent");
    assert_eq!(Toast::ShaderGlass.text(), "Shader: Glass");
    assert_eq!(Toast::ShaderCircuit.text(), "Shader: Circuit");
    assert_eq!(Toast::ShaderTube.text(), "Shader: Tube");
    assert_eq!(Toast::PortsFetching.text(), "Getting ports ready");
    assert_eq!(Toast::PortsReady.text(), "Ports are ready");
    assert_eq!(Toast::PortsFetchFailed.text(), "Could not get ports ready");
    assert_eq!(Toast::PortsNeedWifi.text(), "Ports need Wi-Fi once");
}

#[test]
fn getting_ports_ready_is_held_as_long_as_a_warning() {
    let warning = Toast::Duplicate(QuickRow::GameA).hold_ms();
    for t in [
        Toast::PortsFetching,
        Toast::PortsReady,
        Toast::PortsFetchFailed,
        Toast::PortsNeedWifi,
    ] {
        assert_eq!(t.hold_ms(), warning, "{t:?}");
    }
    assert_eq!(Toast::ShaderCrt.hold_ms(), Toast::ShaderDot.hold_ms());
}
