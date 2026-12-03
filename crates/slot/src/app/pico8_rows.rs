//! PICO-8's rows in the quick menus: its screen page, shader, scale and default core, and the
//! rows a PICO-8 cart has no use for.

use super::*;

impl App {
    /// The shelf's settings rows only PICO-8 has: hidden without PICO-8 carts on the card,
    /// so slot's settings stay as they are without PICO-8.
    pub(super) fn hide_pico8_rows(&self, hidden: &mut Vec<QuickRow>) {
        if !self.carts().any(|c| c.platform == Platform::Pico8) {
            hidden.extend([QuickRow::ScreenPico8, QuickRow::Pico8Core]);
        }
        if self.scale_choices(Platform::Pico8).len() < 2 {
            hidden.push(QuickRow::Pico8Scale);
        }
    }

    /// The in-game rows a PICO-8 cart has no use for.
    pub(super) fn hide_pico8_rows_in_game(&self, hidden: &mut Vec<QuickRow>) {
        // The default PICO-8 core is for carts yet to go in, so it waits for the shelf's settings.
        hidden.insert(0, QuickRow::Pico8Core);
        if self.playing_platform() == Platform::Pico8 {
            hidden.extend([
                QuickRow::Bezel,
                QuickRow::Overlay,
                QuickRow::Rewind,
                QuickRow::ColourCorrection,
                QuickRow::Blending,
                QuickRow::GameSelect,
            ]);
        }
    }

    /// Whether `row` stands for the playing system's own version of it, and that system has
    /// none, like PICO-8 and colour correction: it has no value then.
    pub(super) fn no_own_row(&self, row: QuickRow) -> bool {
        matches!(
            row,
            QuickRow::Shader
                | QuickRow::ColourCorrection
                | QuickRow::PlayBrightness
                | QuickRow::PlayBlueLight
                | QuickRow::PlaySaturation
                | QuickRow::PlayContrast
                | QuickRow::Scale
        ) && self.playing_row(row) == row
    }

    /// The values of the rows only PICO-8 has.
    pub(super) fn pico8_quick_value(&self, row: QuickRow) -> Option<QuickValue> {
        match row {
            QuickRow::Pico8Shader => Some(shader_value(self.state.pico8.shader)),
            QuickRow::Pico8Scale => Some(scale_value(self.resolved_scale(Platform::Pico8))),
            QuickRow::Pico8Core => Some(match self.state.pico8.core {
                Core::Pico8 => QuickValue::Pico8,
                _ => QuickValue::Fake08,
            }),
            _ => None,
        }
    }

    /// Changes one of the settings only PICO-8 has, saying whether `row` was one.
    pub(super) fn change_pico8_setting(&mut self, row: QuickRow, right: bool) -> bool {
        match row {
            QuickRow::Pico8Scale => {
                self.cycle_scale(Platform::Pico8, right);
            }
            QuickRow::Pico8Core => {
                let to = match self.state.pico8.core {
                    Core::Pico8 => Core::Fake08,
                    _ => Core::Pico8,
                };
                // The owner's own PICO-8 can only be the default while it is on the card.
                let owned = self.root.as_deref().is_some_and(crate::pico8::installed);
                if to == Core::Pico8 && !owned {
                    self.refuse();
                    return true;
                }
                self.state.pico8.core = to;
            }
            QuickRow::Pico8Shader => {
                let s = &mut self.state;
                let to = s.pico8.shader.step(&Shader::PICO8, right);
                if to == s.pico8.shader {
                    return true;
                }
                s.pico8.shader = to;
            }
            _ => return false,
        }
        self.persist();
        true
    }
}
