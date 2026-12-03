//! The afterglow of the Circuit look, at the game texture's own size: every frame, each colour
//! of each pixel keeps the brighter of the new frame and what it showed before, faded by
//! `KEEP`. The game shader adds what this holds above the new frame, so a moving sprite leaves
//! a short trail behind it and a sprite a cart flickers on and off holds steady. After the
//! screen filter of Short Circuit by l'indecis. The PICO-8 SDL shim keeps the same afterglow
//! for the owner's PICO-8 (cores/pico8-sdl/sdl_init.c); this one is for fake-08's frames.
//!
//! The pass is small (one texel per game pixel), and runs when a new frame is uploaded, before
//! anything is drawn to the screen, as the glow does (see glow.rs).

use std::cell::Cell;

use crate::pipeline::{SRC_H, SRC_W};
use crate::quad::Quad;

/// How much of the afterglow is left after one frame: a white pixel's trail is faint after
/// six frames and gone after fourteen. As cores/pico8-sdl/sdl_init.c.
pub(crate) const KEEP: f32 = 0.65;

pub(crate) struct Trail {
    prog: gl::types::GLuint,
    u_keep: gl::types::GLint,
    tex: [gl::types::GLuint; 2],
    fbo: [gl::types::GLuint; 2],
    shown: Cell<usize>,
    /// The game texture whose frame `tex[shown]` last took in, 0 for none.
    of: Cell<gl::types::GLuint>,
}

impl Trail {
    pub fn new() -> Result<Self, crate::surface::GfxError> {
        let prog = crate::shaders::program(crate::shaders::BLIT_VERT, crate::shaders::TRAIL_FRAG)?;
        let tex = [0, 1].map(|_| {
            crate::gl::texture(SRC_W, SRC_H, gl::NEAREST, gl::CLAMP_TO_EDGE, gl::RGBA, None)
        });
        let mut fbo = [0; 2];
        unsafe {
            gl::GenFramebuffers(2, fbo.as_mut_ptr());
            for (f, t) in fbo.iter().zip(tex) {
                gl::BindFramebuffer(gl::FRAMEBUFFER, *f);
                gl::FramebufferTexture2D(
                    gl::FRAMEBUFFER,
                    gl::COLOR_ATTACHMENT0,
                    gl::TEXTURE_2D,
                    t,
                    0,
                );
            }
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            gl::UseProgram(prog);
            gl::Uniform1i(crate::gl::uniform_location(prog, "u_tex"), 0);
            gl::Uniform1i(crate::gl::uniform_location(prog, "u_prev"), 1);
            gl::Uniform4f(
                crate::gl::uniform_location(prog, "u_uv"),
                0.0,
                0.0,
                1.0,
                1.0,
            );
        }
        Ok(Trail {
            prog,
            u_keep: crate::gl::uniform_location(prog, "u_keep"),
            tex,
            fbo,
            shown: Cell::new(0),
            of: Cell::new(0),
        })
    }

    /// Forget the afterglow: the next frame starts it again from nothing.
    pub fn reset(&self) {
        self.of.set(0);
    }

    /// Takes in `game`, a new frame.
    pub fn take(&self, game: gl::types::GLuint, quad: &Quad) {
        let next = 1 - self.shown.get();
        // With nothing to fade, the afterglow starts as the frame itself.
        let keep = if self.of.get() != 0 { KEEP } else { 0.0 };
        unsafe {
            let mut fb = 0;
            let mut view = [0; 4];
            let mut unit1 = 0;
            gl::GetIntegerv(gl::FRAMEBUFFER_BINDING, &mut fb);
            gl::GetIntegerv(gl::VIEWPORT, view.as_mut_ptr());
            // The game pass leaves the afterglow it drew with on unit 3: never with it bound
            // while it is drawn into.
            gl::ActiveTexture(gl::TEXTURE3);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::ActiveTexture(gl::TEXTURE1);
            gl::GetIntegerv(gl::TEXTURE_BINDING_2D, &mut unit1);
            gl::BindTexture(gl::TEXTURE_2D, self.tex[self.shown.get()]);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, game);
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.fbo[next]);
            gl::Viewport(0, 0, SRC_W as i32, SRC_H as i32);
            gl::UseProgram(self.prog);
            gl::Uniform1f(self.u_keep, keep);
            quad.draw();
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, unit1 as gl::types::GLuint);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindFramebuffer(gl::FRAMEBUFFER, fb as gl::types::GLuint);
            gl::Viewport(view[0], view[1], view[2], view[3]);
        }
        self.shown.set(next);
        self.of.set(game);
    }

    /// The afterglow to draw `game` with: its own when `game` is the frame it last took in,
    /// otherwise `game` itself, which adds nothing (a still, or a frame from before the look
    /// was chosen).
    pub fn of(&self, game: gl::types::GLuint) -> gl::types::GLuint {
        match self.of.get() == game {
            true => self.tex[self.shown.get()],
            false => game,
        }
    }
}

impl Drop for Trail {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteFramebuffers(2, self.fbo.as_ptr());
            gl::DeleteTextures(2, self.tex.as_ptr());
            gl::DeleteProgram(self.prog);
        }
    }
}
