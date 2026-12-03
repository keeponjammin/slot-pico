use std::f32::consts::PI;

const BRIGHTEN_SCANLINES: f32 = 16.0;
const BRIGHTEN_LCD: f32 = 4.0;
const OFFSETS: [f32; 3] = [PI / 2.0, PI * (0.5 - 2.0 / 3.0), PI * (0.5 - 4.0 / 3.0)];

pub fn lcd3x_factors(x: f32, y: f32) -> [f32; 3] {
    let yfactor = (BRIGHTEN_SCANLINES + (2.0 * PI * y).sin()) / (BRIGHTEN_SCANLINES + 1.0);
    OFFSETS.map(|o| yfactor * (BRIGHTEN_LCD + (2.0 * PI * x + o).sin()) / (BRIGHTEN_LCD + 1.0))
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ScreenEffect {
    None,
    Lcd3x,
    Grid,
    Dot,
    Simpletex,
    Shimmerless,
    LcdGrid,
    /// PICO-8's CRT look: scanlines, a glow around bright pixels and livelier colours.
    Crt,
    /// An unlit Game Boy screen over a warm, grainy backing (slotPlus's Transparent).
    Transparent,
    /// PICO-8's pixels floating over a dark board, casting soft shadows onto it.
    Glass,
    /// PICO-8 as Short Circuit by l'indecis shows it: thin lines between the rows, a reddish
    /// halo, a short afterglow and punchy colours.
    Circuit,
    /// PICO-8 on the CRT of Super Win the Game (CRTSim, CC0), its tube much flatter: colour
    /// fringes, a shadow mask, a short glow behind what moves, bloom and light on the glass.
    Tube,
}

impl ScreenEffect {
    pub fn mode(self) -> f32 {
        self as u8 as f32
    }

    pub fn lcd_for(panel: (u32, u32)) -> ScreenEffect {
        let (w, h) = panel;
        match w > 0 && w * 2 == h * 3 {
            true => ScreenEffect::Lcd3x,
            false => ScreenEffect::LcdGrid,
        }
    }
}

pub fn lcd3x_mask() -> [[[f32; 3]; 3]; 3] {
    let mut mask = [[[0.0f32; 3]; 3]; 3];
    for (oy, row) in mask.iter_mut().enumerate() {
        for (ox, cell) in row.iter_mut().enumerate() {
            *cell = lcd3x_factors((ox as f32 + 0.5) / 3.0, (oy as f32 + 0.5) / 3.0);
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::ScreenEffect;

    #[test]
    fn each_effect_has_the_mode_the_game_shader_branches_on() {
        // GAME_FRAG picks its branch from these numbers, highest first.
        assert_eq!(ScreenEffect::Crt.mode(), 7.0);
        assert_eq!(ScreenEffect::Transparent.mode(), 8.0);
        assert_eq!(ScreenEffect::Glass.mode(), 9.0);
        assert_eq!(ScreenEffect::Circuit.mode(), 10.0);
        assert_eq!(ScreenEffect::Tube.mode(), 11.0);
        assert!(crate::shaders::GAME_FRAG.contains("u_mode > 7.5"));
        assert!(crate::shaders::GAME_FRAG.contains("u_mode > 8.5"));
        assert!(crate::shaders::GAME_FRAG.contains("u_mode > 9.5"));
        assert!(crate::shaders::GAME_FRAG.contains("u_mode > 10.5"));
    }
}
