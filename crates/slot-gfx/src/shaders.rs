use crate::surface::GfxError;

const VERT_PREAMBLE: &str = "#version 330 core\n#define attribute in\n#define varying out\n";

const FRAG_PREAMBLE: &str = "#version 330 core\n#define varying in\n\
                             #define texture2D texture\nout vec4 FRAG_COLOR;\n";

const VERT_PREAMBLE_ES: &str = "";
const FRAG_PREAMBLE_ES: &str = "#define FRAG_COLOR gl_FragColor\n";

pub fn program(vert: &str, frag: &str) -> Result<gl::types::GLuint, GfxError> {
    let (vp, fp) = match crate::gl::es() {
        true => (VERT_PREAMBLE_ES, FRAG_PREAMBLE_ES),
        false => (VERT_PREAMBLE, FRAG_PREAMBLE),
    };
    crate::gl::program(&format!("{vp}{vert}"), &format!("{fp}{frag}"))
}

pub const RECT_VERT: &str = r#"
attribute vec2 a_pos;
uniform vec4 u_rect;
uniform vec2 u_target;
varying vec2 v_uv;
void main() {
    v_uv = a_pos;
    vec2 p = (u_rect.xy + a_pos * u_rect.zw) / u_target;
    gl_Position = vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}
"#;

pub const SPRITE_VERT: &str = r#"
attribute vec2 a_pos;
uniform vec4 u_rect;
uniform vec2 u_target;
uniform vec2 u_turn;
uniform vec4 u_src;
uniform float u_quad;
uniform vec4 u_c01;
uniform vec4 u_c23;
varying vec2 v_uv;
void main() {
    v_uv = u_src.xy + a_pos * u_src.zw;
    vec2 mid = u_rect.zw * 0.5;
    vec2 local = a_pos * u_rect.zw - mid;
    vec2 turned = vec2(u_turn.x * local.x - u_turn.y * local.y,
                       u_turn.y * local.x + u_turn.x * local.y);
    vec2 flat_p = u_rect.xy + a_pos * u_rect.zw + (turned - local);
    vec2 top = mix(u_c01.xy, u_c01.zw, a_pos.x);
    vec2 bottom = mix(u_c23.zw, u_c23.xy, a_pos.x);
    vec2 quad_p = mix(top, bottom, a_pos.y);
    vec2 p = mix(flat_p, quad_p, u_quad) / u_target;
    gl_Position = vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}
"#;

pub const GAME_FRAG: &str = r#"
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D u_game;
uniform sampler2D u_paper;
uniform sampler2D u_glow;
uniform sampler2D u_trail;
uniform sampler2D u_mask;
uniform vec2 u_src;
uniform vec4 u_uv;
uniform float u_bright;
uniform float u_mode;
uniform float u_paper_size;
uniform vec2 u_origin;
uniform vec4 u_rect;
uniform vec2 u_fbo;
uniform vec4 u_pic;
varying vec2 v_uv;
const vec3 offsets = vec3(3.141592654) * vec3(1.0 / 2.0, 1.0 / 2.0 - 2.0 / 3.0, 1.0 / 2.0 - 4.0 / 3.0);
const vec3 luma_coeff = vec3(0.2126, 0.7152, 0.0722);
vec2 grid_band(vec2 x) {
    return floor(x) / 3.0 + min(fract(x), vec2(1.0 / 3.0));
}
float dot_weight(vec2 f, vec2 o, float bloom) {
    return exp(-4.0 * length(f - (o + vec2(0.5))) * bloom);
}
const vec3 lcd_centres = vec3(1.0 / 6.0, 0.5, 5.0 / 6.0);
const float lcd_stripe = 0.9;
const float lcd_gap_y = 0.35;
vec3 lcd_ramp(vec3 x) {
    vec3 u = fract(x + 0.5) - 0.5;
    return u - 2.0 * u * abs(u);
}
const float crt_gamma = 0.85;
const float crt_saturation = 1.25;
const float crt_bright = 1.04;
const float crt_scan_depth = 0.30;
const float crt_scan_width = 0.13;
const float crt_vignette = 0.07;
float crt_scan(float y, float foot) {
    float centre = 1.0 - 0.5 * min(foot, 0.34);
    float d = abs(fract(y) - centre);
    d = min(d, 1.0 - d);
    return 1.0 - crt_scan_depth * exp(-(d * d) / (crt_scan_width * crt_scan_width));
}
// Transparent (from slotPlus): an unlit Game Boy screen. Light pixels let the screen's
// backing show through, and the dark pixels above it cast soft shadows onto it.
const vec3 clear_backing = vec3(0.60, 0.62, 0.50);
const float clear_see = 0.5;
const float clear_shadow_px = 2.0;
const float clear_blur_px = 1.0;
const float clear_shadow = 0.4;
float darkness_at(vec2 at) {
    vec2 lo = u_pic.xy;
    vec2 hi = u_pic.zw - 0.5 / u_src;
    return 1.0 - dot(texture2D(u_game, clamp(at, lo, hi)).rgb, luma_coeff);
}
// Glass, PICO-8's take on Transparent: its black is clear glass over a dark, grainy board,
// dark colours are partly see-through, and every lit pixel floats above the board and casts
// a soft shadow down and to the right onto it, half a PICO-8 pixel away. A thin gap between
// the pixels shows the board too. cores/pico8-sdl/sdl_init.c draws the same for the owner's
// PICO-8.
const vec3 glass_board = vec3(0.13, 0.125, 0.145);
const float glass_shadow_at = 0.5;
const float glass_blur = 0.35;
const float glass_shadow = 0.8;
const float glass_gap = 0.15;
float glass_solid(vec3 c) {
    float l = dot(c, luma_coeff);
    return smoothstep(0.0, 0.04, l) * (0.7 + 0.3 * smoothstep(0.1, 0.45, l));
}
float glass_solid_at(vec2 p) {
    vec2 lo = u_pic.xy * u_src;
    vec2 hi = u_pic.zw * u_src - 1.0;
    return glass_solid(texture2D(u_game, (clamp(floor(p), lo, hi) + 0.5) / u_src).rgb);
}
// Circuit, after the screen filter of Short Circuit by l'indecis (used with permission): a thin
// soft line between the rows, a reddish halo around everything bright, a short afterglow,
// punchy colours and a faint glare at the top left of the glass. cores/pico8-sdl/sdl_init.c
// draws the same for the owner's PICO-8.
const float circuit_scan = 0.25;
const float circuit_thin = 6.0;
const float circuit_threshold = 0.09;
const float circuit_radius = 1.3;
const float circuit_bloom = 0.28;
// Red phosphor spreads further than green and blue: the halo is warmer than what makes it.
const vec3 circuit_halo = vec3(1.0, 0.704, 0.593);
const float circuit_trail = 1.0;
const float circuit_bright = 0.94;
const float circuit_contrast = 1.11;
const float circuit_saturation = 1.35;
const float circuit_gamma = 1.32;
const float circuit_glare = 0.05;
// How dark the line between two rows is at `y` rows: darkest where the rows meet.
float circuit_line(float y) {
    return pow(0.5 + 0.5 * cos(y * 6.283185307), circuit_thin);
}
vec3 circuit_bright_at(vec2 at) {
    vec2 lo = u_pic.xy;
    vec2 hi = u_pic.zw - 0.5 / u_src;
    return max(texture2D(u_game, clamp(at, lo, hi)).rgb - circuit_threshold, 0.0);
}
// Tube, after the CRT of Super Win the Game: CRTSim by J. Kyle Pittman, CC0. The game texture
// here is CRTSim's composite (tube.rs), and u_glow its bloom. The tube is a sphere of
// `tube_radius` (the picture's half height is 1), seen from CRTSim's camera, its corners rounded
// and its rim dimmed as CRTSim's screen mesh, all of it much flatter than CRTSim's own; the
// picture keeps all of PICO-8's pixels. cores/pico8-sdl/sdl_init.c draws the same for the
// owner's PICO-8.
const float tube_radius = 16.0;
const float tube_view = 7.595754;
const float tube_barrel = -0.015;
const float tube_fit = 1.003764;
const float tube_corner = 0.04;
const float tube_rim = 40.0;
const float tube_dimming = 0.5;
const float tube_satur = 1.35;
const float tube_mask = 0.45;
const vec3 tube_light = vec3(-10.0, -5.0, 10.0);
const float tube_margin = 1.5;
const float tube_bloom = 0.25;
// How far the tube bulges towards the camera at `q`.
float tube_depth(vec2 q) {
    return tube_radius - sqrt(tube_radius * tube_radius - dot(q, q));
}
void main() {
    vec2 uv = u_uv.xy + v_uv * u_uv.zw;
    vec2 f = fract(uv * u_src);
    vec3 c = texture2D(u_game, uv).rgb;
    bool inside = all(greaterThanEqual(uv, u_pic.xy)) && all(lessThan(uv, u_pic.zw));
    if (!inside) {
    } else if (u_mode > 10.5) {
        vec2 size = u_pic.zw - u_pic.xy;
        // Where the camera looks through the picture, then where it meets the bulging glass.
        vec2 q = 1.0 - 2.0 * (uv - u_pic.xy) / size;
        vec2 p = q * (1.0 + tube_depth(q) / tube_view);
        p = q * (1.0 + tube_depth(p) / tube_view);
        vec2 s = 0.5 - 0.5 * p;
        vec2 d = abs(s - 0.5) - (0.5 - tube_corner);
        float sd = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - tube_corner;
        // The glass's edge, smoothed over one screen pixel.
        float px = u_uv.z / (size.x * u_rect.z * u_fbo.x);
        float glass = 1.0 - smoothstep(-px, px, sd);
        vec3 pos = vec3(tube_depth(p), p);
        vec3 n = normalize(vec3(pos.x - tube_radius, p));
        vec3 cam = normalize(vec3(-tube_view, 0.0, 0.0) - pos);
        vec3 l = normalize(tube_light - pos);
        vec3 lit = vec3(0.175, 0.15, 0.2) * clamp(dot(n, l), 0.0, 1.0) * 0.5;
        lit += vec3(0.25) * pow(clamp(dot(n, normalize(l + cam)), 0.0, 1.0), 50.0) * 0.35;
        float fres = 1.0 - dot(cam, n);
        lit += vec3(0.45, 0.4, 0.5) * fres * fres;
        // The shadow mask lies on the glass; the picture behind it bends a little.
        vec3 m = texture2D(u_mask, s * size * u_src * vec2(0.5, 1.0)).rgb + tube_mask;
        vec2 o = (s - 0.5) * tube_fit;
        o = o + o * (tube_barrel * dot(o, o)) + 0.5;
        bool shown = all(greaterThanEqual(o, vec2(0.0))) && all(lessThanEqual(o, vec2(1.0)));
        // Held to the picture's own pixels, as the owner's PICO-8's texture is.
        vec2 at = clamp(u_pic.xy + o * size, u_pic.xy + 0.5 / u_src, u_pic.zw - 0.5 / u_src);
        vec3 e = shown ? texture2D(u_game, at).rgb * m : vec3(0.0);
        e = mix(vec3(dot(e, vec3(0.299, 0.587, 0.114))), e, tube_satur);
        vec3 k = (lit + e) * mix(1.0, 1.0 - 0.5 * exp(tube_rim * sd), tube_dimming);
        // CRTSim's bloom raises its brightness to the power 2, keeping its colour.
        vec3 b = texture2D(u_glow, (o - 0.5) / tube_margin + 0.5).rgb;
        k += b * dot(b, vec3(0.299, 0.587, 0.114)) * tube_bloom;
        c = clamp(k, 0.0, 1.0) * glass;
    } else if (u_mode > 9.5) {
        // The line, averaged over the screen pixel, `foot` rows tall, so it neither flickers
        // nor vanishes when PICO-8 is scaled by a small or an uneven number.
        float foot = u_uv.w * u_src.y / (u_rect.w * u_fbo.y);
        float y = uv.y * u_src.y;
        float q = foot * 0.25;
        float line = 0.25 * (circuit_line(y - 1.5 * q) + circuit_line(y - 0.5 * q)
                   + circuit_line(y + 0.5 * q) + circuit_line(y + 1.5 * q));
        vec3 k = c * (1.0 - circuit_scan * line);
        // The halo: what is bright, read at 16 points spread over a disc (golden angle).
        vec3 halo = vec3(0.0);
        for (int i = 0; i < 16; i++) {
            float fi = float(i) + 0.5;
            float a = fi * 2.39996;
            float r = sqrt(fi / 16.0) * circuit_radius;
            halo += circuit_bright_at(uv + vec2(cos(a), -sin(a)) * r / u_src);
        }
        k += halo * (circuit_bloom / 16.0) * circuit_halo;
        // The afterglow: what the last frames left above this one.
        k += max(texture2D(u_trail, uv).rgb - c, 0.0) * circuit_trail;
        k *= circuit_bright;
        k = (k - 0.5) * circuit_contrast + 0.5;
        k = mix(vec3(dot(k, vec3(0.299, 0.587, 0.114))), k, circuit_saturation);
        k = pow(max(k, 0.0), vec3(1.0 / circuit_gamma));
        vec2 e = (uv - u_pic.xy) / (u_pic.zw - u_pic.xy) * 2.0 - 1.0;
        float glare = smoothstep(0.9, 0.0, length(e - vec2(-0.6, -0.6)));
        k += circuit_glare * glare * glare;
        c = clamp(k, 0.0, 1.0);
    } else if (u_mode > 8.5) {
        float grain = texture2D(u_paper, (floor(gl_FragCoord.xy - u_origin) + 0.5) / u_paper_size).r;
        vec3 board = glass_board * (0.85 + 0.3 * grain);
        vec2 s = uv * u_src - glass_shadow_at;
        float shade = glass_solid_at(s)
            + glass_solid_at(s + vec2(glass_blur, 0.0)) + glass_solid_at(s - vec2(glass_blur, 0.0))
            + glass_solid_at(s + vec2(0.0, glass_blur)) + glass_solid_at(s - vec2(0.0, glass_blur));
        board *= 1.0 - glass_shadow * shade / 5.0;
        vec2 hp = 0.5 * u_uv.zw * u_src / (u_rect.zw * u_fbo);
        vec2 edge = (grid_band(f + hp) - grid_band(f - hp)) / (2.0 * hp);
        c = mix(board, c, glass_solid(c) * (1.0 - glass_gap * max(edge.x, edge.y)));
    } else if (u_mode > 7.5) {
        vec2 angle = f * 6.283185307;
        float yfactor = (16.0 + sin(angle.y)) / 17.0;
        vec3 xfactors = (4.0 + sin(angle.x + offsets)) / 5.0;
        vec3 lcd = c * yfactor * xfactors;
        float grain = texture2D(u_paper, (floor(gl_FragCoord.xy - u_origin) + 0.5) / u_paper_size).r;
        vec3 backing = clear_backing * (0.9 + 0.2 * grain);
        vec2 px = u_uv.zw / u_rect.zw;
        vec2 at = uv - clear_shadow_px * px;
        vec2 b = clear_blur_px * px;
        float dark = darkness_at(at)
            + darkness_at(at + vec2(b.x, 0.0)) + darkness_at(at - vec2(b.x, 0.0))
            + darkness_at(at + vec2(0.0, b.y)) + darkness_at(at - vec2(0.0, b.y));
        backing *= 1.0 - clear_shadow * dark / 5.0;
        c = mix(lcd, backing, clear_see * dot(c, luma_coeff));
    } else if (u_mode > 6.5) {
        // The CRT look, as cores/pico8-sdl/sdl_init.c draws it for the owner's PICO-8: livelier
        // colours, a soft dark line at the foot of every game row (averaged over the screen
        // pixel, `foot` rows tall), the glow laid over it, and a faint vignette.
        float foot = u_uv.w * u_src.y / (u_rect.w * u_fbo.y);
        float y = uv.y * u_src.y;
        mediump vec3 k = pow(c, vec3(crt_gamma));
        mediump float l = dot(k, vec3(0.299, 0.587, 0.114));
        k = clamp(mix(vec3(l), k, crt_saturation) * crt_bright, 0.0, 1.0);
        float q = foot * 0.25;
        mediump float s = 0.25 * (crt_scan(y - 1.5 * q, foot) + crt_scan(y - 0.5 * q, foot)
                        + crt_scan(y + 0.5 * q, foot) + crt_scan(y + 1.5 * q, foot));
        // The glow goes over the scanlines: where the game is bright it fills them in, as a
        // CRT's beam widens on bright rows.
        k = clamp(k * s + texture2D(u_glow, uv).rgb, 0.0, 1.0);
        vec2 e = (uv - u_pic.xy) / (u_pic.zw - u_pic.xy) * 2.0 - 1.0;
        k *= 1.0 - crt_vignette * dot(e, e);
        c = clamp(k, 0.0, 1.0);
    } else if (u_mode > 5.5) {
        vec2 hp = 0.5 * u_uv.zw * u_src / (u_rect.zw * u_fbo);
        vec2 p = uv * u_src;
        vec2 b = floor(p + hp);
        vec2 l0 = min(p - hp, b) - b + 1.0;
        vec2 r0 = max(p - hp, b) - b;
        vec2 r1 = p + hp - b;
        mediump vec3 gl0 = lcd_ramp(l0.x - lcd_centres);
        mediump vec3 gr0 = lcd_ramp(r0.x - lcd_centres);
        mediump vec3 gr1 = lcd_ramp(r1.x - lcd_centres);
        mediump vec3 gy = lcd_ramp(vec3(l0.y, r0.y, r1.y) - 0.5);
        mediump vec3 wl = vec3(1.0 - l0.x) + lcd_stripe * (lcd_ramp(-lcd_centres) - gl0);
        mediump vec3 wr = vec3(r1.x - r0.x) + lcd_stripe * (gr1 - gr0);
        mediump float wt = (1.0 - l0.y) - lcd_gap_y * gy.x;
        mediump float wb = (r1.y - r0.y) + lcd_gap_y * (gy.z - gy.y);
        vec2 lo = u_pic.xy * u_src + 0.5;
        vec2 hi = u_pic.zw * u_src - 0.5;
        vec2 a0 = clamp(b - 0.5, lo, hi) / u_src;
        vec2 a1 = clamp(b + 0.5, lo, hi) / u_src;
        mediump vec3 c00 = texture2D(u_game, a0).rgb;
        mediump vec3 c10 = texture2D(u_game, vec2(a1.x, a0.y)).rgb;
        mediump vec3 c01 = texture2D(u_game, vec2(a0.x, a1.y)).rgb;
        mediump vec3 c11 = texture2D(u_game, a1).rgb;
        mediump vec3 lit = (c00 * c00 * wl + c10 * c10 * wr) * wt + (c01 * c01 * wl + c11 * c11 * wr) * wb;
        c = sqrt(clamp(lit / (4.0 * hp.x * hp.y), 0.0, 1.0));
    } else if (u_mode > 4.5) {
        vec2 hp = 0.5 * u_uv.zw * u_src / (u_rect.zw * u_fbo);
        vec2 p = uv * u_src;
        vec2 b = floor(p + hp);
        vec2 t = clamp((p + hp - b) / (2.0 * hp), 0.0, 1.0);
        vec2 lo = u_pic.xy * u_src + 0.5;
        vec2 hi = u_pic.zw * u_src - 0.5;
        vec2 a0 = clamp(b - 0.5, lo, hi) / u_src;
        vec2 a1 = clamp(b + 0.5, lo, hi) / u_src;
        vec3 top = mix(texture2D(u_game, a0).rgb, texture2D(u_game, vec2(a1.x, a0.y)).rgb, t.x);
        vec3 bottom = mix(texture2D(u_game, vec2(a0.x, a1.y)).rgb, texture2D(u_game, a1).rgb, t.x);
        c = mix(top, bottom, t.y);
    } else if (u_mode > 3.5) {
        c = pow(c, vec3(1.05));
        vec2 d = abs(f - 0.5);
        float x2 = max(d.x, d.y);
        x2 = x2 * x2;
        float x4 = x2 * x2;
        float w = 48.0 * (x4 - (8.0 / 3.0) * x4 * x2);
        w = w * (w + (1.0 - w) * 0.65) * 0.65;
        float luma = dot(c, luma_coeff);
        w = w * luma;
        c = mix(c, vec3(1.0), w);
        vec3 bg = vec3(texture2D(u_paper, (floor(gl_FragCoord.xy - u_origin) + 0.5) / u_paper_size).r) * c;
        c = mix(c, bg, dot(c, luma_coeff));
    } else if (u_mode > 2.5) {
        float bloom = mix(1.05, 0.95, dot(c, vec3(0.30, 0.59, 0.11)));
        float mid = dot_weight(f, vec2(0.0), bloom);
        float sum = 0.0;
        for (int j = -1; j <= 1; j++) {
            for (int i = -1; i <= 1; i++) {
                sum += dot_weight(f, vec2(float(i), float(j)), bloom);
            }
        }
        c = mix(c, mix(1.2 * c * mid, c * sum, 0.85), 0.85);
    } else if (u_mode > 1.5) {
        vec2 hp = 0.5 * u_uv.zw * u_src / (u_rect.zw * u_fbo);
        vec2 edge = (grid_band(f + hp) - grid_band(f - hp)) / (2.0 * hp);
        c *= 1.0 - 0.75 * max(edge.x, edge.y);
    } else if (u_mode > 0.5) {
        vec2 angle = f * 6.283185307;
        float yfactor = (16.0 + sin(angle.y)) / 17.0;
        vec3 xfactors = (4.0 + sin(angle.x + offsets)) / 5.0;
        c *= yfactor * xfactors;
    }
    FRAG_COLOR = vec4(c * u_bright, 1.0);
}
"#;

/// One direction of a Gaussian of `u_sigma` game pixels, `u_step` being one pixel. Every pixel
/// within reach counts, so a sharp edge blurs smoothly instead of leaving copies of itself a
/// few pixels on. With `u_pairs` 0 it reads eight pixels each way, one by one, which holds
/// whether or not the texture is filtered; with `u_pairs` 1 it reads sixteen, two at a time,
/// between them, which needs a linearly filtered texture. `u_bright` keeps only what glows:
/// nothing of dark colours, all of the brightest. The result is `u_weigh.x` of the blur and
/// `u_weigh.y` of `u_add`.
pub const GLOW_FRAG: &str = r#"
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D u_tex;
uniform sampler2D u_add;
uniform vec2 u_step;
uniform float u_sigma;
uniform float u_pairs;
uniform float u_bright;
uniform vec2 u_weigh;
varying vec2 v_uv;
vec3 at(float k) {
    mediump vec3 c = texture2D(u_tex, v_uv + u_step * k).rgb;
    mediump float m = max(c.r, max(c.g, c.b));
    return c * mix(1.0, smoothstep(0.2, 0.85, m), u_bright);
}
float g(float k) {
    return exp(-k * k / (2.0 * u_sigma * u_sigma));
}
void main() {
    mediump vec3 s = at(0.0);
    float t = 1.0;
    for (int i = 1; i <= 8; i++) {
        float k = float(i);
        float w = g(k);
        float o = k;
        if (u_pairs > 0.5) {
            float k1 = 2.0 * k - 1.0;
            float w1 = g(k1);
            float w2 = g(2.0 * k);
            w = w1 + w2;
            o = (k1 * w1 + 2.0 * k * w2) / max(w, 1e-6);
        }
        s += (at(o) + at(-o)) * w;
        t += 2.0 * w;
    }
    mediump vec3 c = s / t * u_weigh.x;
    if (u_weigh.y > 0.0) {
        c += texture2D(u_add, v_uv).rgb * u_weigh.y;
    }
    FRAG_COLOR = vec4(c, 1.0);
}
"#;

pub const SPRITE_FRAG: &str = r#"
precision mediump float;
uniform sampler2D u_tex;
uniform vec4 u_colour;
varying vec2 v_uv;
void main() {
    FRAG_COLOR = texture2D(u_tex, v_uv) * u_colour;
}
"#;

pub const PAPER_VERT: &str = r#"
attribute vec2 a_pos;
uniform vec4 u_rect;
uniform vec2 u_target;
varying vec2 P;
void main() {
    P = u_rect.xy + a_pos * u_rect.zw;
    vec2 p = P / u_target;
    gl_Position = vec4(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}
"#;

pub const PAPER_FRAG: &str = r#"
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D u_tex;
uniform vec2 pv;
uniform float sc, lift, tear, fold, mode, bow;
varying vec2 P;
const vec2 SZ = vec2(226.0, 425.0);
const vec2 D = vec2(-0.62, -0.78);
const float CUTY = 407.0;
const float TH = 0.42;
const float SQ = 1.5;
const float R = 24.0;
const float PI = 3.14159265;
vec2 local(vec2 s) {
    return (s - pv) / sc + SZ;
}
float alphaAt(vec2 q) {
    if (q.x < 0.0 || q.y < 0.0 || q.x > SZ.x || q.y > SZ.y) return 0.0;
    if (q.x < tear) {
        float saw = abs(fract(q.x / 6.0) - 0.5) * 5.0;
        if (q.y > CUTY - saw) return 0.0;
    }
    return texture2D(u_tex, q / SZ).a;
}
vec4 front(vec2 q) {
    if (alphaAt(q) <= 0.0) return vec4(0.0);
    vec4 t = texture2D(u_tex, q / SZ);
    t.rgb /= t.a;
    return t;
}
bool inside(vec2 q) {
    return alphaAt(q) > 0.5;
}
vec4 sheet(vec2 Q) {
    float d = dot(Q, D) + fold * dot(D, D);
    vec2 B = Q - D * d;
    vec3 backc = vec3(0.885, 0.895, 0.88);
    if (mode > 0.5) {
        if (d < R) {
            float s = d < 0.0 ? PI * R - d * SQ : R * (PI - asin(d / R));
            vec2 q = B + D * s;
            if (inside(q)) {
                float nz = d < 0.0 ? 1.0 : sqrt(max(0.0, 1.0 - d * d / (R * R)));
                float l = mix(0.70, 0.97, nz);
                float ghost = 1.0 - 0.07 * (1.0 - dot(front(q).rgb, vec3(0.333)));
                return vec4(backc * l * ghost, 1.0);
            }
        }
        return vec4(0.0);
    }
    if (d >= 0.0 && d < R) {
        float s = R * asin(d / R);
        vec2 q = B + D * s;
        if (inside(q)) {
            float nz = sqrt(max(0.0, 1.0 - d * d / (R * R)));
            vec4 t = front(q);
            t.rgb *= mix(0.74, 1.0, nz);
            return t;
        }
    }
    if (d < 0.0) {
        vec4 t = front(Q);
        if (t.a > 0.0) {
            t.rgb *= 1.0 - 0.20 * exp(d / (R * 0.9));
            return t;
        }
    }
    return vec4(0.0);
}
float cover(vec2 Q) {
    float d = dot(Q, D) + fold * dot(D, D);
    if (d >= R) return 0.0;
    vec2 B = Q - D * d;
    if (mode > 0.5) {
        float s = d < 0.0 ? PI * R - d * SQ : R * (PI - asin(d / R));
        return inside(B + D * s) ? 1.0 : 0.0;
    }
    if (d >= 0.0) {
        float a = alphaAt(B + D * (R * asin(d / R)));
        return a > 0.5 ? a : 0.0;
    }
    return alphaAt(Q);
}
vec2 unbow(vec2 Q) {
    if (bow <= 0.0) return Q;
    float u = (Q.y - CUTY * 0.5) / (CUTY * 0.5) * (TH / sin(TH));
    float su = u * sin(TH);
    if (abs(su) >= 1.0) return vec2(-1.0);
    float f = asin(su) / TH;
    float w = 1.0 + 0.022 * sqrt(1.0 - su * su);
    return vec2(113.0 + (Q.x - 113.0) / w, CUTY * 0.5 + f * CUTY * 0.5);
}
void main() {
    vec2 Q = unbow(local(P));
    vec4 s = sheet(Q);
    if (bow > 0.0 && s.a > 0.0) {
        float n = clamp((Q.y - CUTY * 0.5) / (CUTY * 0.5) * sin(TH), -1.0, 1.0);
        s.rgb *= 1.0 - (0.13 * max(n, 0.0) + 0.03 * max(-n, 0.0)) + 0.02 * (1.0 - abs(n));
        s.rgb *= 1.0 - 0.10 * pow(abs(n) / sin(TH), 5.0);
    }
    float aa = s.a;
    float sh = 0.0;
    if (aa < 1.0) {
        for (int i = 0; i < 8; i++) {
            float a = float(i) * 0.785;
            vec2 o = vec2(cos(a), sin(a)) * lift * 0.55 + vec2(lift * 0.3, lift * 0.42);
            sh += cover(unbow(local(P - o))) / 8.0;
        }
    }
    float al = aa + (1.0 - aa) * sh * 0.5;
    FRAG_COLOR = vec4(s.rgb * aa, al);
}
"#;

pub const BLIT_VERT: &str = r#"
attribute vec2 a_pos;
uniform vec4 u_uv;
varying vec2 v_uv;
void main() {
    v_uv = u_uv.xy + a_pos * u_uv.zw;
    gl_Position = vec4(a_pos * 2.0 - 1.0, 0.0, 1.0);
}
"#;

pub const TURN_VERT: &str = r#"
attribute vec2 a_pos;
uniform float u_ccw;
varying vec2 v_uv;
void main() {
    vec2 cw = vec2(1.0 - a_pos.y, a_pos.x);
    vec2 ccw = vec2(a_pos.y, 1.0 - a_pos.x);
    v_uv = mix(cw, ccw, u_ccw);
    gl_Position = vec4(a_pos * 2.0 - 1.0, 0.0, 1.0);
}
"#;

pub const BLIT_FRAG: &str = r#"
precision mediump float;
uniform sampler2D u_tex;
uniform vec3 u_gain;
uniform float u_saturation;
uniform float u_contrast;
varying vec2 v_uv;
void main() {
    vec3 c = texture2D(u_tex, v_uv).rgb;
    c = mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, 1.0 + u_saturation);
    c = (c - 0.5) * (1.0 + u_contrast) + 0.5;
    FRAG_COLOR = vec4(clamp(c, 0.0, 1.0) * u_gain, 1.0);
}
"#;

/// The afterglow of the Circuit look (see trail.rs): each colour keeps the brighter of the new
/// frame and the afterglow before it, faded by `u_keep`. The half step it loses each frame lets
/// it fade all the way out in eight bits.
pub const TRAIL_FRAG: &str = r#"
precision mediump float;
uniform sampler2D u_tex;
uniform sampler2D u_prev;
uniform float u_keep;
varying vec2 v_uv;
void main() {
    vec3 now = texture2D(u_tex, v_uv).rgb;
    vec3 was = texture2D(u_prev, v_uv).rgb;
    FRAG_COLOR = vec4(max(now, was * u_keep - 0.5 / 255.0), 1.0);
}
"#;

/// The Tube look's composite (see tube.rs), CRTSim's composite.fx for the picture `u_pic` of
/// the game texture. NTSC's colour fringes: where a pixel differs from its neighbours across,
/// half of one of its colours (green, red, blue, along diagonals turning each frame) takes
/// after them. A ring of sharpening across the row. Then the composite before it (`u_keep` 1),
/// smeared across, keeps each colour at least that bright, red longest. The half step it loses
/// each frame lets it fade all the way out in eight bits.
pub const TUBE_FRAG: &str = r#"
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D u_tex;
uniform sampler2D u_prev;
uniform vec2 u_src;
uniform vec4 u_pic;
uniform float u_parity;
uniform float u_keep;
varying vec2 v_uv;
const float sharp = 0.8;
const vec3 persist = vec3(0.7, 0.525, 0.42);
const float bleed = 0.5;
const float artifacts = 0.5;
vec3 at(float k) {
    vec2 lo = u_pic.xy + 0.5 / u_src;
    vec2 hi = u_pic.zw - 0.5 / u_src;
    return texture2D(u_tex, clamp(v_uv + vec2(k / u_src.x, 0.0), lo, hi)).rgb;
}
float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}
void main() {
    if (any(lessThan(v_uv, u_pic.xy)) || any(greaterThanEqual(v_uv, u_pic.zw))) {
        FRAG_COLOR = vec4(0.0, 0.0, 0.0, 1.0);
        return;
    }
    vec2 p = floor((v_uv - u_pic.xy) * u_src);
    float k = mod(p.x - p.y + 1.0 - u_parity, 3.0);
    vec3 fringe = k < 0.5 ? vec3(0.0, 1.0, 0.0) : (k < 1.5 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 0.0, 1.0));
    vec3 cl = at(-1.0);
    vec3 cc = at(0.0);
    vec3 cr = at(1.0);
    vec3 c = clamp(cc + ((cl - cc) + (cr - cc)) * fringe * artifacts, 0.0, 1.0);
    float b = luma(c);
    float ring = (2.0 * b - luma(cl) - luma(cr))
        - 0.3162277 * (2.0 * b - luma(at(-2.0)) - luma(at(2.0)))
        + 0.1 * (2.0 * b - luma(at(-3.0)) - luma(at(3.0)));
    c = clamp(c + ring * sharp * mix(vec3(1.0), fringe, artifacts), 0.0, 1.0);
    vec2 dx = vec2(1.0 / u_src.x, 0.0);
    vec3 was = texture2D(u_prev, v_uv).rgb
        + (texture2D(u_prev, v_uv - dx).rgb + texture2D(u_prev, v_uv + dx).rgb) * bleed;
    c = max(c, persist * (u_keep / (1.0 + 2.0 * bleed)) * was - 0.5 / 255.0);
    FRAG_COLOR = vec4(clamp(c, 0.0, 1.0), 1.0);
}
"#;

/// The Tube look's bloom (see tube.rs), CRTSim's post.fx made at the picture's own scale: seven
/// reads over a small disc, down (`u_up` 0) from the composite into a texture a half again
/// bigger than the picture `u_pic`, at the shadow mask's mean brightness and the tube's
/// saturation, then across (`u_up` 1) that.
pub const TUBE_BLOOM_FRAG: &str = r#"
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D u_tex;
uniform vec4 u_pic;
uniform vec2 u_src;
uniform float u_up;
varying vec2 v_uv;
const float spread = 0.025;
const float margin = 1.5;
const float mask_mean = 0.86;
const float satur = 1.35;
vec2 disc(int i) {
    if (i == 0) return vec2(0.0, 0.0);
    if (i == 1) return vec2(0.0, 1.0);
    if (i == 2) return vec2(0.0, -1.0);
    if (i == 3) return vec2(-0.866025, 0.5);
    if (i == 4) return vec2(-0.866025, -0.5);
    if (i == 5) return vec2(0.866025, 0.5);
    return vec2(0.866025, -0.5);
}
void main() {
    vec3 s = vec3(0.0);
    for (int i = 0; i < 7; i++) {
        vec2 o = disc(i);
        if (u_up > 0.5) {
            s += texture2D(u_tex, v_uv + o.yx * (spread / margin)).rgb;
        } else {
            vec2 a = (v_uv - 0.5) * margin + 0.5 + o * spread;
            bool on = all(greaterThanEqual(a, vec2(0.0))) && all(lessThanEqual(a, vec2(1.0)));
            vec2 at = clamp(u_pic.xy + a * (u_pic.zw - u_pic.xy), u_pic.xy + 0.5 / u_src, u_pic.zw - 0.5 / u_src);
            s += on ? texture2D(u_tex, at).rgb : vec3(0.0);
        }
    }
    s /= 7.0;
    if (u_up < 0.5) {
        s *= mask_mean;
        s = mix(vec3(dot(s, vec3(0.299, 0.587, 0.114))), s, satur);
    }
    FRAG_COLOR = vec4(clamp(s, 0.0, 1.0), 1.0);
}
"#;

pub const GHOST_FRAG: &str = r#"
precision mediump float;
uniform sampler2D u_tex;
uniform sampler2D u_prev;
uniform vec2 u_keep;
varying vec2 v_uv;
void main() {
    vec3 now = texture2D(u_tex, v_uv).rgb;
    vec3 was = texture2D(u_prev, v_uv).rgb;
    vec3 keep = mix(vec3(u_keep.y), vec3(u_keep.x), step(was, now));
    vec3 c = mix(now, was, keep);
    c = mix(c, now, step(abs(now - was), vec3(1.5 / 255.0)));
    FRAG_COLOR = vec4(c, 1.0);
}
"#;
