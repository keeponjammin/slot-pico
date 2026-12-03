//! The fork's own banners: PICO-8's shaders and getting ports ready.
//!
//! Upstream's `FIXED` list in `toast.rs` stays as upstream has it, so that a new slot release
//! merges without touching it. The fork's banners come after all of upstream's, the palettes and
//! the duplicate warnings included, in `Toast::all` and so in the faces uploaded from it.

use super::{bound_rows, Toast, WARNING_HOLD_MS};
use slot_store::GbColors;

impl Toast {
    /// The fork's banners, in the order their faces are uploaded.
    pub(super) const FORK: [Toast; 9] = [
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

    pub fn is_fork(self) -> bool {
        Toast::FORK.contains(&self)
    }

    /// A fork banner's place in `Toast::all`: after every one of upstream's.
    pub(super) fn fork_index(self) -> Option<usize> {
        let at = Toast::FORK.iter().position(|t| *t == self)?;
        Some(Toast::FIXED.len() + GbColors::all().count() + bound_rows().count() + at)
    }

    pub(super) fn fork_hold_ms(self) -> Option<crate::hud::Millis> {
        match self {
            // Getting ports ready is said again for as long as it takes.
            Toast::PortsFetching
            | Toast::PortsReady
            | Toast::PortsFetchFailed
            | Toast::PortsNeedWifi => Some(WARNING_HOLD_MS),
            _ => None,
        }
    }
}
