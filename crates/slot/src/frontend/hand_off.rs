//! Handing the device to a port or the owner's PICO-8 and taking it back, and the boot
//! screen shown meanwhile, as the frontend sees them.

use super::*;

/// The boot screen's texture, and which one is in it.
#[derive(Default)]
pub(super) struct BootFace {
    tex: Option<TexId>,
    sent: Option<u64>,
}

impl Frontend {
    /// Puts this frame's picture on the panel: the boot screen as a game frame while the
    /// screen powers on onto it, a blank panel, or the game's own frame.
    pub(super) fn upload_game(&mut self, compositor: &mut Compositor) {
        if self.session.app().panel_still().is_some() {
            self.picture_is(Picture::Blank, compositor);
            if let Some(still) = self.session.app().panel_still() {
                compositor.upload_game(still);
            }
        } else if let Some([r, g, b]) = self.session.app().blank_panel() {
            self.picture_is(Picture::Blank, compositor);
            let px = (slot_gfx::SRC_W * slot_gfx::SRC_H) as usize;
            compositor.upload_game(&[b, g, r, 0xff].repeat(px));
        } else if let Some(frame) = (!crate::ds_view::seated(&self.session))
            .then(|| self.session.frame())
            .flatten()
        {
            let launch = self.session.launches();
            self.picture_is(Picture::Game(launch, frame.cut()), compositor);
            compositor.upload_game(&frame);
            crate::latency::taken();
        }
    }

    /// Puts each boot screen in its texture once, and tells the app which.
    pub(super) fn sync_boot_screen(&mut self, compositor: &mut Compositor) {
        let mut uploaded = None;
        if let Some((id, rgba, w, h)) = self.session.app().boot_screen() {
            if self.boot.sent != Some(id) {
                uploaded = Some((id, upload_rgba(compositor, &mut self.boot.tex, w, h, rgba)));
            }
        }
        if let Some((id, tex)) = uploaded {
            self.boot.sent = Some(id);
            self.session.app_mut().set_boot_face(id, tex);
        }
    }

    /// What slot is handing the device to, now that the seated cart is held
    /// in the slot. slot's sound is let go meanwhile: the device takes a
    /// quarter of a second to close, and PICO-8 wants it a second later.
    pub fn take_hand_off(&mut self) -> Option<crate::outside::Outside> {
        let launch = self.session.app_mut().take_hand_off()?;
        self.session.close_audio_soon();
        Some(launch)
    }

    /// The device is slot's again. The presses made while it was not are
    /// dropped, though slot learns which buttons are still down, and time
    /// picks up from now rather than jumping over the game.
    pub fn back_from_outside(&mut self, input: &mut dyn InputSource) {
        let stale = input.poll(self.now());
        self.session.observe(stale);
        self.session.reopen_audio();
        self.last = Instant::now();
        self.session.app_mut().back_from_outside();
    }

    /// Whether the program slot handed the device to is still quitting.
    pub fn set_outside_quitting(&mut self, quitting: bool) {
        self.session.app_mut().set_outside_quitting(quitting);
    }

    /// Hands off by exiting, for a frontend that cannot run the program.
    pub fn hand_off_by_relaunch(&mut self, outside: &crate::outside::Outside) {
        self.session.app_mut().hand_off_by_relaunch(outside);
    }
}
