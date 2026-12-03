//! The fork's own tests of the app as a whole, kept apart from upstream's tests/app.rs.

mod common;

use slot::app::{App, Phase};
use slot_input::Action;
use slot_store::{write_slot_state, SlotState};

fn on_shelf(stems: &[&str]) -> (tempfile::TempDir, App) {
    let d = common::tmp_root_with_carts(stems);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..Default::default()
        },
    )
    .unwrap();
    let app = App::boot(d.path());
    (d, app)
}

#[test]
fn a_cart_sets_off_gently_even_after_a_stall() {
    let (_d, mut app) = on_shelf(&["Emerald", "Zzz"]);
    app.apply(Action::Insert);
    assert!(matches!(app.phase(), Phase::Inserting { .. }));
    // The frame the insert started on took half a second, as a save can
    // while the card is busy: the cart still moves a frame's worth.
    app.update(0.5);
    let first = app.seat();
    assert!(
        first > 0.0 && first < 0.05,
        "it moved {first} of the way at once"
    );
    app.update(0.1);
    assert!(app.seat() > first + 0.1, "and then on as usual");
}
