//! The faces PICO-8 carts and floppies wear, made and handed to the app.

use super::*;

/// The seats' silkscreen and the chips for a PICO-8 cart's own board, one of each per core,
/// and the blank chip.
pub(super) struct Pico8Parts {
    sockets: Vec<CartFace>,
    chips: Vec<CartFace>,
    blank_chip: CartFace,
}

impl Pico8Parts {
    pub(super) fn make() -> Pico8Parts {
        Pico8Parts {
            sockets: slot_store::Core::ALL
                .iter()
                .map(|c| slot_ui::pico8_socket_face(*c))
                .collect(),
            chips: slot_store::Core::ALL
                .iter()
                .map(|c| slot_ui::pico8_chip_face(Some(*c)))
                .collect(),
            blank_chip: slot_ui::pico8_chip_face(None),
        }
    }

    /// The parts as textures, each made by `cart`.
    pub(super) fn place(
        self,
        cart: &mut impl FnMut(CartFace) -> TexId,
    ) -> (Vec<TexId>, Vec<TexId>, TexId) {
        let sockets = self.sockets.into_iter().map(&mut *cart).collect();
        let chips = self.chips.into_iter().map(&mut *cart).collect();
        let blank = cart(self.blank_chip);
        (sockets, chips, blank)
    }
}

impl Frontend {
    /// PICO-8 carts' and floppies' shadows and backings, a floppy's shutter, and what an
    /// open floppy shows while the ports runtime comes in.
    pub(super) fn place_pico8_ports_faces(&mut self, compositor: &mut Compositor) {
        let shadow = slot_ui::shape_shadow(slot_ui::CartShape::Pico8);
        let id = compositor.create_texture(shadow.w, shadow.h, &shadow.rgba);
        self.session.app_mut().set_pico8_cart_shadow(id);
        let board = slot_ui::cart_backing(slot_ui::CartShape::Pico8);
        let id = compositor.create_texture(board.w, board.h, &board.rgba);
        self.session.app_mut().set_pico8_cart_backing(id);
        let shadow = slot_ui::shape_shadow(slot_ui::CartShape::Floppy);
        let id = compositor.create_texture(shadow.w, shadow.h, &shadow.rgba);
        self.session.app_mut().set_floppy_shadow(id);
        let disk = slot_ui::cart_backing(slot_ui::CartShape::Floppy);
        let id = compositor.create_texture(disk.w, disk.h, &disk.rgba);
        self.session.app_mut().set_floppy_backing(id);
        let shutter = slot_ui::floppy_shutter_face();
        let id = compositor.create_texture(shutter.w, shutter.h, &shutter.rgba);
        self.session.app_mut().set_floppy_shutter(id);
        let fetch = slot_ui::floppy_fetch_faces();
        let mut up = |f: &slot_ui::CartFace| compositor.create_texture(f.w, f.h, &f.rgba);
        let tex = slot_ui::FloppyFetchTex {
            matte: up(&fetch.matte),
            inner: up(&fetch.inner),
            hub: up(&fetch.hub),
            head: up(&fetch.head),
        };
        self.session.app_mut().set_floppy_fetch(tex);
    }
}
