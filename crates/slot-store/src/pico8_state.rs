//! PICO-8's own settings, kept in slot.state beside slot's: its shader, its scale and the
//! core its carts play on. PICO-8 is no Game Boy: it has no colour correction, frame
//! blending, bezels or overlays, and borrows none of the Game Boy's settings.

use crate::core::Core;
use crate::platform::Platform;
use crate::slot_state::{Scale, Shader};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pico8Settings {
    pub shader: Shader,
    pub scale: Scale,
    /// The core PICO-8 carts play on unless one was picked for the cart itself.
    pub core: Core,
}

impl Default for Pico8Settings {
    fn default() -> Self {
        Pico8Settings {
            shader: Shader::Off,
            scale: Scale::Integer,
            core: Core::Fake08,
        }
    }
}

impl Scale {
    /// The sizes a PICO-8 picture comes in: whole multiples of its 128 pixels, or as tall
    /// as the screen. There is no Game Boy Advance SP frame to match.
    pub const PICO8: [Scale; 2] = [Scale::Integer, Scale::Fit];
}

impl Shader {
    /// PICO-8 draws on no LCD of its own: its pixels stay sharp, gridded, or smoothed when
    /// they are not scaled by a whole number.
    pub const PICO8: [Shader; 7] = [
        Shader::Off,
        Shader::Grid,
        Shader::Shimmerless,
        Shader::Crt,
        Shader::Glass,
        Shader::Circuit,
        Shader::Tube,
    ];
}

/// Writes PICO-8's settings as lines of slot.state.
pub(crate) fn write(text: &mut String, p: &Pico8Settings) {
    text.push_str(&format!("shader_pico8={}\n", p.shader.name()));
    text.push_str(&format!("scale_pico8={}\n", p.scale.name()));
    text.push_str(&format!("pico8_core={}\n", p.core.as_str()));
}

/// PICO-8's settings as slot.state is read, line by line.
#[derive(Default)]
pub(crate) struct Reader {
    shader: Option<Shader>,
    scale: Option<Scale>,
    core: Option<Core>,
}

impl Reader {
    /// Takes the line `key=value` if it is one of PICO-8's, saying whether it was.
    pub(crate) fn read(&mut self, key: &str, value: &str) -> bool {
        match key {
            "shader_pico8" => {
                self.shader = Shader::parse(value).filter(|s| Shader::PICO8.contains(s))
            }
            "scale_pico8" => self.scale = Scale::parse(value).filter(|s| Scale::PICO8.contains(s)),
            "pico8_core" => self.core = Core::parse(value).filter(|c| c.runs(Platform::Pico8)),
            _ => return false,
        }
        true
    }

    /// The settings read, with those missing or not understood as they are by default.
    pub(crate) fn finish(self) -> Pico8Settings {
        let fallback = Pico8Settings::default();
        Pico8Settings {
            shader: self.shader.unwrap_or(fallback.shader),
            scale: self.scale.unwrap_or(fallback.scale),
            core: self.core.unwrap_or(fallback.core),
        }
    }
}
