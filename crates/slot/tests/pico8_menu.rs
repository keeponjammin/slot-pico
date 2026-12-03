use slot::pico8_menu::{
    effect_of, frame_rgba, hidden, next_shader, place_on, shader_value, still_of, still_source,
    Menu, Step, ROWS, SHADERS,
};
use slot_input::{Action, Btn, Context, Gestures, RawEvent, MENU_HOLD_MS};
use slot_ui::QuickRow;

fn press(g: &mut Gestures, m: &mut Menu, btn: Btn, at: u64, held: u64) -> Vec<Step> {
    let mut steps = Vec::new();
    for action in g.feed(RawEvent::Down(btn), at) {
        steps.push(m.act(action));
    }
    for action in g.tick(at + held) {
        steps.push(m.act(action));
    }
    for action in g.feed(RawEvent::Up(btn), at + held) {
        steps.push(m.act(action));
    }
    steps.retain(|s| *s != Step::Nothing);
    steps
}

#[test]
fn pico8_gets_slots_pages_with_only_the_screens_shader_in_them() {
    let hidden = hidden();
    assert_eq!(
        QuickRow::Resume.shown(&hidden),
        [QuickRow::Resume, QuickRow::Settings, QuickRow::ExitGame]
    );
    assert_eq!(QuickRow::PlayScreen.shown(&hidden), [QuickRow::PlayScreen]);
    assert_eq!(QuickRow::Shader.shown(&hidden), [QuickRow::Shader]);
    let shown: Vec<_> = [QuickRow::Resume, QuickRow::PlayScreen, QuickRow::Shader]
        .iter()
        .flat_map(|r| r.shown(&hidden))
        .collect();
    assert_eq!(ROWS.to_vec(), shown);
}

/// Opens the menu and walks to the shader in the Screen panel: Settings,
/// then Screen.
fn to_the_shader(g: &mut Gestures, m: &mut Menu) {
    press(g, m, Btn::Menu, 0, 100);
    g.set_context(Context::Menu);
    assert_eq!(press(g, m, Btn::Down, 1000, 80), [Step::Moved]);
    assert_eq!(m.row(), Some(QuickRow::Settings));
    assert_eq!(press(g, m, Btn::A, 1500, 80), [Step::Moved]);
    assert_eq!(m.row(), Some(QuickRow::PlayScreen));
    assert_eq!(press(g, m, Btn::A, 2000, 80), [Step::Moved]);
    assert_eq!(m.row(), Some(QuickRow::Shader));
}

#[test]
fn a_menu_tap_opens_on_resume_and_b_carries_on() {
    let (mut g, mut m) = (Gestures::new(), Menu::default());
    assert_eq!(press(&mut g, &mut m, Btn::Menu, 0, 100), [Step::Open]);
    assert_eq!(m.row(), Some(QuickRow::Resume));
    g.set_context(Context::Menu);
    assert_eq!(press(&mut g, &mut m, Btn::B, 1000, 80), [Step::Resume]);
    assert!(!m.is_open());
}

#[test]
fn exit_game_is_two_down_and_a_leaves() {
    let (mut g, mut m) = (Gestures::new(), Menu::default());
    press(&mut g, &mut m, Btn::Menu, 0, 100);
    g.set_context(Context::Menu);
    assert_eq!(press(&mut g, &mut m, Btn::Down, 1000, 80), [Step::Moved]);
    assert_eq!(press(&mut g, &mut m, Btn::Down, 1500, 80), [Step::Moved]);
    assert_eq!(m.row(), Some(QuickRow::ExitGame));
    assert_eq!(press(&mut g, &mut m, Btn::A, 2000, 80), [Step::Quit]);
}

#[test]
fn the_shader_steps_left_and_right_and_the_menu_stays_open() {
    let (mut g, mut m) = (Gestures::new(), Menu::default());
    to_the_shader(&mut g, &mut m);
    assert_eq!(
        press(&mut g, &mut m, Btn::Right, 3000, 80),
        [Step::Shader(true)]
    );
    assert_eq!(
        press(&mut g, &mut m, Btn::Left, 4000, 80),
        [Step::Shader(false)]
    );
    assert!(press(&mut g, &mut m, Btn::A, 5000, 80).is_empty());
    assert!(m.is_open(), "changing the shader closed the menu");
}

#[test]
fn b_goes_back_a_page_at_a_time_and_resumes_from_the_top() {
    let (mut g, mut m) = (Gestures::new(), Menu::default());
    to_the_shader(&mut g, &mut m);
    assert_eq!(press(&mut g, &mut m, Btn::B, 3000, 80), [Step::Moved]);
    assert_eq!(m.row(), Some(QuickRow::PlayScreen));
    assert_eq!(press(&mut g, &mut m, Btn::B, 4000, 80), [Step::Moved]);
    assert_eq!(m.row(), Some(QuickRow::Settings));
    assert_eq!(press(&mut g, &mut m, Btn::B, 5000, 80), [Step::Resume]);
    assert!(!m.is_open());
}

#[test]
fn a_menu_tap_resumes_from_any_page() {
    let (mut g, mut m) = (Gestures::new(), Menu::default());
    to_the_shader(&mut g, &mut m);
    assert_eq!(press(&mut g, &mut m, Btn::Menu, 3000, 100), [Step::Resume]);
    assert!(!m.is_open());
}

#[test]
fn the_owners_pico8_steps_through_the_shaders_fake08_has() {
    use slot_store::Shader;
    use slot_ui::QuickValue;
    let mut s = Shader::Off;
    let mut seen = Vec::new();
    for _ in 0..Shader::PICO8.len() {
        s = next_shader(s, true);
        seen.push(s);
    }
    assert_eq!(
        seen,
        [
            Shader::Grid,
            Shader::Shimmerless,
            Shader::Crt,
            Shader::Glass,
            Shader::Circuit,
            Shader::Tube,
            Shader::Off
        ]
    );
    assert_eq!(next_shader(Shader::Off, false), Shader::Tube);
    assert_eq!(next_shader(Shader::Grid, false), Shader::Off);
    for (s, v) in [
        (Shader::Off, QuickValue::Off),
        (Shader::Grid, QuickValue::Grid),
        (Shader::Shimmerless, QuickValue::Shimmerless),
        (Shader::Crt, QuickValue::Crt),
        (Shader::Glass, QuickValue::Glass),
        (Shader::Circuit, QuickValue::Circuit),
        (Shader::Tube, QuickValue::Tube),
    ] {
        assert_eq!(shader_value(s), v);
    }
}

#[test]
fn a_on_resume_and_a_second_menu_tap_both_carry_on() {
    let (mut g, mut m) = (Gestures::new(), Menu::default());
    press(&mut g, &mut m, Btn::Menu, 0, 100);
    g.set_context(Context::Menu);
    assert_eq!(press(&mut g, &mut m, Btn::A, 1000, 80), [Step::Resume]);
    g.set_context(Context::Game);
    press(&mut g, &mut m, Btn::Menu, 2000, 100);
    g.set_context(Context::Menu);
    assert_eq!(press(&mut g, &mut m, Btn::Menu, 3000, 100), [Step::Resume]);
}

#[test]
fn holding_menu_goes_back_to_the_shelf_from_the_game_or_the_menu() {
    let (mut g, mut m) = (Gestures::new(), Menu::default());
    assert_eq!(
        press(&mut g, &mut m, Btn::Menu, 0, MENU_HOLD_MS + 10),
        [Step::Quit]
    );
    press(&mut g, &mut m, Btn::Menu, 5000, 100);
    assert!(m.is_open());
    g.set_context(Context::Menu);
    assert_eq!(
        press(&mut g, &mut m, Btn::Menu, 6000, MENU_HOLD_MS + 10),
        [Step::Quit]
    );
    assert!(!m.is_open());
}

#[test]
fn buttons_do_nothing_while_the_game_runs() {
    let mut m = Menu::default();
    for btn in [Btn::A, Btn::B, Btn::Up, Btn::Down] {
        assert_eq!(m.act(Action::GbaDown(btn)), Step::Nothing);
    }
    assert!(!m.is_open());
}

#[test]
fn the_frame_is_read_from_the_panned_buffer_as_rgba() {
    let (w, h, stride) = (2u32, 2u32, 12usize);
    let mut fb = vec![0u8; stride * 4];
    for y in 0..4 {
        for x in 0..2 {
            let o = y * stride + x * 4;
            fb[o..o + 4].copy_from_slice(&[10 * y as u8 + x as u8, 1, 200, 0]);
        }
    }
    let rgba = frame_rgba(&fb, stride, 2, w, h).unwrap();
    assert_eq!(
        rgba,
        [
            200, 1, 20, 255, 200, 1, 21, 255, //
            200, 1, 30, 255, 200, 1, 31, 255,
        ]
    );
    assert_eq!(frame_rgba(&fb, stride, 3, w, h), None);
    assert_eq!(frame_rgba(&fb, 4, 0, w, h), None);
}

#[test]
fn a_frame_goes_back_into_fb0_as_it_came_out() {
    let rgba = [10u8, 20, 30, 255, 200, 100, 0, 255];
    let xrgb = slot::pico8_menu::to_xrgb(&rgba);
    assert_eq!(xrgb, [30, 20, 10, 255, 0, 100, 200, 255]);
    assert_eq!(frame_rgba(&xrgb, 8, 0, 2, 1).unwrap(), rgba);
}

#[test]
fn the_shims_tint_comes_off_within_a_level() {
    let gain = slot_gfx::blue_light_gain(slot_store::BLUE_LIGHT_MAX);
    let factor = gain.map(|g| (g * 255.0).round() as u32);
    for c in [0u8, 1, 37, 128, 200, 255] {
        let tinted: Vec<u8> = (0..3)
            .map(|i| ((u32::from(c) * factor[i] + 127) / 255) as u8)
            .chain([255])
            .collect();
        let back = slot::pico8_menu::untint(&tinted, gain);
        for (i, channel) in back.iter().take(3).enumerate() {
            assert!(
                (i32::from(*channel) - i32::from(c)).abs() <= 2,
                "channel {i}: {c} came back as {channel}"
            );
        }
    }
    assert_eq!(
        slot::pico8_menu::untint(&[9, 9, 9, 255], [1.0; 3]),
        [9, 9, 9, 255]
    );
}

#[test]
fn the_menu_draws_into_the_buffer_not_on_screen() {
    use slot::pico8_menu::other_buffer;
    // The RG34XXSP's fb0: two 480-row buffers, one over the other.
    assert_eq!(other_buffer(0, 480, 960), Some(480));
    assert_eq!(other_buffer(480, 480, 960), Some(0));
    assert_eq!(
        other_buffer(0, 480, 480),
        None,
        "with one buffer the menu has nowhere else to draw"
    );
    assert_eq!(other_buffer(0, 0, 960), None);
}

#[test]
fn the_untinted_frame_is_the_frame_untinted() {
    let (w, h, stride) = (3u32, 2u32, 16usize);
    let fb: Vec<u8> = (0..stride * 4).map(|i| (i * 37 % 256) as u8).collect();
    for gain in [[1.0, 1.0, 1.0], [1.0, 0.88, 0.75], [0.5, 0.0, 0.3]] {
        let slow = frame_rgba(&fb, stride, 1, w, h).map(|f| slot::pico8_menu::untint(&f, gain));
        assert_eq!(
            slot::pico8_menu::frame_rgba_untinted(&fb, stride, 1, w, h, gain),
            slow,
            "gain {gain:?}"
        );
    }
    assert_eq!(
        slot::pico8_menu::frame_rgba_untinted(&fb, stride, 3, w, h, [1.0; 3]),
        None
    );
}

#[test]
fn each_of_pico8s_shaders_has_the_compositors_look() {
    use slot_gfx::ScreenEffect;
    use slot_store::Shader;
    let looks: Vec<_> = SHADERS.iter().map(|s| effect_of(*s)).collect();
    for (shader, effect) in SHADERS.iter().zip(&looks) {
        let want = match shader {
            Shader::Off => ScreenEffect::None,
            Shader::Crt => ScreenEffect::Crt,
            Shader::Grid => ScreenEffect::Grid,
            Shader::Shimmerless => ScreenEffect::Shimmerless,
            Shader::Glass => ScreenEffect::Glass,
            Shader::Circuit => ScreenEffect::Circuit,
            Shader::Tube => ScreenEffect::Tube,
            other => panic!("{other:?} is not one of PICO-8's"),
        };
        assert_eq!(*effect, want, "{shader:?}");
    }
}

#[test]
fn pico8s_screen_sits_in_the_middle_of_a_still_as_fake08s_does() {
    let (w, h) = (slot_gfx::SRC_W as usize, slot_gfx::SRC_H as usize);
    let mut screen = vec![0u8; 128 * 128 * 4];
    screen[..4].copy_from_slice(&[1, 2, 3, 255]);
    let last = screen.len() - 4;
    screen[last..].copy_from_slice(&[4, 5, 6, 255]);
    let still = still_of(&screen).unwrap();
    assert_eq!(still.len(), w * h * 4);
    let [x, y, sw, sh] = still_source();
    let (x0, y0) = (
        (x * w as f32).round() as usize,
        (y * h as f32).round() as usize,
    );
    assert_eq!(
        ((sw * w as f32).round(), (sh * h as f32).round()),
        (128.0, 128.0)
    );
    assert_eq!((x0, y0), ((w - 128) / 2, (h - 128) / 2));
    let at = |px: usize, py: usize| &still[(py * w + px) * 4..][..4];
    assert_eq!(at(x0, y0), [1, 2, 3, 255]);
    assert_eq!(at(x0 + 127, y0 + 127), [4, 5, 6, 255]);
    assert_eq!(at(0, 0), [0, 0, 0, 255], "black around it");
    assert_eq!(still_of(&screen[4..]), None);
}

#[test]
fn pico8s_screen_is_drawn_again_only_where_it_is_on_the_panel() {
    let panel = (640, 480);
    assert_eq!(
        place_on([80, 0, 480, 480], panel),
        Some([80.0, 0.0, 480.0, 480.0])
    );
    assert_eq!(
        place_on([-10, -10, 700, 500], panel),
        Some([-10.0, -10.0, 700.0, 500.0])
    );
    assert_eq!(place_on([640, 0, 480, 480], panel), None);
    assert_eq!(place_on([0, 0, 0, 480], panel), None);
    assert_eq!(place_on([-480, 0, 480, 480], panel), None);
}

#[test]
fn a_place_the_shim_never_meant_is_not_on_the_panel() {
    let panel = (640, 480);
    assert_eq!(place_on([10, 0, i32::MAX, 480], panel), None);
    assert_eq!(place_on([0, 10, 480, i32::MAX], panel), None);
    assert_eq!(place_on([i32::MIN, 0, i32::MAX, 480], panel), None);
    assert_eq!(place_on([i32::MIN, i32::MIN, i32::MIN, i32::MIN], panel), None);
    assert_eq!(
        place_on([0, 0, 10, 10], (u32::MAX, u32::MAX)),
        Some([0.0, 0.0, 10.0, 10.0])
    );
}
