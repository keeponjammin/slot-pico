//! The fork's own quick-menu rows and values: PICO-8's screen page, the PICO-8 core, its
//! shaders and the names PICO-8's pad gives its buttons.
//!
//! Upstream's lists in `quick_menu.rs` stay as upstream has them, so that a new slot release
//! merges without touching them. The fork's rows are declared in one block amid upstream's in
//! the enums, `ALL` puts every row at its own index, and upstream's page functions ask here
//! first.

use super::{quick_text_face, QuickMenu, QuickMenuFaces, QuickRow, QuickValue, DIM_INK, MENU_INK};
use crate::draw::TexId;
use crate::plate::UndoFace;

impl QuickRow {
    /// The fork's rows, in declaration order.
    pub const FORK: [QuickRow; 4] = [
        QuickRow::ScreenPico8,
        QuickRow::Pico8Shader,
        QuickRow::Pico8Scale,
        QuickRow::Pico8Core,
    ];

    /// The Screen page as the fork shows it: upstream's platforms, then PICO-8.
    pub const SCREEN_WITH_PICO8: [QuickRow; QuickRow::SCREEN.len() + 1] =
        appended(&QuickRow::SCREEN, QuickRow::ScreenPico8);

    /// PICO-8's own screen settings: no colour correction, frame blending, bezel or overlay,
    /// as it has none of the Game Boy's screen to imitate.
    pub const SCREEN_PICO8: [QuickRow; 2] = [QuickRow::Pico8Shader, QuickRow::Pico8Scale];

    /// The Gameplay page as the fork shows it: upstream's rows, then the PICO-8 core.
    pub const GAME_WITH_PICO8: [QuickRow; QuickRow::GAME.len() + 1] =
        appended(&QuickRow::GAME, QuickRow::Pico8Core);

    /// The rows PICO-8's pad names its own way: its X and O buttons and its pause button, where
    /// a Game Boy has A, B and Start.
    pub const PICO8_NAMED: [QuickRow; 5] = [
        QuickRow::GameA,
        QuickRow::GameB,
        QuickRow::GameStart,
        QuickRow::GameTurboA,
        QuickRow::GameTurboB,
    ];

    pub fn is_fork(self) -> bool {
        QuickRow::FORK.contains(&self)
    }

    /// What the row is called on PICO-8's pad, where that differs from its usual name. The
    /// core's A is PICO-8's X and its B is PICO-8's O.
    pub fn pico8_label(self) -> Option<&'static str> {
        match self {
            QuickRow::GameA => Some("X Button"),
            QuickRow::GameB => Some("O Button"),
            QuickRow::GameStart => Some("Pause"),
            QuickRow::GameTurboA => Some("Turbo X"),
            QuickRow::GameTurboB => Some("Turbo O"),
            _ => None,
        }
    }

    /// The page a row is on where the fork has its own: PICO-8's screen page, and upstream's
    /// Screen and Gameplay pages with PICO-8's rows added.
    pub(super) fn fork_page(self) -> Option<&'static [QuickRow]> {
        match self {
            QuickRow::Pico8Shader | QuickRow::Pico8Scale => Some(&QuickRow::SCREEN_PICO8),
            QuickRow::ScreenPico8 => Some(&QuickRow::SCREEN_WITH_PICO8),
            QuickRow::Pico8Core => Some(&QuickRow::GAME_WITH_PICO8),
            r if QuickRow::SCREEN.contains(&r) => Some(&QuickRow::SCREEN_WITH_PICO8),
            r if QuickRow::GAME.contains(&r) => Some(&QuickRow::GAME_WITH_PICO8),
            _ => None,
        }
    }

    pub(super) fn fork_parent(self) -> Option<QuickRow> {
        match self.page()[0] {
            QuickRow::Pico8Shader => Some(QuickRow::ScreenPico8),
            _ => None,
        }
    }

    pub(super) fn fork_child(self) -> Option<QuickRow> {
        match self {
            QuickRow::ScreenPico8 => Some(QuickRow::SCREEN_PICO8[0]),
            _ => None,
        }
    }

    /// The Screen page is centred with PICO-8 on it, as upstream's is without.
    pub(super) fn fork_centred(self) -> bool {
        self.page() == QuickRow::SCREEN_WITH_PICO8
    }

    pub(super) fn fork_opens(self) -> bool {
        self == QuickRow::ScreenPico8
    }
}

impl QuickValue {
    /// The fork's values, in declaration order.
    pub const FORK: [QuickValue; 7] = [
        QuickValue::Crt,
        QuickValue::Transparent,
        QuickValue::Glass,
        QuickValue::Circuit,
        QuickValue::Tube,
        QuickValue::Fake08,
        QuickValue::Pico8,
    ];

    pub fn is_fork(self) -> bool {
        QuickValue::FORK.contains(&self)
    }
}

/// The label faces for PICO-8's own button names, in `QuickRow::PICO8_NAMED` order. They go
/// after every row's own label in `QuickMenuFaces::labels`.
pub fn pico8_label_faces() -> Vec<[UndoFace; 2]> {
    QuickRow::PICO8_NAMED
        .iter()
        .map(|r| {
            let name = r.pico8_label().unwrap_or(r.label());
            [false, true].map(|lit| quick_text_face(name, if lit { MENU_INK } else { DIM_INK }))
        })
        .collect()
}

impl QuickMenu<'_> {
    /// The row's label faces: over a PICO-8 game, PICO-8's own name for it where it has one.
    pub(super) fn label_of<'f>(
        &self,
        faces: &'f QuickMenuFaces,
        row: QuickRow,
    ) -> Option<&'f [(TexId, u32, u32); 2]> {
        let own = QuickRow::PICO8_NAMED
            .iter()
            .position(|r| *r == row)
            .filter(|_| self.pico8)
            .and_then(|at| faces.labels.get(QuickRow::ALL.len() + at));
        own.or_else(|| faces.labels.get(row.index()))
    }
}

/// `rows` with `last` after them.
const fn appended<const N: usize>(rows: &[QuickRow], last: QuickRow) -> [QuickRow; N] {
    assert!(rows.len() + 1 == N);
    let mut out = [last; N];
    let mut i = 0;
    while i < rows.len() {
        out[i] = rows[i];
        i += 1;
    }
    out
}

/// Upstream's rows and the fork's, each at the index it was declared at. The build fails when
/// a row is left out or listed twice.
pub(super) const fn rows_by_index<const N: usize>(
    upstream: &[QuickRow],
    fork: &[QuickRow],
) -> [QuickRow; N] {
    assert!(upstream.len() + fork.len() == N, "a row is left out");
    let mut out = [fork[0]; N];
    let mut placed = [false; N];
    let mut i = 0;
    while i < N {
        let row = match i < upstream.len() {
            true => upstream[i],
            false => fork[i - upstream.len()],
        };
        let at = row as usize;
        assert!(at < N && !placed[at], "a row is listed twice");
        out[at] = row;
        placed[at] = true;
        i += 1;
    }
    out
}

/// Upstream's values and the fork's, each at the index it was declared at. The build fails
/// when a value is left out or listed twice.
pub(super) const fn values_by_index<const N: usize>(
    upstream: &[QuickValue],
    fork: &[QuickValue],
) -> [QuickValue; N] {
    assert!(upstream.len() + fork.len() == N, "a value is left out");
    let mut out = [fork[0]; N];
    let mut placed = [false; N];
    let mut i = 0;
    while i < N {
        let value = match i < upstream.len() {
            true => upstream[i],
            false => fork[i - upstream.len()],
        };
        let at = value as usize;
        assert!(at < N && !placed[at], "a value is listed twice");
        out[at] = value;
        placed[at] = true;
        i += 1;
    }
    out
}
