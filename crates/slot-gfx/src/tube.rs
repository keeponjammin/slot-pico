//! The Tube look's work at the game texture's own size, after the CRT of Super Win the Game: CRTSim
//! by J. Kyle Pittman, CC0 (https://github.com/MinorKeyGames/CRTSim). Each new frame goes
//! through CRTSim's composite pass, which gives it NTSC's colour fringes at sharp edges (their
//! pattern turning each frame), a ring of sharpening across each row, and a short glow that a
//! pixel leaves behind, red longest. Its bloom is then made small and soft from that composite,
//! in a texture a little bigger than the picture so it spills past the edge. GAME_FRAG (mode 11)
//! draws the tube itself. The PICO-8 SDL shim does the same for the owner's PICO-8
//! (cores/pico8-sdl/sdl_init.c); this one is for fake-08's frames.
//!
//! All passes are small and run when a new frame is uploaded, before anything is drawn to the
//! screen, as the glow does (see glow.rs).

use std::cell::Cell;

use crate::pipeline::{SRC_H, SRC_W};
use crate::quad::Quad;

/// The bloom's texture is this many texels across and down, over the picture and half again.
pub(crate) const BLOOM_SIZE: u32 = 48;

/// CRTSim's shadow mask: a 64x32 tile of two staggered rows of red, green and blue phosphor
/// stripes, over two game pixels across and one down. Its own mask.bmp, worked out: each
/// stripe a box with soft edges (within 1/255 on average of the bitmap).
pub(crate) const MASK_W: u32 = 64;
pub(crate) const MASK_H: u32 = 32;

pub(crate) fn mask() -> Vec<u8> {
    fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
    fn edge(u: f32, half: f32, soft: f32) -> f32 {
        1.0 - smooth(half - soft, half + soft, u.abs())
    }
    const DARK: f32 = 79.0;
    const PEAK: [f32; 3] = [255.0, 226.0, 255.0];
    let mut out = Vec::with_capacity((MASK_W * MASK_H * 4) as usize);
    for y in 0..MASK_H {
        for x in 0..MASK_W {
            for (c, peak) in PEAK.iter().enumerate() {
                let mut lit: f32 = 0.0;
                for row in 0..2 {
                    let cx = 16.0 / 3.0 + c as f32 * 32.0 / 3.0 + 32.0 * row as f32;
                    let cy = 16.0 + 16.0 * row as f32;
                    let dx = (x as f32 + 0.5 - cx + 32.0).rem_euclid(64.0) - 32.0;
                    let dy = (y as f32 + 0.5 - cy + 16.0).rem_euclid(32.0) - 16.0;
                    lit = lit.max(edge(dx, 3.625, 1.5) * edge(dy, 10.75, 2.25));
                }
                out.push((DARK + (peak - DARK) * lit).round() as u8);
            }
            out.push(255);
        }
    }
    out
}

pub(crate) struct Tube {
    comp: gl::types::GLuint,
    u_comp_pic: gl::types::GLint,
    u_parity: gl::types::GLint,
    u_keep: gl::types::GLint,
    bloom: gl::types::GLuint,
    u_bloom_pic: gl::types::GLint,
    u_up: gl::types::GLint,
    /// The composite, taking turns: each frame's is made from the one before.
    tex: [gl::types::GLuint; 2],
    fbo: [gl::types::GLuint; 2],
    /// The bloom: across, then down and the bloom.
    glow: [gl::types::GLuint; 2],
    glow_fbo: [gl::types::GLuint; 2],
    mask: gl::types::GLuint,
    shown: Cell<usize>,
    /// Which way the colour fringes lie this frame: they turn each frame.
    parity: Cell<bool>,
    /// The game texture whose frame `tex[shown]` last took in, 0 for none.
    of: Cell<gl::types::GLuint>,
}

fn targets(w: u32, h: u32) -> ([gl::types::GLuint; 2], [gl::types::GLuint; 2]) {
    let tex = [0, 1].map(|_| crate::gl::texture(w, h, gl::LINEAR, gl::CLAMP_TO_EDGE, gl::RGBA, None));
    let mut fbo = [0; 2];
    unsafe {
        gl::GenFramebuffers(2, fbo.as_mut_ptr());
        for (f, t) in fbo.iter().zip(tex) {
            gl::BindFramebuffer(gl::FRAMEBUFFER, *f);
            gl::FramebufferTexture2D(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, t, 0);
        }
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
    }
    (tex, fbo)
}

impl Tube {
    pub fn new() -> Result<Self, crate::surface::GfxError> {
        let comp = crate::shaders::program(crate::shaders::BLIT_VERT, crate::shaders::TUBE_FRAG)?;
        let bloom = crate::shaders::program(crate::shaders::BLIT_VERT, crate::shaders::TUBE_BLOOM_FRAG)?;
        let (tex, fbo) = targets(SRC_W, SRC_H);
        let (glow, glow_fbo) = targets(BLOOM_SIZE, BLOOM_SIZE);
        let pixels = mask();
        let mask = crate::gl::texture(MASK_W, MASK_H, gl::LINEAR, gl::REPEAT, gl::RGBA, Some(&pixels));
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, mask);
            gl::GenerateMipmap(gl::TEXTURE_2D);
            gl::TexParameteri(
                gl::TEXTURE_2D,
                gl::TEXTURE_MIN_FILTER,
                gl::LINEAR_MIPMAP_LINEAR as i32,
            );
            for prog in [comp, bloom] {
                gl::UseProgram(prog);
                gl::Uniform1i(crate::gl::uniform_location(prog, "u_tex"), 0);
                gl::Uniform1i(crate::gl::uniform_location(prog, "u_prev"), 1);
                gl::Uniform4f(crate::gl::uniform_location(prog, "u_uv"), 0.0, 0.0, 1.0, 1.0);
                gl::Uniform2f(
                    crate::gl::uniform_location(prog, "u_src"),
                    SRC_W as f32,
                    SRC_H as f32,
                );
            }
        }
        Ok(Tube {
            comp,
            u_comp_pic: crate::gl::uniform_location(comp, "u_pic"),
            u_parity: crate::gl::uniform_location(comp, "u_parity"),
            u_keep: crate::gl::uniform_location(comp, "u_keep"),
            bloom,
            u_bloom_pic: crate::gl::uniform_location(bloom, "u_pic"),
            u_up: crate::gl::uniform_location(bloom, "u_up"),
            tex,
            fbo,
            glow,
            glow_fbo,
            mask,
            shown: Cell::new(0),
            parity: Cell::new(false),
            of: Cell::new(0),
        })
    }

    /// Forget the composite: the next frame starts it again from nothing.
    pub fn reset(&self) {
        self.of.set(0);
    }

    pub fn mask(&self) -> gl::types::GLuint {
        self.mask
    }

    /// Takes in `game`, a new frame whose picture is `pic` of it (texture coordinates, corner
    /// to corner).
    pub fn take(&self, game: gl::types::GLuint, pic: [f32; 4], quad: &Quad) {
        let next = 1 - self.shown.get();
        // With nothing before it, the composite is the frame's own.
        let keep = if self.of.get() != 0 { 1.0 } else { 0.0 };
        let parity = !self.parity.get();
        unsafe {
            let mut fb = 0;
            let mut view = [0; 4];
            let mut unit1 = 0;
            gl::GetIntegerv(gl::FRAMEBUFFER_BINDING, &mut fb);
            gl::GetIntegerv(gl::VIEWPORT, view.as_mut_ptr());
            // The game pass leaves the bloom it drew with on unit 2: never with it bound while
            // it is drawn into.
            gl::ActiveTexture(gl::TEXTURE2);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::ActiveTexture(gl::TEXTURE1);
            gl::GetIntegerv(gl::TEXTURE_BINDING_2D, &mut unit1);
            gl::BindTexture(gl::TEXTURE_2D, self.tex[self.shown.get()]);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, game);
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.fbo[next]);
            gl::Viewport(0, 0, SRC_W as i32, SRC_H as i32);
            gl::UseProgram(self.comp);
            gl::Uniform4f(self.u_comp_pic, pic[0], pic[1], pic[2], pic[3]);
            gl::Uniform1f(self.u_parity, if parity { 1.0 } else { 0.0 });
            gl::Uniform1f(self.u_keep, keep);
            quad.draw();
            // The bloom: down from the composite, then across that.
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::Viewport(0, 0, BLOOM_SIZE as i32, BLOOM_SIZE as i32);
            gl::UseProgram(self.bloom);
            gl::Uniform4f(self.u_bloom_pic, pic[0], pic[1], pic[2], pic[3]);
            for (pass, src) in [self.tex[next], self.glow[0]].into_iter().enumerate() {
                gl::BindFramebuffer(gl::FRAMEBUFFER, self.glow_fbo[pass]);
                gl::BindTexture(gl::TEXTURE_2D, src);
                gl::Uniform1f(self.u_up, pass as f32);
                quad.draw();
            }
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, unit1 as gl::types::GLuint);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindFramebuffer(gl::FRAMEBUFFER, fb as gl::types::GLuint);
            gl::Viewport(view[0], view[1], view[2], view[3]);
        }
        self.shown.set(next);
        self.parity.set(parity);
        self.of.set(game);
    }

    /// The composite and the bloom to draw `game` with, made now unless they already are.
    pub fn of(
        &self,
        game: gl::types::GLuint,
        pic: [f32; 4],
        quad: &Quad,
    ) -> (gl::types::GLuint, gl::types::GLuint) {
        if self.of.get() != game {
            self.reset();
            self.take(game, pic, quad);
        }
        (self.tex[self.shown.get()], self.glow[1])
    }
}

impl Drop for Tube {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteFramebuffers(2, self.fbo.as_ptr());
            gl::DeleteTextures(2, self.tex.as_ptr());
            gl::DeleteFramebuffers(2, self.glow_fbo.as_ptr());
            gl::DeleteTextures(2, self.glow.as_ptr());
            gl::DeleteTextures(1, &self.mask);
            gl::DeleteProgram(self.comp);
            gl::DeleteProgram(self.bloom);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_mask_is_crtsims_on_average() {
        let m = super::mask();
        assert_eq!(m.len(), (super::MASK_W * super::MASK_H * 4) as usize);
        let rgb: f32 = m
            .chunks(4)
            .map(|p| (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0)
            .sum::<f32>()
            / (super::MASK_W * super::MASK_H) as f32
            / 255.0;
        // CRTSim's mask.bmp averages 0.4075; the bloom counts on 0.41 (TUBE_MASK_MEAN).
        assert!((rgb - 0.409).abs() < 0.003, "{rgb}");
        // Red lit at the middle of the first stripe, green dark there.
        let at = |x: usize, y: usize, c: usize| m[(y * 64 + x) * 4 + c];
        assert_eq!(at(5, 16, 0), 255);
        assert_eq!(at(5, 16, 1), 79);
    }
}
