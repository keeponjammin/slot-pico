//! The faces PICO-8 carts and floppies wear on the shelf, which the frontend makes and
//! hands over.

use super::*;

impl App {
    pub fn set_pico8_cart_shadow(&mut self, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_pico8_shadow(face);
        }
    }

    pub fn set_pico8_cart_backing(&mut self, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_pico8_backing(face);
        }
    }

    pub fn set_floppy_shadow(&mut self, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_floppy_shadow(face);
        }
    }

    pub fn set_floppy_backing(&mut self, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_floppy_backing(face);
        }
    }

    pub fn set_floppy_fetch(&mut self, faces: slot_ui::FloppyFetchTex) {
        self.fork.floppy_fetch = Some(faces);
    }

    pub fn set_floppy_shutter(&mut self, face: TexId) {
        self.fork.floppy_shutter = Some(face);
    }

    pub fn set_cart_open(&mut self, shelf: usize, index: usize, tex: TexId) -> Option<TexId> {
        self.shelves.get_mut(shelf)?.1.set_open(index, tex)
    }

    /// The seats' silkscreen and the chips for a PICO-8 cart's own board, one of each per core.
    pub fn set_core_pico8_part_faces(
        &mut self,
        sockets: Vec<TexId>,
        chips: Vec<TexId>,
        blank: TexId,
    ) {
        self.fork.core_pico8_socket_faces = sockets;
        self.fork.core_pico8_chip_faces = chips;
        self.fork.core_pico8_blank_chip_face = Some(blank);
    }
}
