//! The fork's own quick-menu rows in the running app, kept apart from upstream's
//! tests/quick_menu.rs, whose pages leave them out.

mod common;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, SlotState, WallpaperPick, WallpaperTint};
use slot_ui::{Draw, QuickMenuFaces, QuickRow, QuickValue, TexId, MENU_PAD};
use tempfile::TempDir;

/// On the shelf with a PICO-8 cart on the card, so PICO-8's rows are on show.
fn on_own_wallpaper() -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let carts = slot::pico8::carts_dir(d.path());
    std::fs::create_dir_all(&carts).unwrap();
    std::fs::write(carts.join("celeste.p8"), b"").unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            wallpaper: WallpaperPick::File("bright.png".into()),
            wallpaper_tint: WallpaperTint::Off,
            ..SlotState::default()
        },
    )
    .expect("write slot.state");
    let dir = d.path().join("Wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bright.png"), b"png").unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    a.set_ground(TexId::from_raw(800));
    a.set_wallpaper(TexId::from_raw(802));
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn open_at(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row), "the bar never reached {row:?}");
}

fn placed(out: &[Draw], id: usize) -> Option<[f32; 4]> {
    out.iter().find_map(|d| match *d {
        Draw::Tex {
            x, y, w, h, tex, ..
        } if tex == TexId::from_raw(id) => Some([x, y, w, h]),
        _ => None,
    })
}

/// As upstream's no_row_in_hand_runs_its_value_into_its_label, for the fork's own rows.
#[test]
fn no_pico8_row_in_hand_runs_its_value_into_its_label() {
    let (_d, mut a) = on_own_wallpaper();
    let id = TexId::from_raw;
    let legend = [
        (id(400), 70),
        (id(401), 110),
        (id(402), 80),
        (id(403), 90),
        (id(404), 85),
        (id(405), 75),
        (id(406), 95),
        (id(407), 90),
    ];
    a.set_quick_menu_faces(QuickMenuFaces {
        labels: QuickRow::ALL
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let w = slot_ui::quick_label_face(*r, true).w;
                [(id(1000 + i), w, 40), (id(1100 + i), w, 40)]
            })
            .collect(),
        pointer: (id(700), 32, 48),
        values: QuickValue::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let w = slot_ui::quick_value_face(v.text(), true).w;
                [(id(2000 + i), w, 40), (id(2100 + i), w, 40)]
            })
            .collect(),
        legend,
        legend_light: legend,
        descriptions: [(id(410), 300, 44), (id(411), 340, 44)],
    });
    let mut checked = 0;
    for row in QuickRow::FORK {
        if row.opens() || a.hidden_rows().contains(&row) {
            continue;
        }
        open_at(&mut a, row);
        let mut out = Vec::new();
        a.draw(&mut out);
        let [lx, _, lw, _] = placed(&out, 1100 + row.index()).expect("the lit label");
        let label_ends = lx + lw - MENU_PAD as f32;
        let lit_value = QuickValue::ALL
            .iter()
            .enumerate()
            .find_map(|(i, _)| placed(&out, 2100 + i));
        let [vx, ..] = lit_value.expect("the lit value");
        assert!(
            vx + MENU_PAD as f32 - label_ends >= 16.0,
            "{row:?} in hand puts its value {} px from its label",
            vx + MENU_PAD as f32 - label_ends
        );
        checked += 1;
        while a.quick_menu().is_some() {
            press(&mut a, Btn::B);
        }
    }
    assert_eq!(
        checked, 3,
        "PICO-8's shader, scale and core rows were not all on show"
    );
}
