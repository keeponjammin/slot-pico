//! What PICO-8 and ports keep in the app, held in one field of it.

use super::*;

/// How long a screen takes to power off, for PICO-8's own menu to power off as slot does.
pub(crate) const POWER_OFF_S: f32 = super::POWER_OFF_S;

/// The app's state for PICO-8 carts and ports: the hand-off to a program of slot's own, the
/// boot screen shown meanwhile, the ports runtime coming in and the faces they wear.
#[derive(Default)]
pub(super) struct Fork {
    pub(super) core_pico8_socket_faces: Vec<TexId>,
    pub(super) core_pico8_chip_faces: Vec<TexId>,
    pub(super) core_pico8_blank_chip_face: Option<TexId>,
    /// What slot hands the device to next, set once the seated cart is held
    /// in the slot: the frontend runs it and calls `back_from_outside`.
    pub(super) outside: Option<crate::outside::Outside>,
    /// Getting the runtime ports need, the first time one is played.
    pub(super) ports_fetch: Option<crate::ports::Fetch>,
    /// Labels for ports that have none, written as slot boots and once PortMaster quits.
    pub(super) port_labels: Option<crate::ports::Labelling>,
    /// What the screen shows while a program slot hands the device to
    /// starts: made on a thread of its own while the cart goes in, numbered so
    /// the frontend uploads each once, and the texture it is in.
    pub(super) boot: Option<(u64, crate::boot_screen::Boot)>,
    pub(super) boot_job: Option<(u64, std::thread::JoinHandle<crate::boot_screen::Boot>)>,
    pub(super) boot_face: Option<(u64, TexId)>,
    pub(super) boot_next: u64,
    /// A floppy's metal shutter alone, which slides open as it goes in.
    pub(super) floppy_shutter: Option<TexId>,
    /// What an open floppy shows while the ports runtime comes in.
    pub(super) floppy_fetch: Option<slot_ui::FloppyFetchTex>,
    /// How far the ports runtime is in, for that scene.
    pub(super) ports_fetch_view: slot_ui::FloppyFetchView,
    /// The port whose floppy opened to get the runtime: once it is in, the
    /// floppy closes and goes into the slot.
    pub(super) ports_fetch_for: Option<String>,
    pub(super) play_when_closed: Option<String>,
    /// The program slot handed the device to has given it back but is still
    /// quitting, holding the sound device: the cart waits in the slot.
    pub(super) outside_quitting: bool,
    /// Whether the cart in the slot is played by handing the device to another program (the
    /// owner's own PICO-8) instead of a core slot loads. Set as it goes in.
    pub(super) seated_outside: bool,
}

/// The carts on the card slot puts on its shelves as it boots: PICO-8 carts slot can play,
/// and the ports kid mode allows.
pub(super) fn playable_on(root: &Path, carts: Vec<Cart>) -> Vec<Cart> {
    let kid_mode = read_slot_state(root).kid_mode != KidMode::Off;
    crate::ports::playable(crate::pico8::playable(root, carts), kid_mode)
}

impl App {
    /// The carts on the card slot puts on its shelves, as `playable_on` as it boots.
    pub(super) fn playable(&self, carts: Vec<Cart>) -> Vec<Cart> {
        let carts = match &self.root {
            Some(root) => crate::pico8::playable(root, carts),
            None => carts,
        };
        crate::ports::playable(carts, self.state.kid_mode != KidMode::Off)
    }

    /// Keeps up with what PICO-8 and ports do on threads of their own: the ports runtime
    /// coming in, the ports' labels being cut, and the boot screen being made.
    pub(super) fn poll_pico8_ports(&mut self) {
        self.poll_ports_fetch();
        self.poll_port_labels();
        self.poll_boot_screen();
    }
}
