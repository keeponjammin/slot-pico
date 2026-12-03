//! Handing the device to a program of slot's own, a port or the owner's PICO-8, and taking
//! it back: the cart is seated as any other, its boot screen comes on, and slot stands still
//! on that frame until the program quits and the cart is ejected.

use super::*;

/// The longest first step a cart takes into the slot: one frame.
pub(super) const FIRST_STEP_S: f32 = 1.0 / 60.0;
/// How long a cart wholly in the slot waits before the screen comes on.
const SHORT_HOLD_S: f32 = 0.06;

/// When slot hands a program of its own the device, a port or the owner's
/// PICO-8: once the cart is seated and its screen has powered on, as a
/// game's does, onto the game's boot screen (see `boot_screen`), which then
/// sharpens and is seen whole. It stays on screen while the program starts.
pub const HAND_OFF_AT: f32 = INSERT_S + POWER_ON_S + BOOT_SHARPEN_S + BOOT_HOLD_S;

/// The boot screen shows first as a game frame, which the power-on lights,
/// then whole, over this long.
const BOOT_SHARPEN_S: f32 = 0.15;
const BOOT_HOLD_S: f32 = 0.05;

/// How long before the eject a cart given back by a program still quitting
/// waits in the slot once it has quit: slot's sound device takes a fifth of
/// a second to open again after that program lets it go, and the eject's
/// click would be lost before.
pub(super) const OUTSIDE_HOLD_S: f32 = 0.3;

/// The boot screen of `cart`, which slot hands to a program of its own, on a
/// `w` by `h` screen: a port's screenshot and name, or a PICO-8 cart's label,
/// pixels kept square, and its name.
fn boot_screen_of(cart: &Cart, w: u32, h: u32) -> crate::boot_screen::Boot {
    let (picture, title) = match cart.platform {
        Platform::Ports => (
            crate::ports::boot_picture(&cart.rom),
            crate::ports::title(&cart.rom),
        ),
        _ => (
            cart.label
                .as_deref()
                .and_then(slot_ui::decode_png)
                .map(|(rgba, w, h)| crate::boot_screen::Picture {
                    rgba,
                    w,
                    h,
                    pixel_art: true,
                }),
            None,
        ),
    };
    let title = title.unwrap_or_else(|| cart.stem.clone());
    crate::boot_screen::compose(picture.as_ref(), &title, w, h)
}

impl App {
    /// slot starts again with a cart it hands off still in the slot, at `i` on shelf `at`:
    /// picks up from there and ejects it.
    pub(super) fn eject_seated(&mut self, at: usize, i: usize) {
        self.shelf_at = at;
        self.shelf_mut().select(i);
        self.eject_on_return(i);
    }

    /// Readies the cart at `at` to go in, saying whether slot hands it to a program of its
    /// own, or `None` when it cannot go in now: refused, or waiting for the ports runtime.
    pub(super) fn ready_to_insert(&mut self, at: usize, platform: Platform) -> Option<bool> {
        let outside = self.hands_off(&self.shelf().carts[at]);
        let rom = self.shelf().carts[at].rom.clone();
        // Kid mode turned on since the shelf was last scanned still keeps
        // PortMaster shut.
        if platform == Platform::Ports && crate::ports::is_portmaster(&rom) && self.kid_locked() {
            self.refuse();
            return None;
        }
        // No port starts while the runtime is being replaced under it.
        if platform == Platform::Ports
            && (self.fork.ports_fetch.is_some()
                || self
                    .root
                    .as_ref()
                    .is_some_and(|r| !crate::ports::ready_for(r, &rom)))
        {
            self.get_ports_runtime();
            return None;
        }
        if outside && !self.can_hand_off(at) {
            self.refuse();
            return None;
        }
        Some(outside)
    }

    /// Notes whether the cart at `at`, going in, is handed to a program of its own, and if it
    /// is, starts making its boot screen.
    pub(super) fn seat_outside(&mut self, at: usize, outside: bool) {
        self.fork.seated_outside = outside;
        self.fork.boot = None;
        self.fork.boot_job = None;
        if outside {
            let id = self.fork.boot_next;
            self.fork.boot_next += 1;
            let canvas = self.canvas();
            let (w, h) = (canvas.w.round() as u32, canvas.h.round() as u32);
            let cart = self.shelf().carts[at].clone();
            self.fork.boot_job = std::thread::Builder::new()
                .name("slot-boot-screen".into())
                .spawn(move || boot_screen_of(&cart, w, h))
                .ok()
                .map(|job| (id, job));
        }
    }

    /// slot starts again after a program it handed a cart to quits. That program left the
    /// screen as slot handed it over, the cart seated in the slot, so slot picks up from
    /// there and ejects the cart onto the shelf.
    fn eject_on_return(&mut self, i: usize) {
        let cart = self.shelf().carts[i].clone();
        eprintln!("slot: {} came back from {}, ejecting", cart.stem, cart.platform.name());
        self.seated_platform = Some(cart.platform);
        self.fork.seated_outside = true;
        self.phase = Phase::Ejecting {
            cart: cart.stem,
            t: -EJECT_HOLD_S,
        };
    }

    /// What slot is handing the device to, once the seated cart is held in
    /// the slot. slot keeps running meanwhile, stopped on that frame.
    pub fn handing_off(&self) -> Option<&crate::outside::Outside> {
        self.fork.outside.as_ref()
    }

    /// Takes what to hand the device to, for the frontend to run.
    pub fn take_hand_off(&mut self) -> Option<crate::outside::Outside> {
        self.fork.outside.take()
    }

    /// Whether the program slot handed the device to is still quitting. The
    /// cart it gave back stays in the slot until it has, so the eject's click
    /// is not lost while that program still has the sound device.
    pub fn set_outside_quitting(&mut self, quitting: bool) {
        self.fork.outside_quitting = quitting;
    }

    /// Hands off the old way, for a frontend that cannot run the program
    /// itself: leaves what to run for the launcher and exits, and the
    /// launcher starts slot again after, which ejects the cart.
    pub fn hand_off_by_relaunch(&mut self, outside: &crate::outside::Outside) {
        let launch = match outside {
            crate::outside::Outside::Pico8(launch) => launch,
            // The launcher only knows how to run PICO-8.
            crate::outside::Outside::Port(script) => {
                eprintln!("slot: ports: cannot run {} by relaunching", script.display());
                return self.back_from_outside();
            }
        };
        let written = std::env::var_os(crate::loading_mark::RUN_VAR)
            .ok_or_else(|| format!("no {} to hand off through", crate::loading_mark::RUN_VAR))
            .and_then(|run| {
                crate::pico8::write_next(std::path::Path::new(&run), launch)
                    .map_err(|e| e.to_string())
            });
        match written {
            Ok(()) => self.relaunching = true,
            Err(e) => {
                eprintln!("slot: pico8: {e}");
                self.back_from_outside();
            }
        }
    }

    /// The program slot handed the device to has given it back, with the
    /// seated cart on screen as slot left it: pick up the levels it may have
    /// changed, and eject the cart onto the shelf, as slot does when it
    /// starts again after one.
    pub fn back_from_outside(&mut self) {
        self.fork.outside = None;
        self.fork.boot = None;
        self.fork.boot_job = None;
        // The frame that handed off had just begun to light the screen; the
        // one on screen is the seated cart before that, as slot left it.
        self.screen = 0.0;
        let Some(root) = self.root.clone() else {
            return;
        };
        let disk = read_slot_state(&root);
        self.state.volume = disk.volume;
        self.state.volume_hp = disk.volume_hp;
        self.state.muted = disk.muted;
        self.state.muted_hp = disk.muted_hp;
        self.state.brightness = disk.brightness;
        self.state.dim = disk.dim;
        // The blue light shortcut works outside slot too.
        self.state.blue_light = disk.blue_light;
        if let Some(power) = &mut self.power {
            power.set_backlight(self.state.brightness + 1);
        }
        let Some(cart) = self.seated_cart().cloned() else {
            self.phase = Phase::Shelf;
            return;
        };
        // Splore may have put carts favourited there on the shelf, and
        // PortMaster ports installed there.
        if crate::pico8::is_splore(&cart.rom) {
            crate::pico8::write_labels(&root);
        }
        if crate::ports::is_portmaster(&cart.rom) {
            self.fork.port_labels = Some(crate::ports::Labelling::start(&root));
        }
        if crate::pico8::is_splore(&cart.rom) || crate::ports::is_portmaster(&cart.rom) {
            if let Ok(carts) = scan(&root) {
                self.adopt_rescan(carts);
            }
        }
        match self.shelf().carts.iter().position(|c| c.stem == cart.stem && c.platform == cart.platform) {
            Some(i) => self.eject_on_return(i),
            None => {
                self.phase = Phase::Ejecting {
                    cart: cart.stem,
                    t: -EJECT_HOLD_S,
                }
            }
        }
    }

    /// Whether playing `cart` hands the device to another program instead of loading a core:
    /// the Splore card, which only the owner's PICO-8 can open, or a PICO-8 cart whose core
    /// is set to PICO-8 over fake-08, while that PICO-8 is on the card.
    pub(super) fn hands_off(&self, cart: &Cart) -> bool {
        // A port is always a program of its own.
        if cart.platform == Platform::Ports {
            return true;
        }
        if cart.platform != Platform::Pico8 {
            return false;
        }
        if crate::pico8::is_splore(&cart.rom) {
            return true;
        }
        self.root.as_ref().is_some_and(|root| {
            let default = self.default_core(cart.platform);
            let core = slot_store::core_for_platform(root, &cart.stem, cart.platform, default);
            crate::pico8::usable(root, core).runs_outside()
        })
    }

    /// Whether the cart in the slot is played by handing the device over, not by a core.
    pub fn seated_outside(&self) -> bool {
        self.fork.seated_outside && self.seated_cart().is_some()
    }

    /// Whether a cart slot hands to a program of its own is in the slot with
    /// the screen still off: the frame that program powers off into when it
    /// leaves, and slot ejects the cart from.
    pub fn seated_dark(&self) -> bool {
        self.seated_outside()
            && self.screen <= 0.0
            && matches!(
                self.phase,
                Phase::Inserting { t, resumed: false, .. } if (SEATED_AT..INSERT_S).contains(&t)
            )
    }

    /// Whether the cart at `at` can be handed to the program it runs in, checked before it is
    /// inserted so a cart that cannot run is refused on the shelf, not after its animation.
    fn can_hand_off(&self, at: usize) -> bool {
        let Some(cart) = self.shelf().carts.get(at) else {
            return false;
        };
        let Some(root) = &self.root else {
            return false;
        };
        if cart.platform == Platform::Ports && !crate::ports::ready_for(root, &cart.rom) {
            eprintln!(
                "slot: ports: no runtime in {}, refusing {}",
                crate::ports::runtime_dir(root).display(),
                cart.stem
            );
            return false;
        }
        if cart.platform == Platform::Pico8 && !crate::pico8::installed(root) {
            eprintln!(
                "slot: pico8: no PICO-8 in {}, refusing {}",
                crate::pico8::install_dir(root).display(),
                cart.stem
            );
            return false;
        }
        if std::env::var_os(crate::loading_mark::RUN_VAR).is_none() {
            eprintln!("slot: pico8: no {} to hand off through", crate::loading_mark::RUN_VAR);
            return false;
        }
        true
    }

    /// A cart that runs outside slot plays the insert like any other: once it is seated and
    /// held, slot hands the device over, leaving that frame on screen while the program starts.
    pub(super) fn hand_off_when_seated(&mut self) {
        if self.relaunching || self.fork.outside.is_some() {
            return;
        }
        let Phase::Inserting {
            t, resumed: false, ..
        } = self.phase
        else {
            return;
        };
        // The screen powers on first, as a game's does, onto the boot
        // screen, which then stays while the program starts. It is made
        // while the cart goes in; one not made by now is waited for here.
        if t >= HAND_OFF_AT && self.fork.seated_outside {
            if let Some((id, job)) = self.fork.boot_job.take() {
                self.fork.boot = job.join().ok().map(|boot| (id, boot));
            }
            self.hand_off();
        }
    }

    pub(super) fn poll_boot_screen(&mut self) {
        if self.fork.boot_job.as_ref().is_some_and(|(_, j)| j.is_finished()) {
            if let Some((id, job)) = self.fork.boot_job.take() {
                self.fork.boot = job.join().ok().map(|boot| (id, boot));
            }
        }
    }

    /// The boot screen as a game frame, while the screen powers on onto it:
    /// what goes on the panel in place of a game's. `None` while it is still
    /// being made, and the panel powers on dark.
    pub fn panel_still(&self) -> Option<&[u8]> {
        if !self.powering_up() || !self.fork.seated_outside {
            return None;
        }
        self.fork.boot.as_ref().map(|(_, b)| b.still.as_slice())
    }

    /// The boot screen whole, for the frontend to upload once, by its
    /// number: RGBA, `w` by `h`.
    pub fn boot_screen(&self) -> Option<(u64, &[u8], u32, u32)> {
        self.fork.boot
            .as_ref()
            .map(|(id, b)| (*id, b.screen.as_slice(), b.w, b.h))
    }

    /// The texture the frontend put boot screen `id` in.
    pub fn set_boot_face(&mut self, id: u64, face: TexId) {
        self.fork.boot_face = Some((id, face));
    }

    /// The boot screen whole over the powered panel, once it is lit: it
    /// sharpens out of the game frame the power-on lit.
    pub(super) fn draw_boot_screen(&self, out: &mut Vec<Draw>) {
        let Phase::Inserting { t, .. } = self.phase else {
            return;
        };
        let (Some((id, _)), Some((face_id, tex))) = (&self.fork.boot, self.fork.boot_face) else {
            return;
        };
        if *id != face_id || !self.fork.seated_outside {
            return;
        }
        let alpha = ((t - INSERT_S - POWER_ON_S) / BOOT_SHARPEN_S).clamp(0.0, 1.0);
        if alpha <= 0.0 {
            return;
        }
        let canvas = self.canvas();
        out.push(Draw::Tex {
            x: 0.0,
            y: 0.0,
            w: canvas.w,
            h: canvas.h,
            tex,
            alpha,
        });
    }

    /// PICO-8 runs as its own program: remember where the shelf was and that
    /// the cart is in the slot, so slot starting after a crash or a power cut
    /// ejects it, and leave what to run for the frontend. slot stays up,
    /// stopped on the seated cart, while PICO-8 has the device.
    fn hand_off(&mut self) {
        self.play_held = None;
        let Some(cart) = self.seated_cart().cloned() else {
            return;
        };
        eprintln!(
            "slot: handing off {} at {:.1} ms",
            cart.stem,
            crate::boot_time::ms()
        );
        self.stop_romm();
        self.remember_shelf();
        self.state.played(cart.platform, &cart.stem);
        self.state.cart = Some(cart.stem);
        self.state.cart_platform = Some(cart.platform);
        self.persist();
        // slot stands still while the program runs: hold the radio now, for
        // PortMaster, rather than once the shelf would have settled.
        if self.wifi_wanted() {
            self.hold_wifi();
        }
        self.fork.outside = Some(match cart.platform {
            Platform::Ports => crate::outside::Outside::Port(cart.rom.clone()),
            _ => crate::outside::Outside::Pico8(crate::pico8::launch_for(&cart.rom)),
        });
    }

    /// How fast the seated cart's wait before the screen comes on passes. A
    /// Game Boy cart stands out of the slot meanwhile; a floppy and a PICO-8
    /// cart go wholly in, and the screen comes on as soon as they are.
    pub(super) fn seated_hold_rate(&self) -> f32 {
        match self.seated_cart().map(|c| c.platform) {
            Some(Platform::Ports | Platform::Pico8) => INSERT_HOLD_S / SHORT_HOLD_S,
            _ => 1.0,
        }
    }
}
