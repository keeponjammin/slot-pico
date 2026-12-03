/*
 * Loaded ahead of PICO-8 with LD_PRELOAD.
 *
 * SDL_Init: PICO-8 asks SDL for every subsystem, and the stock 32-bit SDL2
 * BaseOS ships was built without haptics (and sensors), so SDL_Init fails
 * as a whole:
 *
 *   SDL Error: SDL not built with haptic (force feedback) support
 *   ** FATAL ERROR: Unable to initialize SDL
 *
 * PICO-8 needs neither, so leave them out of what it asks for.
 *
 * The rest is slot's volume and HUD while PICO-8 plays. `slot --pico8`
 * keeps the volume and brightness keys working as in slot's games, and
 * shares a small file with this shim, named by $SLOT_PICO8_HUD and laid out
 * as `struct hud` (crates/slot/src/pico8_hud.rs writes it):
 *
 * - SDL_OpenAudio: PICO-8 starts at full volume, and its audio callback is
 *   wrapped to scale every sample by slot's curve, (volume / 100)^2, as
 *   slot's own audio does (crates/slot/src/audio/volume.rs).
 * - SDL_RenderCopy: what PICO-8 draws is tinted by slot's blue light and
 *   dim gain, as slot's compositor tints every frame of its own games.
 *   With one of slot's shaders chosen for PICO-8 (CRT, Grid, Shimmerless,
 *   Glass, Circuit or Tube), the shim draws PICO-8's screen itself instead, as slot's
 *   compositor draws fake-08's (see "the CRT look" below).
 * - SDL_RenderPresent: while slot shows its HUD, the strip it drew is laid
 *   over the top of each frame. PICO-8 only redraws pixels that change, so
 *   whatever is drawn over it stays until PICO-8 draws there again. The
 *   shim keeps its own copy of what PICO-8 has under the strip, learns from
 *   each frame which of those pixels PICO-8 changed, and writes that copy
 *   back once the HUD has faded.
 * - SDL_UpdateTexture, SDL_LockTexture and SDL_UnlockTexture: PICO-8's
 *   screen, as it puts it in its texture, is copied into the file with
 *   where it goes in the window. slot stops PICO-8 for its menu and draws
 *   that copy again under the menu with whichever look is chosen there, so
 *   a change of look shows at once, not only once PICO-8 carries on.
 * - SDL_DestroyTexture and SDL_DestroyRenderer: what the shim knows of
 *   PICO-8's screen texture, and what it made in SDL's GL context, is
 *   forgotten once SDL lets go of them.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

#define SDL_INIT_HAPTIC 0x00001000u
#define SDL_INIT_SENSOR 0x00008000u
#define UNBUILT (SDL_INIT_HAPTIC | SDL_INIT_SENSOR)

typedef int (*init_fn)(uint32_t);

static int call(const char *name, uint32_t flags)
{
	init_fn real = (init_fn)dlsym(RTLD_NEXT, name);
	if (!real) {
		fprintf(stderr, "slot: pico8: %s not found\n", name);
		return -1;
	}
	if (flags & UNBUILT)
		fprintf(stderr, "slot: pico8: %s without haptics or sensors\n", name);
	return real(flags & ~UNBUILT);
}

int SDL_Init(uint32_t flags)
{
	return call("SDL_Init", flags);
}

int SDL_InitSubSystem(uint32_t flags)
{
	return call("SDL_InitSubSystem", flags);
}

/* ---- the file slot shares ---------------------------------------------- */

#define HUD_MAGIC 0x44484c53u
#define HUD_HEADER 64

struct hud {
	volatile uint32_t magic;
	volatile uint32_t seq;    /* odd while slot writes the strip */
	volatile uint32_t volume; /* 0..100 */
	volatile uint32_t shown;  /* 1 while the strip should be on screen */
	volatile uint32_t w, h;   /* the strip, premultiplied RGBA, top down */
	volatile uint32_t gain[3]; /* slot's screen tint, 65535 is 1 */
	volatile uint32_t shader; /* SHADER_*, the look PICO-8's screen gets */
	/* Written here, read by slot's menu: */
	volatile uint32_t screen_seq; /* 0 until PICO-8's screen is at SCREEN_AT, odd while written */
	volatile int32_t screen_place[4]; /* where it goes, window pixels: x, y, w, h */
};

/* PICO-8's screen in the file, after the strip: 128x128 RGBA, as PICO-8
 * put it in its texture, before any look or tint. */
#define HUD_MAX_W 1024
#define HUD_MAX_H 128
#define SCREEN_SIDE 128
#define SCREEN_AT (HUD_HEADER + HUD_MAX_W * HUD_MAX_H * 4)
#define SCREEN_BYTES (SCREEN_SIDE * SCREEN_SIDE * 4)
#define STRIP_MAX ((size_t)HUD_MAX_W * HUD_MAX_H * 4)

#define SHADER_OFF 0u
#define SHADER_CRT 1u
#define SHADER_GRID 2u
#define SHADER_SHIMMERLESS 3u
#define SHADER_GLASS 4u
#define SHADER_CIRCUIT 5u
#define SHADER_TUBE 6u

#define GAIN_ONE 65535u

static struct hud *hud;
/* How much of the file is mapped. A slot older than this shim shares a
 * shorter file, and reading past its end would stop PICO-8 with SIGBUS, so
 * every read beyond the header is held to this. */
static size_t hud_len;
/* Whether the file is mapped to be written, and long enough to take
 * PICO-8's screen. */
static int hud_takes_screen;

/* A gain as an 8-bit factor, the way SDL's colour modulation takes it. */
static uint8_t gain8(int i)
{
	uint32_t g = hud->gain[i];
	if (g > GAIN_ONE)
		g = GAIN_ONE;
	return (uint8_t)((g * 255u + GAIN_ONE / 2) / GAIN_ONE);
}

static struct hud *shared(void)
{
	static int tried;
	if (tried)
		return hud;
	tried = 1;
	const char *path = getenv("SLOT_PICO8_HUD");
	if (!path)
		return NULL;
	int prot = PROT_READ | PROT_WRITE;
	int fd = open(path, O_RDWR);
	if (fd < 0) {
		prot = PROT_READ;
		fd = open(path, O_RDONLY);
	}
	if (fd < 0)
		return NULL;
	off_t len = lseek(fd, 0, SEEK_END);
	void *p = len > HUD_HEADER ? mmap(NULL, (size_t)len, prot, MAP_SHARED, fd, 0) : MAP_FAILED;
	close(fd);
	if (p == MAP_FAILED)
		return NULL;
	if (((struct hud *)p)->magic != HUD_MAGIC) {
		munmap(p, (size_t)len);
		return NULL;
	}
	hud = p;
	hud_len = (size_t)len;
	hud_takes_screen = (prot & PROT_WRITE) && hud_len >= (size_t)(SCREEN_AT + SCREEN_BYTES);
	return hud;
}

static const uint8_t *strip_pixels(void)
{
	return (const uint8_t *)hud + HUD_HEADER;
}

/* ---- volume -------------------------------------------------------------- */

#define AUDIO_S16LSB 0x8010
#define AUDIO_F32LSB 0x8120

typedef void (*audio_cb)(void *, uint8_t *, int);

typedef struct {
	int freq;
	uint16_t format;
	uint8_t channels;
	uint8_t silence;
	uint16_t samples;
	uint16_t padding;
	uint32_t size;
	audio_cb callback;
	void *userdata;
} AudioSpec;

static audio_cb game_cb;
static void *game_ud;
static uint16_t game_format;
static uint8_t game_silence;

/* How SDL's audio formats are made up: bits per sample, then flags. */
#define AUDIO_BITS(f) ((f) & 0xff)
#define AUDIO_FLOAT(f) (((f) & 0x0100) != 0)
#define AUDIO_BIG_ENDIAN(f) (((f) & 0x1000) != 0)
#define AUDIO_SIGNED(f) (((f) & 0x8000) != 0)

/* Whether the shim can scale samples of `format`: all of SDL's, which are
 * 8, 16 or 32-bit integers, signed or not, or 32-bit floats, either way
 * round. */
static int scalable(uint16_t format)
{
	int bits = AUDIO_BITS(format);
	if (AUDIO_FLOAT(format))
		return bits == 32;
	return bits == 8 || bits == 16 || bits == 32;
}

/* Scales samples of any format `scalable` takes by `g`, a sample at a time
 * as it is laid out: integers in 16.16 fixed point. */
static void scale_any(uint8_t *stream, int len, float g)
{
	uint16_t f = game_format;
	if (!scalable(f))
		return;
	int bytes = AUDIO_BITS(f) / 8, big = AUDIO_BIG_ENDIAN(f);
	int shift = 32 - 8 * bytes;
	uint32_t mid = 1u << (8 * bytes - 1);
	int64_t q = (int64_t)(g * 65536.0f + 0.5f);
	for (int i = 0; i + bytes <= len; i += bytes) {
		uint8_t *p = stream + i;
		uint32_t u = 0;
		for (int k = 0; k < bytes; k++)
			u |= (uint32_t)p[k] << (8 * (big ? bytes - 1 - k : k));
		if (AUDIO_FLOAT(f)) {
			float s;
			memcpy(&s, &u, 4);
			s *= g;
			memcpy(&u, &s, 4);
		} else {
			/* As a signed sample, its sign carried up from the top bit. */
			int32_t s = AUDIO_SIGNED(f) ? (int32_t)(u << shift) >> shift : (int32_t)(u - mid);
			s = (int32_t)((int64_t)s * q / 65536);
			u = AUDIO_SIGNED(f) ? (uint32_t)s : (uint32_t)s + mid;
		}
		for (int k = 0; k < bytes; k++)
			p[k] = (uint8_t)(u >> (8 * (big ? bytes - 1 - k : k)));
	}
}

static void at_slots_volume(void *unused, uint8_t *stream, int len)
{
	(void)unused;
	game_cb(game_ud, stream, len);
	uint32_t v = hud->volume;
	if (v >= 100)
		return;
	if (v == 0) {
		memset(stream, game_silence, len);
		return;
	}
	float g = (float)v / 100.0f;
	g *= g;
	if (game_format == AUDIO_S16LSB) {
		int16_t *s = (int16_t *)stream;
		for (int i = 0; i < len / 2; i++)
			s[i] = (int16_t)((float)s[i] * g);
	} else if (game_format == AUDIO_F32LSB) {
		float *s = (float *)stream;
		for (int i = 0; i < len / 4; i++)
			s[i] *= g;
	} else {
		scale_any(stream, len, g);
	}
}

int SDL_OpenAudio(AudioSpec *desired, AudioSpec *obtained)
{
	int (*real)(AudioSpec *, AudioSpec *) = (int (*)(AudioSpec *, AudioSpec *))dlsym(RTLD_NEXT, "SDL_OpenAudio");
	if (!real)
		return -1;
	if (!desired || !desired->callback || !shared())
		return real(desired, obtained);
	game_cb = desired->callback;
	game_ud = desired->userdata;
	AudioSpec mine = *desired;
	mine.callback = at_slots_volume;
	mine.userdata = NULL;
	int r = real(&mine, obtained);
	if (obtained) {
		game_format = obtained->format;
		game_silence = obtained->silence;
		obtained->callback = game_cb;
		obtained->userdata = game_ud;
	} else {
		game_format = mine.format;
		game_silence = mine.silence;
		desired->size = mine.size;
		desired->silence = mine.silence;
	}
	if (scalable(game_format))
		fprintf(stderr, "slot: pico8: audio at slot's volume, format 0x%x\n", game_format);
	else
		fprintf(stderr, "slot: pico8: audio format 0x%x, only muted at slot's volume 0\n", game_format);
	return r;
}

/* ---- the HUD over the frames --------------------------------------------- */

typedef unsigned int GLenum;
typedef unsigned int GLuint;
typedef int GLint;
typedef int GLsizei;
typedef unsigned char GLboolean;
typedef float GLfloat;
typedef char GLchar;

#define GL_TEXTURE_2D 0x0DE1
#define GL_TEXTURE0 0x84C0
#define GL_RGBA 0x1908
#define GL_UNSIGNED_BYTE 0x1401
#define GL_FLOAT 0x1406
#define GL_TRIANGLE_STRIP 0x0005
#define GL_NEAREST 0x2600
#define GL_CLAMP_TO_EDGE 0x812F
#define GL_TEXTURE_MIN_FILTER 0x2801
#define GL_TEXTURE_MAG_FILTER 0x2800
#define GL_TEXTURE_WRAP_S 0x2802
#define GL_TEXTURE_WRAP_T 0x2803
#define GL_VERTEX_SHADER 0x8B31
#define GL_FRAGMENT_SHADER 0x8B30
#define GL_LINK_STATUS 0x8B82
#define GL_COMPILE_STATUS 0x8B81
#define GL_BLEND 0x0BE2
#define GL_SCISSOR_TEST 0x0C11
#define GL_DEPTH_TEST 0x0B71
#define GL_STENCIL_TEST 0x0B90
#define GL_CULL_FACE 0x0B44
#define GL_CURRENT_PROGRAM 0x8B8D
#define GL_ACTIVE_TEXTURE 0x84E0
#define GL_TEXTURE_BINDING_2D 0x8069
#define GL_ARRAY_BUFFER 0x8892
#define GL_ARRAY_BUFFER_BINDING 0x8894
#define GL_FRAMEBUFFER 0x8D40
#define GL_FRAMEBUFFER_BINDING 0x8CA6
#define GL_VIEWPORT 0x0BA2
#define GL_COLOR_WRITEMASK 0x0C23
#define GL_PACK_ALIGNMENT 0x0D05
#define GL_UNPACK_ALIGNMENT 0x0CF5
#define GL_VERTEX_ATTRIB_ARRAY_ENABLED 0x8622
#define GL_VERTEX_ATTRIB_ARRAY_SIZE 0x8623
#define GL_VERTEX_ATTRIB_ARRAY_STRIDE 0x8624
#define GL_VERTEX_ATTRIB_ARRAY_TYPE 0x8625
#define GL_VERTEX_ATTRIB_ARRAY_NORMALIZED 0x886A
#define GL_VERTEX_ATTRIB_ARRAY_POINTER 0x8645
#define GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING 0x889F

#define GL_TEXTURE1 0x84C1
#define GL_TEXTURE2 0x84C2
#define GL_REPEAT 0x2901
#define GL_LINEAR_MIPMAP_LINEAR 0x2703
#define GL_LINEAR 0x2601
#define GL_COLOR_ATTACHMENT0 0x8CE0
#define GL_FRAMEBUFFER_COMPLETE 0x8CD5

#define EGL_DRAW 0x3059
#define EGL_SWAP_BEHAVIOR 0x3093
#define EGL_BUFFER_PRESERVED 0x3094
#define EGL_BUFFER_AGE_EXT 0x313D

static struct {
	void (*ActiveTexture)(GLenum);
	void (*AttachShader)(GLuint, GLuint);
	void (*BindAttribLocation)(GLuint, GLuint, const GLchar *);
	void (*BindBuffer)(GLenum, GLuint);
	void (*BindFramebuffer)(GLenum, GLuint);
	void (*BindTexture)(GLenum, GLuint);
	GLenum (*CheckFramebufferStatus)(GLenum);
	void (*ColorMask)(GLboolean, GLboolean, GLboolean, GLboolean);
	void (*CompileShader)(GLuint);
	GLuint (*CreateProgram)(void);
	GLuint (*CreateShader)(GLenum);
	void (*Disable)(GLenum);
	void (*DisableVertexAttribArray)(GLuint);
	void (*DrawArrays)(GLenum, GLint, GLsizei);
	void (*Enable)(GLenum);
	void (*EnableVertexAttribArray)(GLuint);
	void (*FramebufferTexture2D)(GLenum, GLenum, GLenum, GLuint, GLint);
	void (*GenFramebuffers)(GLsizei, GLuint *);
	void (*GenerateMipmap)(GLenum);
	void (*GenTextures)(GLsizei, GLuint *);
	void (*GetBooleanv)(GLenum, GLboolean *);
	void (*GetIntegerv)(GLenum, GLint *);
	void (*GetProgramiv)(GLuint, GLenum, GLint *);
	void (*GetShaderiv)(GLuint, GLenum, GLint *);
	void (*GetVertexAttribiv)(GLuint, GLenum, GLint *);
	void (*GetVertexAttribPointerv)(GLuint, GLenum, void **);
	GLint (*GetUniformLocation)(GLuint, const GLchar *);
	GLboolean (*IsEnabled)(GLenum);
	void (*LinkProgram)(GLuint);
	void (*PixelStorei)(GLenum, GLint);
	void (*ReadPixels)(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, void *);
	void (*ShaderSource)(GLuint, GLsizei, const GLchar *const *, const GLint *);
	void (*TexImage2D)(GLenum, GLint, GLint, GLsizei, GLsizei, GLint, GLenum, GLenum, const void *);
	void (*TexParameteri)(GLenum, GLenum, GLint);
	void (*Uniform1f)(GLint, GLfloat);
	void (*Uniform1i)(GLint, GLint);
	void (*Uniform2f)(GLint, GLfloat, GLfloat);
	void (*Uniform3f)(GLint, GLfloat, GLfloat, GLfloat);
	void (*UseProgram)(GLuint);
	void (*VertexAttribPointer)(GLuint, GLint, GLenum, GLboolean, GLsizei, const void *);
	void (*Viewport)(GLint, GLint, GLsizei, GLsizei);
} gl;

static int load_gl(void)
{
	static int loaded;
	if (loaded)
		return 1;
	void *(*proc)(const char *) = (void *(*)(const char *))dlsym(RTLD_NEXT, "SDL_GL_GetProcAddress");
	if (!proc)
		return 0;
#define GL(name)                                     \
	do {                                         \
		*(void **)&gl.name = proc("gl" #name); \
		if (!gl.name)                        \
			return 0;                    \
	} while (0)
	GL(ActiveTexture); GL(AttachShader); GL(BindAttribLocation); GL(BindBuffer);
	GL(BindFramebuffer); GL(BindTexture); GL(CheckFramebufferStatus); GL(ColorMask);
	GL(CompileShader); GL(CreateProgram); GL(CreateShader); GL(Disable);
	GL(DisableVertexAttribArray); GL(DrawArrays); GL(Enable); GL(EnableVertexAttribArray);
	GL(FramebufferTexture2D); GL(GenFramebuffers); GL(GenerateMipmap); GL(GenTextures);
	GL(GetBooleanv); GL(GetIntegerv); GL(GetProgramiv); GL(GetShaderiv);
	GL(GetVertexAttribiv); GL(GetVertexAttribPointerv); GL(GetUniformLocation);
	GL(IsEnabled); GL(LinkProgram); GL(PixelStorei); GL(ReadPixels); GL(ShaderSource);
	GL(TexImage2D); GL(TexParameteri); GL(Uniform1f); GL(Uniform1i); GL(Uniform2f);
	GL(Uniform3f); GL(UseProgram); GL(VertexAttribPointer); GL(Viewport);
#undef GL
	loaded = 1;
	return 1;
}

/* How many frames ago the buffer PICO-8 just drew into was last shown. */
static int buffer_age(void)
{
	static void *(*display)(void);
	static void *(*surface)(GLint);
	static unsigned (*query)(void *, void *, GLint, GLint *);
	static int tried, logged;
	if (!tried) {
		tried = 1;
		const char *lib = getenv("SDL_VIDEO_EGL_DRIVER");
		void *egl = dlopen(lib ? lib : "libEGL.so.1", RTLD_NOW | RTLD_NOLOAD);
		if (!egl)
			egl = dlopen("libEGL.so.1", RTLD_NOW);
		if (egl) {
			*(void **)&display = dlsym(egl, "eglGetCurrentDisplay");
			*(void **)&surface = dlsym(egl, "eglGetCurrentSurface");
			*(void **)&query = dlsym(egl, "eglQuerySurface");
		}
	}
	GLint age = 0, behaviour = 0;
	if (display && surface && query) {
		void *d = display(), *s = surface(EGL_DRAW);
		if (!query(d, s, EGL_BUFFER_AGE_EXT, &age))
			age = 0;
		query(d, s, EGL_SWAP_BEHAVIOR, &behaviour);
	}
	if (!logged) {
		logged = 1;
		fprintf(stderr, "slot: pico8: hud: buffer age %d, swap behaviour 0x%x\n", age, behaviour);
	}
	if (age > 0)
		return age;
	return behaviour == EGL_BUFFER_PRESERVED ? 1 : 2;
}

#define HISTORY 4

static struct {
	int ready, failed;
	GLuint program, texture;
	GLint sampler;
	int w, rows;               /* the region: the top `rows` rows, full width */
	uint32_t *clean;           /* what PICO-8 has there, bottom row first */
	uint32_t *seen;            /* the region as read back this frame */
	uint32_t *out;             /* what goes on screen this frame */
	uint8_t *strip;            /* slot's strip, copied out of the shared file */
	uint8_t *spare;            /* where the next strip is copied first */
	uint32_t strip_seq;
	int strip_w, strip_h;
	int have_clean;
	int restoring;             /* frames left to write `clean` back */
	struct {
		long frame;
		uint32_t *pixels;  /* what was written into that frame's buffer */
		int rows;          /* how many of the region's rows it knows */
	} history[HISTORY];
	long frame;
} ov;

static GLuint shader(GLenum kind, const char *src)
{
	GLuint s = gl.CreateShader(kind);
	gl.ShaderSource(s, 1, &src, NULL);
	gl.CompileShader(s);
	GLint ok = 0;
	gl.GetShaderiv(s, GL_COMPILE_STATUS, &ok);
	return ok ? s : 0;
}

/* The overlay's program and texture, in SDL's GL context. */
static int set_up(void)
{
	static const char *vs =
		"attribute vec2 pos;\n"
		"attribute vec2 uv;\n"
		"varying vec2 v;\n"
		"void main() { v = uv; gl_Position = vec4(pos, 0.0, 1.0); }\n";
	static const char *fs =
		"#ifdef GL_FRAGMENT_PRECISION_HIGH\n"
		"precision highp float;\n"
		"#else\n"
		"precision mediump float;\n"
		"#endif\n"
		"uniform sampler2D tex;\n"
		"varying vec2 v;\n"
		"void main() { gl_FragColor = texture2D(tex, v); }\n";
	if (!load_gl())
		return 0;
	GLuint v = shader(GL_VERTEX_SHADER, vs), f = shader(GL_FRAGMENT_SHADER, fs);
	if (!v || !f)
		return 0;
	ov.program = gl.CreateProgram();
	gl.AttachShader(ov.program, v);
	gl.AttachShader(ov.program, f);
	gl.BindAttribLocation(ov.program, 0, "pos");
	gl.BindAttribLocation(ov.program, 1, "uv");
	gl.LinkProgram(ov.program);
	GLint ok = 0;
	gl.GetProgramiv(ov.program, GL_LINK_STATUS, &ok);
	if (!ok)
		return 0;
	ov.sampler = gl.GetUniformLocation(ov.program, "tex");
	gl.GenTextures(1, &ov.texture);
	return 1;
}

#define REGION_BUFFERS (3 + HISTORY)

static uint32_t **region_buffer(int i)
{
	switch (i) {
	case 0:
		return &ov.clean;
	case 1:
		return &ov.seen;
	case 2:
		return &ov.out;
	default:
		return &ov.history[i - 3].pixels;
	}
}

/* Makes the region the top `rows` rows of a window `w` pixels wide. When
 * only `rows` grows (a taller strip), what is known of the rows it had is
 * kept: they are the top of the window, so the end of buffers that run
 * bottom up, and each frame in `history` still knows only those. A window
 * of another width starts afresh. Returns 0, with the region as it was,
 * when there is not the memory for it. */
static int size_region(int w, int rows)
{
	size_t n = (size_t)w * rows;
	uint32_t *b[REGION_BUFFERS];
	for (int i = 0; i < REGION_BUFFERS; i++) {
		b[i] = calloc(n, 4);
		if (!b[i]) {
			while (i--)
				free(b[i]);
			return 0;
		}
	}
	int keep = w == ov.w && rows >= ov.rows && ov.clean;
	size_t was = (size_t)ov.w * ov.rows, at = n - was;
	for (int i = 0; i < REGION_BUFFERS; i++) {
		uint32_t **p = region_buffer(i);
		if (keep)
			memcpy(b[i] + at, *p, was * 4);
		free(*p);
		*p = b[i];
	}
	if (!keep) {
		ov.have_clean = 0;
		for (int i = 0; i < HISTORY; i++)
			ov.history[i].frame = -1;
	}
	ov.w = w;
	ov.rows = rows;
	return 1;
}

/* GL state the overlay changes, put back afterwards so SDL's renderer finds
 * everything as it left it. */
struct saved_gl {
	GLint program, active, texture, array, framebuffer, viewport[4], pack, unpack;
	GLboolean blend, scissor, depth, stencil, cull, mask[4];
	struct {
		GLint enabled, size, type, normalized, stride, buffer;
		void *pointer;
	} attr[2];
};

static void save_gl(struct saved_gl *s)
{
	gl.GetIntegerv(GL_CURRENT_PROGRAM, &s->program);
	gl.GetIntegerv(GL_ACTIVE_TEXTURE, &s->active);
	gl.ActiveTexture(GL_TEXTURE0);
	gl.GetIntegerv(GL_TEXTURE_BINDING_2D, &s->texture);
	gl.GetIntegerv(GL_ARRAY_BUFFER_BINDING, &s->array);
	gl.GetIntegerv(GL_FRAMEBUFFER_BINDING, &s->framebuffer);
	gl.GetIntegerv(GL_VIEWPORT, s->viewport);
	gl.GetIntegerv(GL_PACK_ALIGNMENT, &s->pack);
	gl.GetIntegerv(GL_UNPACK_ALIGNMENT, &s->unpack);
	gl.GetBooleanv(GL_COLOR_WRITEMASK, s->mask);
	s->blend = gl.IsEnabled(GL_BLEND);
	s->scissor = gl.IsEnabled(GL_SCISSOR_TEST);
	s->depth = gl.IsEnabled(GL_DEPTH_TEST);
	s->stencil = gl.IsEnabled(GL_STENCIL_TEST);
	s->cull = gl.IsEnabled(GL_CULL_FACE);
	for (GLuint i = 0; i < 2; i++) {
		gl.GetVertexAttribiv(i, GL_VERTEX_ATTRIB_ARRAY_ENABLED, &s->attr[i].enabled);
		gl.GetVertexAttribiv(i, GL_VERTEX_ATTRIB_ARRAY_SIZE, &s->attr[i].size);
		gl.GetVertexAttribiv(i, GL_VERTEX_ATTRIB_ARRAY_TYPE, &s->attr[i].type);
		gl.GetVertexAttribiv(i, GL_VERTEX_ATTRIB_ARRAY_NORMALIZED, &s->attr[i].normalized);
		gl.GetVertexAttribiv(i, GL_VERTEX_ATTRIB_ARRAY_STRIDE, &s->attr[i].stride);
		gl.GetVertexAttribiv(i, GL_VERTEX_ATTRIB_ARRAY_BUFFER_BINDING, &s->attr[i].buffer);
		gl.GetVertexAttribPointerv(i, GL_VERTEX_ATTRIB_ARRAY_POINTER, &s->attr[i].pointer);
	}
}

static void set_enabled(GLenum cap, GLboolean on)
{
	if (on)
		gl.Enable(cap);
	else
		gl.Disable(cap);
}

static void restore_gl(const struct saved_gl *s)
{
	for (GLuint i = 0; i < 2; i++) {
		gl.BindBuffer(GL_ARRAY_BUFFER, (GLuint)s->attr[i].buffer);
		gl.VertexAttribPointer(i, s->attr[i].size, (GLenum)s->attr[i].type,
				       (GLboolean)s->attr[i].normalized, s->attr[i].stride, s->attr[i].pointer);
		if (s->attr[i].enabled)
			gl.EnableVertexAttribArray(i);
		else
			gl.DisableVertexAttribArray(i);
	}
	gl.BindBuffer(GL_ARRAY_BUFFER, (GLuint)s->array);
	set_enabled(GL_BLEND, s->blend);
	set_enabled(GL_SCISSOR_TEST, s->scissor);
	set_enabled(GL_DEPTH_TEST, s->depth);
	set_enabled(GL_STENCIL_TEST, s->stencil);
	set_enabled(GL_CULL_FACE, s->cull);
	gl.ColorMask(s->mask[0], s->mask[1], s->mask[2], s->mask[3]);
	gl.PixelStorei(GL_PACK_ALIGNMENT, s->pack);
	gl.PixelStorei(GL_UNPACK_ALIGNMENT, s->unpack);
	gl.Viewport(s->viewport[0], s->viewport[1], s->viewport[2], s->viewport[3]);
	gl.BindFramebuffer(GL_FRAMEBUFFER, (GLuint)s->framebuffer);
	gl.BindTexture(GL_TEXTURE_2D, (GLuint)s->texture);
	gl.ActiveTexture((GLenum)s->active);
	gl.UseProgram((GLuint)s->program);
}

/* Copies slot's strip out of the shared file when it has a new one. It is
 * copied into `spare` and only takes the place of `strip` once slot is seen
 * not to have written meanwhile, so `strip` always holds a whole strip of
 * `strip_w` by `strip_h`. Both are as big as any strip can be. */
static void take_strip(void)
{
	uint32_t seq = hud->seq;
	if (seq & 1 || seq == ov.strip_seq)
		return;
	__sync_synchronize();
	int w = (int)hud->w, h = (int)hud->h;
	if (w <= 0 || h <= 0 || w > HUD_MAX_W || h > HUD_MAX_H)
		return;
	size_t bytes = (size_t)w * h * 4;
	if (bytes > hud_len - HUD_HEADER)
		return;
	if (!ov.strip)
		ov.strip = malloc(STRIP_MAX);
	if (!ov.spare)
		ov.spare = malloc(STRIP_MAX);
	if (!ov.strip || !ov.spare)
		return;
	memcpy(ov.spare, strip_pixels(), bytes);
	__sync_synchronize();
	if (hud->seq != seq)
		return;
	uint8_t *was = ov.strip;
	ov.strip = ov.spare;
	ov.spare = was;
	ov.strip_seq = seq;
	ov.strip_w = w;
	ov.strip_h = h;
}

#define RGB(p) ((p) & 0x00ffffffu)

static void draw_region(int win_h)
{
	static const GLfloat quad[] = {
		/* pos x, y, uv s, t: the region's bottom-left, bottom-right, ... */
		-1.0f, 0.0f, 0.0f, 0.0f,
		1.0f, 0.0f, 1.0f, 0.0f,
		-1.0f, 1.0f, 0.0f, 1.0f,
		1.0f, 1.0f, 1.0f, 1.0f,
	};
	GLfloat v[16];
	memcpy(v, quad, sizeof v);
	GLfloat bottom = 1.0f - 2.0f * (GLfloat)ov.rows / (GLfloat)win_h;
	v[1] = v[5] = bottom;
	gl.BindTexture(GL_TEXTURE_2D, ov.texture);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
	gl.PixelStorei(GL_UNPACK_ALIGNMENT, 4);
	gl.TexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, ov.w, ov.rows, 0, GL_RGBA, GL_UNSIGNED_BYTE, ov.out);
	gl.UseProgram(ov.program);
	gl.Uniform1i(ov.sampler, 0);
	gl.BindBuffer(GL_ARRAY_BUFFER, 0);
	gl.VertexAttribPointer(0, 2, GL_FLOAT, 0, 4 * sizeof(GLfloat), v);
	gl.VertexAttribPointer(1, 2, GL_FLOAT, 0, 4 * sizeof(GLfloat), v + 2);
	gl.EnableVertexAttribArray(0);
	gl.EnableVertexAttribArray(1);
	gl.DrawArrays(GL_TRIANGLE_STRIP, 0, 4);
}

/* Lays `strip` (premultiplied, top down, sw by sh) over `clean`, scaled to
 * the region with the nearest pixel. Both region buffers run bottom up.
 * The strip gets slot's tint, as slot's compositor tints its HUD with the
 * rest of the frame; `clean` already has it from SDL_RenderCopy. */
static void composite(void)
{
	uint32_t tint[3] = { gain8(0), gain8(1), gain8(2) };
	for (int y = 0; y < ov.rows; y++) {
		int sy = (ov.rows - 1 - y) * ov.strip_h / ov.rows;
		for (int x = 0; x < ov.w; x++) {
			int sx = x * ov.strip_w / ov.w;
			const uint8_t *s = ov.strip + ((size_t)sy * ov.strip_w + sx) * 4;
			uint32_t c = ov.clean[(size_t)y * ov.w + x];
			uint32_t keep = 255u - s[3], o = 0;
			for (int ch = 0; ch < 3; ch++) {
				uint32_t under = (c >> (8 * ch)) & 0xff;
				uint32_t ink = (s[ch] * tint[ch] + 127) / 255;
				uint32_t v = ink + (under * keep + 127) / 255;
				o |= (v > 255 ? 255 : v) << (8 * ch);
			}
			ov.out[(size_t)y * ov.w + x] = o | 0xff000000u;
		}
	}
}

/* Runs before SDL presents a frame PICO-8 has finished drawing. */
static void overlay(void *renderer)
{
	static int (*output_size)(void *, int *, int *);
	if (!output_size)
		*(void **)&output_size = dlsym(RTLD_NEXT, "SDL_GetRendererOutputSize");
	int win_w = 0, win_h = 0;
	if (!output_size || output_size(renderer, &win_w, &win_h) || win_w <= 0 || win_h <= 0)
		return;
	if (hud->shown)
		take_strip();
	int rows = ov.strip_h > 0 ? ov.strip_h * win_w / (ov.strip_w > 0 ? ov.strip_w : win_w) : 0;
	if (rows > win_h)
		rows = win_h;
	if (!ov.ready) {
		if (!hud->shown || rows <= 0)
			return;
		if (!set_up()) {
			ov.failed = 1;
			fprintf(stderr, "slot: pico8: hud: could not set up GL, no HUD\n");
			return;
		}
		ov.ready = 1;
	}
	/* A strip taller than any before, or a window of another width, needs
	 * a region to match; without one the HUD would stop for good. */
	if (rows > 0 && (win_w != ov.w || rows > ov.rows || ov.rows > win_h) && !size_region(win_w, rows)) {
		ov.failed = 1;
		fprintf(stderr, "slot: pico8: hud: no memory for a %dx%d region, no HUD\n", win_w, rows);
		return;
	}
	if (ov.rows <= 0)
		return;
	int age = buffer_age();
	struct saved_gl s;
	save_gl(&s);
	gl.BindFramebuffer(GL_FRAMEBUFFER, 0);
	gl.Viewport(0, 0, win_w, win_h);
	gl.Disable(GL_BLEND);
	gl.Disable(GL_SCISSOR_TEST);
	gl.Disable(GL_DEPTH_TEST);
	gl.Disable(GL_STENCIL_TEST);
	gl.Disable(GL_CULL_FACE);
	gl.ColorMask(1, 1, 1, 1);
	gl.PixelStorei(GL_PACK_ALIGNMENT, 4);
	gl.ReadPixels(0, win_h - ov.rows, ov.w, ov.rows, GL_RGBA, GL_UNSIGNED_BYTE, ov.seen);
	size_t n = (size_t)ov.w * ov.rows;
	long then = ov.frame - age;
	uint32_t *wrote = NULL;
	int wrote_rows = 0;
	for (int i = 0; i < HISTORY; i++)
		if (ov.history[i].frame == then && then >= 0) {
			wrote = ov.history[i].pixels;
			wrote_rows = ov.history[i].rows;
		}
	if (!ov.have_clean || !wrote) {
		/* Nothing of ours is in this buffer: it is all PICO-8's. */
		memcpy(ov.clean, ov.seen, n * 4);
		ov.have_clean = 1;
	} else {
		/* What differs from what was written there is what PICO-8 drew.
		 * Rows the region has grown by since were never ours there. */
		size_t fresh = (size_t)(ov.rows - wrote_rows) * ov.w;
		memcpy(ov.clean, ov.seen, fresh * 4);
		for (size_t i = fresh; i < n; i++)
			if (RGB(ov.seen[i]) != RGB(wrote[i]))
				ov.clean[i] = ov.seen[i];
	}
	if (hud->shown) {
		composite();
		ov.restoring = HISTORY;
	} else {
		memcpy(ov.out, ov.clean, n * 4);
		ov.restoring--;
	}
	draw_region(win_h);
	ov.history[ov.frame % HISTORY].frame = ov.frame;
	ov.history[ov.frame % HISTORY].rows = ov.rows;
	memcpy(ov.history[ov.frame % HISTORY].pixels, ov.out, n * 4);
	if (ov.restoring <= 0) {
		ov.have_clean = 0;
		for (int i = 0; i < HISTORY; i++)
			ov.history[i].frame = -1;
	}
	restore_gl(&s);
}

/* ---- the CRT look -------------------------------------------------------- *
 *
 * PICO-8 keeps its 128x128 screen in one SDL texture and copies it to the
 * window. With the CRT shader on, the shim draws that texture itself:
 *
 * 1. the glow: the bright part of the screen, blurred a little (near) and
 *    then a lot (wide), across and down, into 128x128 textures of its own
 *    (four small passes, cheap on the Mali);
 * 2. the screen, pixel for pixel as PICO-8 drew it, with livelier colours,
 *    one soft dark scanline at the foot of every PICO-8 row, the glow laid
 *    over it, and a faint vignette, tinted by slot's blue light and dim gain.
 *    The glow fills the scanlines in where the screen is bright, as the beam
 *    of a CRT widens on bright rows, and spills out around it as a halo.
 *
 * Everything is drawn where SDL would have drawn the copy, so the HUD and
 * the rest of the shim see the same frames they always did. */

#define CRT_SIZE 128

/* SDL_PIXELFORMAT_*, as SDL_QueryTexture reports them. */
#define SDL_ARGB8888 0x16362004u
#define SDL_XRGB8888 0x16161804u

typedef struct {
	int x, y, w, h;
} Rect;

static struct {
	int ready, failed;
	GLuint blur, final;           /* programs */
	GLint blur_tex, blur_add, blur_step, blur_sigma, blur_pairs, blur_bright, blur_swap, blur_mix, blur_flip;
	GLint final_tex, final_glow, final_swap, final_foot, final_gain;
	GLuint pixel;                /* Grid, Shimmerless and Glass */
	GLint pixel_tex, pixel_swap, pixel_look, pixel_hp, pixel_gain;
	GLuint fbo[4], tex[4];       /* near across, near down, wide across, the glow */
	GLuint trail, circuit;       /* programs: Circuit's afterglow, and Circuit */
	GLint trail_tex, trail_prev, trail_swap, trail_keep;
	GLint circuit_tex, circuit_trail, circuit_swap, circuit_foot, circuit_gain;
	GLuint trail_fbo[2], trail_gl[2]; /* the afterglow, taking turns */
	int trail_shown;             /* which of trail_gl holds it */
	int trail_primed;            /* 1 while it holds one of `screen` */
	unsigned long trailed_at;    /* `uploads` when it last took in a new screen */
	long trail_frame;            /* ov.frame it last took a screen in, -1 for none */
	int fading;                  /* frames left before the afterglow has faded out */
	GLuint tube_comp, tube_bloom, tube; /* programs: Tube's composite, its bloom, and Tube */
	GLint tube_comp_tex, tube_comp_prev, tube_comp_swap, tube_comp_parity, tube_comp_keep;
	GLint tube_bloom_tex, tube_bloom_up;
	GLint tube_tex, tube_glow, tube_mask, tube_px, tube_gain;
	GLuint tube_fbo[2], tube_gl[2]; /* the composite, taking turns */
	GLuint tube_glow_fbo[2], tube_glow_gl[2]; /* its bloom, down then across */
	GLuint tube_mask_gl;         /* the shadow mask */
	int tube_shown;              /* which of tube_gl holds it */
	int tube_primed;             /* 1 while it holds one of `screen` */
	int tube_parity;             /* which way the colour fringes lean this frame */
	unsigned long tubed_at;      /* `uploads` when it last took in a new screen */
	long tube_frame;             /* ov.frame it last took a screen in, -1 for none */
	void *screen;                /* the SDL texture PICO-8 copies */
	GLuint screen_gl;            /* its GL name */
	int swap;                    /* -1 until known: 1 if red and blue are swapped in GL */
	unsigned copies;             /* copies drawn, to pace the read-backs */
	unsigned looked;             /* times read back to learn `swap` */
	uint32_t *probe;
	unsigned long uploads;       /* times PICO-8 changed `screen`'s pixels */
	int upload_seen;             /* 1 once an upload to `screen` was seen */
	unsigned long blurred_at;    /* `uploads` when tex[1] was last blurred */
	int blurred;                 /* 1 while tex[3] holds the glow of `screen` */
	/* The last texture that looked like PICO-8's screen, whichever look it
	 * was drawn with, and where all of it goes (dst as SDL takes it), so a
	 * change of look can draw the whole screen again. */
	void *last;
	Rect whole;
	int drawn_as;                /* -1 at first, then the SHADER_* last drawn */
	int redraw;                  /* frames left to draw `last` whole again */
} crt = { .swap = -1, .drawn_as = -1, .trail_frame = -1, .tube_frame = -1 };

/* Read the screen back to learn `swap` at most this often, this many times:
 * each read makes the CPU wait for the GPU. */
#define SWAP_EVERY 30u
#define SWAP_TRIES 40u

/* PICO-8 changed the pixels of `texture`. */
static void crt_uploaded(void *texture)
{
	if (texture && texture == crt.screen) {
		crt.uploads++;
		crt.upload_seen = 1;
	}
}

static const char *crt_vs =
	"attribute vec2 pos;\n"
	"attribute vec2 uv;\n"
	"varying vec2 v;\n"
	"void main() { v = uv; gl_Position = vec4(pos, 0.0, 1.0); }\n";

/* The glow's blur, and what it weighs. The near glow is the bright part
 * blurred by NEAR_SIGMA PICO-8 pixels; the wide one is the near one blurred
 * again by WIDE_SIGMA, five pixels in all. */
#define NEAR_SIGMA 1.2f
#define WIDE_SIGMA 4.85f
#define NEAR_GLOW 0.35f
#define WIDE_GLOW 0.30f

/* One direction of a Gaussian of `sigma` pixels, `step` being one pixel.
 * Every pixel within reach counts, so a sharp edge blurs smoothly instead
 * of leaving copies of itself a few pixels on. With `pairs` 0 it reads
 * eight pixels each way, one by one, which holds whether or not the texture
 * is filtered; with `pairs` 1 it reads sixteen, two at a time, between them,
 * which needs a linearly filtered texture. `bright` keeps only what glows:
 * nothing of dark colours, all of the brightest. The result is `weigh.x` of
 * the blur and `weigh.y` of `add`, `add` read upside down when `flip` is 1. */
static const char *crt_blur_fs =
	"#ifdef GL_FRAGMENT_PRECISION_HIGH\n"
	"precision highp float;\n"
	"#else\n"
	"precision mediump float;\n"
	"#endif\n"
	"uniform sampler2D tex;\n"
	"uniform sampler2D add;\n"
	"uniform vec2 step;\n"
	"uniform float sigma;\n"
	"uniform float pairs;\n"
	"uniform float bright;\n"
	"uniform float swap;\n"
	"uniform vec2 weigh;\n"
	"uniform float flip;\n"
	"varying vec2 v;\n"
	"vec3 at(float k) {\n"
	"    mediump vec3 c = texture2D(tex, v + step * k).rgb;\n"
	"    c = mix(c, c.bgr, swap);\n"
	"    mediump float m = max(c.r, max(c.g, c.b));\n"
	"    return c * mix(1.0, smoothstep(0.2, 0.85, m), bright);\n"
	"}\n"
	"float g(float k) { return exp(-k * k / (2.0 * sigma * sigma)); }\n"
	"void main() {\n"
	"    mediump vec3 s = at(0.0);\n"
	"    float t = 1.0;\n"
	"    for (int i = 1; i <= 8; i++) {\n"
	"        float k = float(i);\n"
	"        float w = g(k);\n"
	"        float o = k;\n"
	"        if (pairs > 0.5) {\n"
	"            float k1 = 2.0 * k - 1.0;\n"
	"            float w1 = g(k1), w2 = g(2.0 * k);\n"
	"            w = w1 + w2;\n"
	"            o = (k1 * w1 + 2.0 * k * w2) / max(w, 1e-6);\n"
	"        }\n"
	"        s += (at(o) + at(-o)) * w;\n"
	"        t += 2.0 * w;\n"
	"    }\n"
	"    mediump vec3 c = s / t * weigh.x;\n"
	"    if (weigh.y > 0.0)\n"
	"        c += texture2D(add, vec2(v.x, mix(v.y, 1.0 - v.y, flip))).rgb * weigh.y;\n"
	"    gl_FragColor = vec4(c, 1.0);\n"
	"}\n";

/* `foot` is how many PICO-8 rows one window pixel spans. */
static const char *crt_final_fs =
	"#ifdef GL_FRAGMENT_PRECISION_HIGH\n"
	"precision highp float;\n"
	"#else\n"
	"precision mediump float;\n"
	"#endif\n"
	"uniform sampler2D tex;\n"
	"uniform sampler2D glow;\n"
	"uniform float swap;\n"
	"uniform float foot;\n"
	"uniform vec3 gain;\n"
	"varying vec2 v;\n"
	"const float SIZE = 128.0;\n"
	"const float GAMMA = 0.85;\n"
	"const float SATURATION = 1.25;\n"
	"const float BRIGHT = 1.04;\n"
	"const float SCAN_DEPTH = 0.30;\n"
	"const float SCAN_WIDTH = 0.13;\n"
	"const float VIGNETTE = 0.07;\n"
	/* The dark line sits at the foot of each row, centred on the last
	 * window row of it when PICO-8 is scaled by a whole number. */
	"float scan(float y) {\n"
	"    float centre = 1.0 - 0.5 * min(foot, 0.34);\n"
	"    float d = abs(fract(y) - centre);\n"
	"    d = min(d, 1.0 - d);\n"
	"    return 1.0 - SCAN_DEPTH * exp(-(d * d) / (SCAN_WIDTH * SCAN_WIDTH));\n"
	"}\n"
	"void main() {\n"
	"    vec2 p = v * SIZE;\n"
	"    mediump vec3 c = texture2D(tex, (floor(p) + 0.5) / SIZE).rgb;\n"
	"    c = mix(c, c.bgr, swap);\n"
	"    c = pow(c, vec3(GAMMA));\n"
	"    mediump float l = dot(c, vec3(0.299, 0.587, 0.114));\n"
	"    c = clamp(mix(vec3(l), c, SATURATION) * BRIGHT, 0.0, 1.0);\n"
	"    float q = foot * 0.25;\n"
	"    mediump float s = 0.25 * (scan(p.y - 1.5 * q) + scan(p.y - 0.5 * q)\n"
	"                    + scan(p.y + 0.5 * q) + scan(p.y + 1.5 * q));\n"
	/* The glow goes over the scanlines: where the screen is bright it fills
	 * them in, as a CRT's beam widens on bright rows. */
	"    c = clamp(c * s + texture2D(glow, v).rgb, 0.0, 1.0);\n"
	"    vec2 e = v * 2.0 - 1.0;\n"
	"    c *= 1.0 - VIGNETTE * dot(e, e);\n"
	"    gl_FragColor = vec4(clamp(c, 0.0, 1.0) * gain, 1.0);\n"
	"}\n";

/* slot's Grid, Shimmerless and Glass, as its compositor draws them for
 * fake-08 (crates/slot-gfx/src/shaders.rs, GAME_FRAG): `look` 1 is Grid, a
 * dark line around every pixel; 2 is Shimmerless, sharp pixels smoothed only
 * where a window pixel spans two of them; 3 is Glass, black as clear glass
 * over a dark, grainy board, with every lit pixel floating above it and
 * casting a soft shadow onto it. `hp` is half a window pixel, in PICO-8
 * pixels. The compositor takes Glass's grain from its paper texture; here it
 * is a hash of the window pixel. */
static const char *pixel_fs =
	"#ifdef GL_FRAGMENT_PRECISION_HIGH\n"
	"precision highp float;\n"
	"#else\n"
	"precision mediump float;\n"
	"#endif\n"
	"uniform sampler2D tex;\n"
	"uniform float swap;\n"
	"uniform float look;\n"
	"uniform vec2 hp;\n"
	"uniform vec3 gain;\n"
	"varying vec2 v;\n"
	"const float SIZE = 128.0;\n"
	"vec3 at(vec2 p) {\n"
	"    vec3 c = texture2D(tex, p / SIZE).rgb;\n"
	"    return mix(c, c.bgr, swap);\n"
	"}\n"
	"vec2 grid_band(vec2 x) {\n"
	"    return floor(x) / 3.0 + min(fract(x), vec2(1.0 / 3.0));\n"
	"}\n"
	"const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);\n"
	"const vec3 GLASS_BOARD = vec3(0.13, 0.125, 0.145);\n"
	"const float GLASS_SHADOW_AT = 0.5;\n"
	"const float GLASS_BLUR = 0.35;\n"
	"const float GLASS_SHADOW = 0.8;\n"
	"const float GLASS_GAP = 0.15;\n"
	"float solid(vec3 c) {\n"
	"    float l = dot(c, LUMA);\n"
	"    return smoothstep(0.0, 0.04, l) * (0.7 + 0.3 * smoothstep(0.1, 0.45, l));\n"
	"}\n"
	"float solid_at(vec2 p) {\n"
	"    return solid(at(clamp(floor(p), 0.0, SIZE - 1.0) + 0.5));\n"
	"}\n"
	"float grain(vec2 p) {\n"
	"    vec3 q = fract(vec3(p.xyx) * 0.1031);\n"
	"    q += dot(q, q.yzx + 33.33);\n"
	"    return fract((q.x + q.y) * q.z);\n"
	"}\n"
	"void main() {\n"
	"    vec2 p = v * SIZE;\n"
	"    vec3 c;\n"
	"    if (look > 2.5) {\n"
	"        c = at(floor(p) + 0.5);\n"
	"        vec3 board = GLASS_BOARD * (0.85 + 0.3 * grain(floor(gl_FragCoord.xy)));\n"
	"        vec2 s = p - GLASS_SHADOW_AT;\n"
	"        float shade = solid_at(s)\n"
	"            + solid_at(s + vec2(GLASS_BLUR, 0.0)) + solid_at(s - vec2(GLASS_BLUR, 0.0))\n"
	"            + solid_at(s + vec2(0.0, GLASS_BLUR)) + solid_at(s - vec2(0.0, GLASS_BLUR));\n"
	"        board *= 1.0 - GLASS_SHADOW * shade / 5.0;\n"
	"        vec2 f = fract(p);\n"
	"        vec2 edge = (grid_band(f + hp) - grid_band(f - hp)) / (2.0 * hp);\n"
	"        c = mix(board, c, solid(c) * (1.0 - GLASS_GAP * max(edge.x, edge.y)));\n"
	"    } else if (look > 1.5) {\n"
	"        vec2 b = floor(p + hp);\n"
	"        vec2 t = clamp((p + hp - b) / (2.0 * hp), 0.0, 1.0);\n"
	"        vec2 a0 = clamp(b - 0.5, vec2(0.5), vec2(SIZE - 0.5));\n"
	"        vec2 a1 = clamp(b + 0.5, vec2(0.5), vec2(SIZE - 0.5));\n"
	"        vec3 top = mix(at(a0), at(vec2(a1.x, a0.y)), t.x);\n"
	"        vec3 bottom = mix(at(vec2(a0.x, a1.y)), at(a1), t.x);\n"
	"        c = mix(top, bottom, t.y);\n"
	"    } else {\n"
	"        c = at(floor(p) + 0.5);\n"
	"        vec2 f = fract(p);\n"
	"        vec2 edge = (grid_band(f + hp) - grid_band(f - hp)) / (2.0 * hp);\n"
	"        c *= 1.0 - 0.75 * max(edge.x, edge.y);\n"
	"    }\n"
	"    gl_FragColor = vec4(c * gain, 1.0);\n"
	"}\n";

/* ---- Circuit ------------------------------------------------------------ *
 *
 * After the screen filter of Short Circuit by l'indecis (used with
 * permission), as slot's compositor draws it for fake-08
 * (crates/slot-gfx/src/shaders.rs, GAME_FRAG mode 10, and trail.rs): a thin
 * soft line between the rows, a reddish halo around everything bright, a
 * short afterglow, punchy colours and a faint glare at the top left.
 *
 * The afterglow is a 128x128 texture of its own: every frame each colour of
 * each pixel keeps the brighter of PICO-8's screen and the afterglow before
 * it, faded by TRAIL_KEEP. It fades by frames shown, not by screens PICO-8
 * changes, so it dies out even when PICO-8 stops copying a screen that no
 * longer changes (see crt_present). */

/* How much of the afterglow is left after one frame, and the frames it takes
 * to fade out entirely: 0.65 to the 13th of 255 is under one step. */
#define TRAIL_KEEP 0.65f
#define TRAIL_FRAMES 14

/* The afterglow, by its colours the right way round. The half step it loses
 * each frame lets it fade all the way out in eight bits. */
static const char *trail_fs =
	"precision mediump float;\n"
	"uniform sampler2D tex;\n"
	"uniform sampler2D prev;\n"
	"uniform float swap;\n"
	"uniform float keep;\n"
	"varying vec2 v;\n"
	"void main() {\n"
	"    vec3 now = texture2D(tex, v).rgb;\n"
	"    now = mix(now, now.bgr, swap);\n"
	"    vec3 was = texture2D(prev, v).rgb;\n"
	"    gl_FragColor = vec4(max(now, was * keep - 0.5 / 255.0), 1.0);\n"
	"}\n";

/* `foot` is how many PICO-8 rows one window pixel spans. */
static const char *circuit_fs =
	"#ifdef GL_FRAGMENT_PRECISION_HIGH\n"
	"precision highp float;\n"
	"#else\n"
	"precision mediump float;\n"
	"#endif\n"
	"uniform sampler2D tex;\n"
	"uniform sampler2D trail;\n"
	"uniform float swap;\n"
	"uniform float foot;\n"
	"uniform vec3 gain;\n"
	"varying vec2 v;\n"
	"const float SIZE = 128.0;\n"
	"const float SCAN = 0.25;\n"
	"const float THIN = 6.0;\n"
	"const float THRESHOLD = 0.09;\n"
	"const float RADIUS = 1.3;\n"
	"const float BLOOM = 0.28;\n"
	/* Red phosphor spreads further than green and blue. */
	"const vec3 HALO = vec3(1.0, 0.704, 0.593);\n"
	"const float TRAIL = 1.0;\n"
	"const float BRIGHT = 0.94;\n"
	"const float CONTRAST = 1.11;\n"
	"const float SATURATION = 1.35;\n"
	"const float GAMMA = 1.32;\n"
	"const float GLARE = 0.05;\n"
	"vec3 at(vec2 p) {\n"
	"    vec3 c = texture2D(tex, (clamp(floor(p), 0.0, SIZE - 1.0) + 0.5) / SIZE).rgb;\n"
	"    return mix(c, c.bgr, swap);\n"
	"}\n"
	/* How dark the line between two rows is at `y` rows. */
	"float line(float y) { return pow(0.5 + 0.5 * cos(y * 6.283185307), THIN); }\n"
	"void main() {\n"
	"    vec2 p = v * SIZE;\n"
	"    vec3 c = at(p);\n"
	/* Averaged over the window pixel, `foot` rows tall. */
	"    float q = foot * 0.25;\n"
	"    float l = 0.25 * (line(p.y - 1.5 * q) + line(p.y - 0.5 * q)\n"
	"            + line(p.y + 0.5 * q) + line(p.y + 1.5 * q));\n"
	"    vec3 k = c * (1.0 - SCAN * l);\n"
	/* The halo: what is bright, read at 16 points over a disc (golden angle). */
	"    vec3 halo = vec3(0.0);\n"
	"    for (int i = 0; i < 16; i++) {\n"
	"        float fi = float(i) + 0.5;\n"
	"        float a = fi * 2.39996;\n"
	"        float r = sqrt(fi / 16.0) * RADIUS;\n"
	"        halo += max(at(p + vec2(cos(a), -sin(a)) * r) - THRESHOLD, 0.0);\n"
	"    }\n"
	"    k += halo * (BLOOM / 16.0) * HALO;\n"
	"    k += max(texture2D(trail, v).rgb - c, 0.0) * TRAIL;\n"
	"    k *= BRIGHT;\n"
	"    k = (k - 0.5) * CONTRAST + 0.5;\n"
	"    k = mix(vec3(dot(k, vec3(0.299, 0.587, 0.114))), k, SATURATION);\n"
	"    k = pow(max(k, 0.0), vec3(1.0 / GAMMA));\n"
	"    vec2 e = v * 2.0 - 1.0;\n"
	"    float glare = smoothstep(0.9, 0.0, length(e - vec2(-0.6, -0.6)));\n"
	"    k += GLARE * glare * glare;\n"
	"    gl_FragColor = vec4(clamp(k, 0.0, 1.0) * gain, 1.0);\n"
	"}\n";

/* ---- Tube --------------------------------------------------------------- *
 *
 * After the CRT of Super Win the Game: CRTSim by J. Kyle Pittman, CC0
 * (github.com/MinorKeyGames/CRTSim), as slot's compositor draws it for
 * fake-08 (crates/slot-gfx/src/shaders.rs, GAME_FRAG mode 11, TUBE_FRAG and
 * TUBE_BLOOM_FRAG, and tube.rs): NTSC's colour fringes and a little
 * sharpening, a short afterglow that keeps red longest, a shadow mask, and
 * a gently bulging glass with its rim dimmed, lit from the top left, with a
 * soft bloom. The picture keeps all of PICO-8's pixels.
 *
 * The composite (fringes, sharpening, afterglow) is a 128x128 texture of its
 * own, made from the one before it once a frame, and its bloom a 48x48 one.
 * Like Circuit's afterglow it goes on by frames shown, not by screens PICO-8
 * changes, until the afterglow has faded out (see crt_present). */

/* Frames it takes the afterglow to fade out: red keeps 0.7 a frame, and
 * 0.7 to the 18th of 255 is under one step. */
#define TUBE_FRAMES 18
#define TUBE_BLOOM_SIZE 48
#define TUBE_MASK_W 64
#define TUBE_MASK_H 32

static const char *tube_comp_fs =
	"#ifdef GL_FRAGMENT_PRECISION_HIGH\n"
	"precision highp float;\n"
	"#else\n"
	"precision mediump float;\n"
	"#endif\n"
	"uniform sampler2D tex;\n"
	"uniform sampler2D prev;\n"
	"uniform float swap;\n"
	"uniform float parity;\n"
	"uniform float keep;\n"
	"varying vec2 v;\n"
	"const float SIZE = 128.0;\n"
	"const float SHARP = 0.8;\n"
	"const vec3 PERSIST = vec3(0.7, 0.525, 0.42);\n"
	"const float BLEED = 0.5;\n"
	"const float ARTIFACTS = 0.5;\n"
	"vec2 p;\n"
	/* `k` pixels across from this one, held to the screen. */
	"vec3 at(float k) {\n"
	"    vec2 a = vec2(clamp(p.x + k, 0.0, SIZE - 1.0), p.y);\n"
	"    vec3 c = texture2D(tex, (a + 0.5) / SIZE).rgb;\n"
	"    return mix(c, c.bgr, swap);\n"
	"}\n"
	"float luma(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }\n"
	/* The composite before, black beyond the screen. */
	"vec3 was(vec2 a) {\n"
	"    bool on = all(greaterThanEqual(a, vec2(0.0))) && all(lessThanEqual(a, vec2(1.0)));\n"
	"    return on ? texture2D(prev, a).rgb : vec3(0.0);\n"
	"}\n"
	"void main() {\n"
	"    p = floor(v * SIZE);\n"
	/* Where a pixel differs from its neighbours across, half of one of its
	 * colours (green, red, blue, along diagonals turning each frame) takes
	 * after them. */
	"    float k = mod(p.x - p.y + 1.0 - parity, 3.0);\n"
	"    vec3 fringe = k < 0.5 ? vec3(0.0, 1.0, 0.0) : (k < 1.5 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 0.0, 1.0));\n"
	"    vec3 cl = at(-1.0);\n"
	"    vec3 cc = at(0.0);\n"
	"    vec3 cr = at(1.0);\n"
	"    vec3 c = clamp(cc + ((cl - cc) + (cr - cc)) * fringe * ARTIFACTS, 0.0, 1.0);\n"
	"    float b = luma(c);\n"
	"    float ring = (2.0 * b - luma(cl) - luma(cr))\n"
	"        - 0.3162277 * (2.0 * b - luma(at(-2.0)) - luma(at(2.0)))\n"
	"        + 0.1 * (2.0 * b - luma(at(-3.0)) - luma(at(3.0)));\n"
	"    c = clamp(c + ring * SHARP * mix(vec3(1.0), fringe, ARTIFACTS), 0.0, 1.0);\n"
	/* The composite before, smeared across, keeps each colour at least
	 * that bright; the half step it loses each frame lets it fade all the
	 * way out in eight bits. */
	"    vec2 dx = vec2(1.0 / SIZE, 0.0);\n"
	"    vec3 w = was(v) + (was(v - dx) + was(v + dx)) * BLEED;\n"
	"    c = max(c, PERSIST * (keep / (1.0 + 2.0 * BLEED)) * w - 0.5 / 255.0);\n"
	"    gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0);\n"
	"}\n";

/* Seven reads over a small disc: down (`up` 0) from the composite into a
 * texture a half again bigger than the screen, at the shadow mask's mean
 * brightness and the tube's saturation, then across (`up` 1) that. */
static const char *tube_bloom_fs =
	"#ifdef GL_FRAGMENT_PRECISION_HIGH\n"
	"precision highp float;\n"
	"#else\n"
	"precision mediump float;\n"
	"#endif\n"
	"uniform sampler2D tex;\n"
	"uniform float up;\n"
	"varying vec2 v;\n"
	"const float SPREAD = 0.025;\n"
	"const float MARGIN = 1.5;\n"
	"const float MASK_MEAN = 0.86;\n"
	"const float SATUR = 1.35;\n"
	"vec2 disc(int i) {\n"
	"    if (i == 0) return vec2(0.0, 0.0);\n"
	"    if (i == 1) return vec2(0.0, 1.0);\n"
	"    if (i == 2) return vec2(0.0, -1.0);\n"
	"    if (i == 3) return vec2(-0.866025, 0.5);\n"
	"    if (i == 4) return vec2(-0.866025, -0.5);\n"
	"    if (i == 5) return vec2(0.866025, 0.5);\n"
	"    return vec2(0.866025, -0.5);\n"
	"}\n"
	"void main() {\n"
	"    vec3 s = vec3(0.0);\n"
	"    for (int i = 0; i < 7; i++) {\n"
	"        vec2 o = disc(i);\n"
	"        if (up > 0.5) {\n"
	"            s += texture2D(tex, v + o.yx * (SPREAD / MARGIN)).rgb;\n"
	"        } else {\n"
	"            vec2 a = (v - 0.5) * MARGIN + 0.5 + o * SPREAD;\n"
	"            bool on = all(greaterThanEqual(a, vec2(0.0))) && all(lessThanEqual(a, vec2(1.0)));\n"
	"            s += on ? texture2D(tex, a).rgb : vec3(0.0);\n"
	"        }\n"
	"    }\n"
	"    s /= 7.0;\n"
	"    if (up < 0.5) {\n"
	"        s *= MASK_MEAN;\n"
	"        s = mix(vec3(dot(s, vec3(0.299, 0.587, 0.114))), s, SATUR);\n"
	"    }\n"
	"    gl_FragColor = vec4(clamp(s, 0.0, 1.0), 1.0);\n"
	"}\n";

/* The tube: a sphere of RADIUS (the screen's half height is 1) seen from
 * CRTSim's camera, its corners rounded and its rim dimmed as CRTSim's
 * screen, all of it much flatter than CRTSim's own. `tex` is the composite,
 * `glow` its bloom, and `px` one window pixel across the screen. */
static const char *tube_fs =
	"#ifdef GL_FRAGMENT_PRECISION_HIGH\n"
	"precision highp float;\n"
	"#else\n"
	"precision mediump float;\n"
	"#endif\n"
	"uniform sampler2D tex;\n"
	"uniform sampler2D glow;\n"
	"uniform sampler2D mask;\n"
	"uniform float px;\n"
	"uniform vec3 gain;\n"
	"varying vec2 v;\n"
	"const float SIZE = 128.0;\n"
	"const float RADIUS = 16.0;\n"
	"const float VIEW = 7.595754;\n"
	"const float BARREL = -0.015;\n"
	"const float FIT = 1.003764;\n"
	"const float CORNER = 0.04;\n"
	"const float RIM = 40.0;\n"
	"const float DIMMING = 0.5;\n"
	"const float SATUR = 1.35;\n"
	"const float MASK = 0.45;\n"
	"const vec3 LIGHT = vec3(-10.0, -5.0, 10.0);\n"
	"const float MARGIN = 1.5;\n"
	"const float BLOOM = 0.25;\n"
	/* How far the tube bulges towards the camera at `q`. */
	"float depth(vec2 q) { return RADIUS - sqrt(RADIUS * RADIUS - dot(q, q)); }\n"
	"void main() {\n"
	/* Where the camera looks through the screen, then where it meets the
	 * bulging glass. */
	"    vec2 q = 1.0 - 2.0 * v;\n"
	"    vec2 p = q * (1.0 + depth(q) / VIEW);\n"
	"    p = q * (1.0 + depth(p) / VIEW);\n"
	"    vec2 s = 0.5 - 0.5 * p;\n"
	"    vec2 d = abs(s - 0.5) - (0.5 - CORNER);\n"
	"    float sd = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - CORNER;\n"
	"    float glass = 1.0 - smoothstep(-px, px, sd);\n"
	"    vec3 pos = vec3(depth(p), p);\n"
	"    vec3 n = normalize(vec3(pos.x - RADIUS, p));\n"
	"    vec3 cam = normalize(vec3(-VIEW, 0.0, 0.0) - pos);\n"
	"    vec3 l = normalize(LIGHT - pos);\n"
	"    vec3 lit = vec3(0.175, 0.15, 0.2) * clamp(dot(n, l), 0.0, 1.0) * 0.5;\n"
	"    lit += vec3(0.25) * pow(clamp(dot(n, normalize(l + cam)), 0.0, 1.0), 50.0) * 0.35;\n"
	"    float fres = 1.0 - dot(cam, n);\n"
	"    lit += vec3(0.45, 0.4, 0.5) * fres * fres;\n"
	/* The shadow mask lies on the glass; the picture behind it bends a
	 * little. */
	"    vec3 m = texture2D(mask, s * SIZE * vec2(0.5, 1.0)).rgb + MASK;\n"
	"    vec2 o = (s - 0.5) * FIT;\n"
	"    o = o + o * (BARREL * dot(o, o)) + 0.5;\n"
	"    bool shown = all(greaterThanEqual(o, vec2(0.0))) && all(lessThanEqual(o, vec2(1.0)));\n"
	"    vec3 e = shown ? texture2D(tex, o).rgb * m : vec3(0.0);\n"
	"    e = mix(vec3(dot(e, vec3(0.299, 0.587, 0.114))), e, SATUR);\n"
	"    vec3 k = (lit + e) * mix(1.0, 1.0 - 0.5 * exp(RIM * sd), DIMMING);\n"
	/* CRTSim's bloom raises its brightness to the power 2, keeping its
	 * colour. */
	"    vec3 b = texture2D(glow, (o - 0.5) / MARGIN + 0.5).rgb;\n"
	"    k += b * dot(b, vec3(0.299, 0.587, 0.114)) * BLOOM;\n"
	"    gl_FragColor = vec4(clamp(k, 0.0, 1.0) * glass * gain, 1.0);\n"
	"}\n";

static GLuint program(const char *vs, const char *fs)
{
	GLuint v = shader(GL_VERTEX_SHADER, vs), f = shader(GL_FRAGMENT_SHADER, fs);
	if (!v || !f)
		return 0;
	GLuint p = gl.CreateProgram();
	gl.AttachShader(p, v);
	gl.AttachShader(p, f);
	gl.BindAttribLocation(p, 0, "pos");
	gl.BindAttribLocation(p, 1, "uv");
	gl.LinkProgram(p);
	GLint ok = 0;
	gl.GetProgramiv(p, GL_LINK_STATUS, &ok);
	return ok ? p : 0;
}

static float tube_smooth(float e0, float e1, float x)
{
	float t = (x - e0) / (e1 - e0);
	t = t < 0.0f ? 0.0f : t > 1.0f ? 1.0f : t;
	return t * t * (3.0f - 2.0f * t);
}

static float tube_edge(float u, float half, float soft)
{
	return 1.0f - tube_smooth(half - soft, half + soft, u < 0.0f ? -u : u);
}

/* `u` brought within half a `span` of 0. */
static float tube_wrap(float u, float span)
{
	while (u >= span * 0.5f)
		u -= span;
	while (u < -span * 0.5f)
		u += span;
	return u;
}

/* CRTSim's shadow mask, one tile of it two pixels across and one down: in
 * each of two staggered rows a tall soft red, green and blue phosphor, as
 * crates/slot-gfx/src/tube.rs makes it. */
static void tube_mask_pixels(uint8_t *out)
{
	const float dark = 79.0f, peak[3] = { 255.0f, 226.0f, 255.0f };
	for (int y = 0; y < TUBE_MASK_H; y++) {
		for (int x = 0; x < TUBE_MASK_W; x++) {
			for (int c = 0; c < 3; c++) {
				float lit = 0.0f;
				for (int row = 0; row < 2; row++) {
					float cx = 16.0f / 3.0f + (float)c * 32.0f / 3.0f + 32.0f * (float)row;
					float cy = 16.0f + 16.0f * (float)row;
					float dx = tube_wrap((float)x + 0.5f - cx, 64.0f);
					float dy = tube_wrap((float)y + 0.5f - cy, 32.0f);
					float l = tube_edge(dx, 3.625f, 1.5f) * tube_edge(dy, 10.75f, 2.25f);
					if (l > lit)
						lit = l;
				}
				*out++ = (uint8_t)(dark + (peak[c] - dark) * lit + 0.5f);
			}
			*out++ = 255;
		}
	}
}

/* A texture `w` by `h` to draw into, and its framebuffer. */
static int target_texture(GLuint *tex, GLuint *fbo, int w, int h)
{
	gl.GenTextures(1, tex);
	gl.GenFramebuffers(1, fbo);
	gl.BindTexture(GL_TEXTURE_2D, *tex);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
	gl.TexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
	gl.BindFramebuffer(GL_FRAMEBUFFER, *fbo);
	gl.FramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, *tex, 0);
	return gl.CheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE;
}

/* Tube's programs, its composite and bloom, and its shadow mask. */
static int tube_set_up(void)
{
	crt.tube_comp = program(crt_vs, tube_comp_fs);
	crt.tube_bloom = program(crt_vs, tube_bloom_fs);
	crt.tube = program(crt_vs, tube_fs);
	if (!crt.tube_comp || !crt.tube_bloom || !crt.tube)
		return 0;
	crt.tube_comp_tex = gl.GetUniformLocation(crt.tube_comp, "tex");
	crt.tube_comp_prev = gl.GetUniformLocation(crt.tube_comp, "prev");
	crt.tube_comp_swap = gl.GetUniformLocation(crt.tube_comp, "swap");
	crt.tube_comp_parity = gl.GetUniformLocation(crt.tube_comp, "parity");
	crt.tube_comp_keep = gl.GetUniformLocation(crt.tube_comp, "keep");
	crt.tube_bloom_tex = gl.GetUniformLocation(crt.tube_bloom, "tex");
	crt.tube_bloom_up = gl.GetUniformLocation(crt.tube_bloom, "up");
	crt.tube_tex = gl.GetUniformLocation(crt.tube, "tex");
	crt.tube_glow = gl.GetUniformLocation(crt.tube, "glow");
	crt.tube_mask = gl.GetUniformLocation(crt.tube, "mask");
	crt.tube_px = gl.GetUniformLocation(crt.tube, "px");
	crt.tube_gain = gl.GetUniformLocation(crt.tube, "gain");
	for (int i = 0; i < 2; i++) {
		if (!target_texture(&crt.tube_gl[i], &crt.tube_fbo[i], CRT_SIZE, CRT_SIZE) ||
		    !target_texture(&crt.tube_glow_gl[i], &crt.tube_glow_fbo[i], TUBE_BLOOM_SIZE, TUBE_BLOOM_SIZE))
			return 0;
	}
	static uint8_t pixels[TUBE_MASK_W * TUBE_MASK_H * 4];
	tube_mask_pixels(pixels);
	gl.GenTextures(1, &crt.tube_mask_gl);
	gl.BindTexture(GL_TEXTURE_2D, crt.tube_mask_gl);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT);
	gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT);
	gl.PixelStorei(GL_UNPACK_ALIGNMENT, 4);
	gl.TexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, TUBE_MASK_W, TUBE_MASK_H, 0, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
	gl.GenerateMipmap(GL_TEXTURE_2D);
	return 1;
}

static int crt_set_up(void)
{
	if (!load_gl())
		return 0;
	crt.blur = program(crt_vs, crt_blur_fs);
	crt.final = program(crt_vs, crt_final_fs);
	crt.pixel = program(crt_vs, pixel_fs);
	crt.trail = program(crt_vs, trail_fs);
	crt.circuit = program(crt_vs, circuit_fs);
	if (!crt.blur || !crt.final || !crt.pixel || !crt.trail || !crt.circuit || !tube_set_up())
		return 0;
	crt.trail_tex = gl.GetUniformLocation(crt.trail, "tex");
	crt.trail_prev = gl.GetUniformLocation(crt.trail, "prev");
	crt.trail_swap = gl.GetUniformLocation(crt.trail, "swap");
	crt.trail_keep = gl.GetUniformLocation(crt.trail, "keep");
	crt.circuit_tex = gl.GetUniformLocation(crt.circuit, "tex");
	crt.circuit_trail = gl.GetUniformLocation(crt.circuit, "trail");
	crt.circuit_swap = gl.GetUniformLocation(crt.circuit, "swap");
	crt.circuit_foot = gl.GetUniformLocation(crt.circuit, "foot");
	crt.circuit_gain = gl.GetUniformLocation(crt.circuit, "gain");
	crt.pixel_tex = gl.GetUniformLocation(crt.pixel, "tex");
	crt.pixel_swap = gl.GetUniformLocation(crt.pixel, "swap");
	crt.pixel_look = gl.GetUniformLocation(crt.pixel, "look");
	crt.pixel_hp = gl.GetUniformLocation(crt.pixel, "hp");
	crt.pixel_gain = gl.GetUniformLocation(crt.pixel, "gain");
	crt.blur_tex = gl.GetUniformLocation(crt.blur, "tex");
	crt.blur_add = gl.GetUniformLocation(crt.blur, "add");
	crt.blur_step = gl.GetUniformLocation(crt.blur, "step");
	crt.blur_sigma = gl.GetUniformLocation(crt.blur, "sigma");
	crt.blur_pairs = gl.GetUniformLocation(crt.blur, "pairs");
	crt.blur_bright = gl.GetUniformLocation(crt.blur, "bright");
	crt.blur_swap = gl.GetUniformLocation(crt.blur, "swap");
	crt.blur_mix = gl.GetUniformLocation(crt.blur, "weigh");
	crt.blur_flip = gl.GetUniformLocation(crt.blur, "flip");
	crt.final_tex = gl.GetUniformLocation(crt.final, "tex");
	crt.final_glow = gl.GetUniformLocation(crt.final, "glow");
	crt.final_swap = gl.GetUniformLocation(crt.final, "swap");
	crt.final_foot = gl.GetUniformLocation(crt.final, "foot");
	crt.final_gain = gl.GetUniformLocation(crt.final, "gain");
	gl.GenTextures(4, crt.tex);
	gl.GenFramebuffers(4, crt.fbo);
	for (int i = 0; i < 4; i++) {
		gl.BindTexture(GL_TEXTURE_2D, crt.tex[i]);
		gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
		gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
		gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
		gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
		gl.TexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, CRT_SIZE, CRT_SIZE, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
		gl.BindFramebuffer(GL_FRAMEBUFFER, crt.fbo[i]);
		gl.FramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, crt.tex[i], 0);
		if (gl.CheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE)
			return 0;
	}
	gl.GenTextures(2, crt.trail_gl);
	gl.GenFramebuffers(2, crt.trail_fbo);
	for (int i = 0; i < 2; i++) {
		gl.BindTexture(GL_TEXTURE_2D, crt.trail_gl[i]);
		gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
		gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
		gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
		gl.TexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
		gl.TexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, CRT_SIZE, CRT_SIZE, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
		gl.BindFramebuffer(GL_FRAMEBUFFER, crt.trail_fbo[i]);
		gl.FramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, crt.trail_gl[i], 0);
		if (gl.CheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE)
			return 0;
	}
	if (!crt.probe)
		crt.probe = calloc(CRT_SIZE * CRT_SIZE, 4);
	return crt.probe != NULL;
}

/* PICO-8's 32 colours, as 0xRRGGBB. */
static const uint32_t pico8_colours[32] = {
	0x000000, 0x1d2b53, 0x7e2553, 0x008751, 0xab5236, 0x5f574f, 0xc2c3c7, 0xfff1e8,
	0xff004d, 0xffa300, 0xffec27, 0x00e436, 0x29adff, 0x83769c, 0xff77a8, 0xffccaa,
	0x291814, 0x111d35, 0x422136, 0x125359, 0x742f29, 0x49333b, 0xa28879, 0xf3ef7d,
	0xbe1250, 0xff6c24, 0xa8e72e, 0x00b543, 0x065ab5, 0x754665, 0xff6e59, 0xff9d81,
};

static int is_pico8_colour(uint32_t rgb)
{
	for (int i = 1; i < 32; i++)
		if (pico8_colours[i] == rgb)
			return 1;
	return 0;
}

/* SDL may keep the texture with red and blue swapped in GL and swap them
 * back as it draws. Read the screen back and see which way round PICO-8's
 * own colours come out. Runs with crt.fbo[0] bound. */
static void learn_swap(void)
{
	gl.FramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, crt.screen_gl, 0);
	if (gl.CheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE) {
		gl.PixelStorei(GL_PACK_ALIGNMENT, 4);
		gl.ReadPixels(0, 0, CRT_SIZE, CRT_SIZE, GL_RGBA, GL_UNSIGNED_BYTE, crt.probe);
		int straight = 0, swapped = 0;
		for (int i = 0; i < CRT_SIZE * CRT_SIZE; i++) {
			const uint8_t *b = (const uint8_t *)&crt.probe[i];
			uint32_t rgb = (uint32_t)b[0] << 16 | (uint32_t)b[1] << 8 | b[2];
			uint32_t bgr = (uint32_t)b[2] << 16 | (uint32_t)b[1] << 8 | b[0];
			straight += is_pico8_colour(rgb);
			swapped += is_pico8_colour(bgr);
		}
		if (straight + swapped > 256 && straight != swapped) {
			crt.swap = swapped > straight;
			fprintf(stderr, "slot: pico8: crt: colours %s (%d against %d)\n",
				crt.swap ? "swapped" : "straight", straight, swapped);
		}
	}
	gl.FramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, crt.tex[0], 0);
}

static void quad(GLfloat x0, GLfloat y0, GLfloat x1, GLfloat y1)
{
	/* pos x, y then uv s, t; t is 0 at the top row of PICO-8's screen. */
	GLfloat v[16] = {
		x0, y1, 0.0f, 0.0f,
		x1, y1, 1.0f, 0.0f,
		x0, y0, 0.0f, 1.0f,
		x1, y0, 1.0f, 1.0f,
	};
	gl.BindBuffer(GL_ARRAY_BUFFER, 0);
	gl.VertexAttribPointer(0, 2, GL_FLOAT, 0, 4 * sizeof(GLfloat), v);
	gl.VertexAttribPointer(1, 2, GL_FLOAT, 0, 4 * sizeof(GLfloat), v + 2);
	gl.EnableVertexAttribArray(0);
	gl.EnableVertexAttribArray(1);
	gl.DrawArrays(GL_TRIANGLE_STRIP, 0, 4);
}

/* Whether `texture` is PICO-8's screen: square, 128 pixels or a whole
 * multiple of it (PICO-8 can scale its screen up before it copies it), and
 * copied straight to the window. Says once why a copy is not. */
static int is_screen(void *renderer, void *texture, uint32_t *format, int *tw, int *th)
{
	static int (*query)(void *, uint32_t *, int *, int *, int *);
	static void *(*target)(void *);
	static int said[4][2], said_target;
	if (!query) {
		*(void **)&query = dlsym(RTLD_NEXT, "SDL_QueryTexture");
		*(void **)&target = dlsym(RTLD_NEXT, "SDL_GetRenderTarget");
	}
	int access = 0;
	if (!query || !target || query(texture, format, &access, tw, th))
		return 0;
	if (*tw != *th || *tw < CRT_SIZE || *tw % CRT_SIZE != 0 || *tw > 8 * CRT_SIZE) {
		/* The first few sizes, so a cursor's texture cannot hide the screen's. */
		for (int i = 0; i < 4; i++) {
			if (said[i][0] == *tw && said[i][1] == *th)
				break;
			if (said[i][0] == 0) {
				said[i][0] = *tw;
				said[i][1] = *th;
				fprintf(stderr, "slot: pico8: crt: passes over a %dx%d texture (format 0x%x)\n",
					*tw, *th, *format);
				break;
			}
		}
		return 0;
	}
	if (target(renderer)) {
		if (!said_target) {
			said_target = 1;
			fprintf(stderr, "slot: pico8: crt: PICO-8 copies its %dx%d screen into a texture, not the window\n",
				*tw, *th);
		}
		return 0;
	}
	return 1;
}

static int round_int(float f)
{
	return (int)(f < 0.0f ? f - 0.5f : f + 0.5f);
}

/* Where all of `texture` goes when `src` of it is copied to `dst`, as a dst
 * SDL_RenderCopy takes (inside the viewport, in the renderer's units). */
static int whole_rect(void *renderer, int tw, int th, const Rect *src, const Rect *dst, Rect *whole)
{
	static void (*viewport)(void *, Rect *);
	if (!viewport)
		*(void **)&viewport = dlsym(RTLD_NEXT, "SDL_RenderGetViewport");
	if (!viewport)
		return 0;
	Rect vp;
	viewport(renderer, &vp);
	Rect s = src ? *src : (Rect){ 0, 0, tw, th };
	Rect d = dst ? *dst : (Rect){ 0, 0, vp.w, vp.h };
	if (s.w <= 0 || s.h <= 0 || d.w <= 0 || d.h <= 0)
		return 0;
	float kx = (float)d.w / (float)s.w, ky = (float)d.h / (float)s.h;
	whole->x = round_int((float)d.x - (float)s.x * kx);
	whole->y = round_int((float)d.y - (float)s.y * ky);
	whole->w = round_int((float)tw * kx);
	whole->h = round_int((float)th * ky);
	return 1;
}

/* Draws `texture` (PICO-8's screen) the way SDL_RenderCopy would place it,
 * with `look` (SHADER_*). Returns 0 when it did not, so SDL draws it
 * instead. */
static int crt_copy(void *renderer, void *texture, const Rect *src, const Rect *dst, uint32_t look)
{
	static int (*query)(void *, uint32_t *, int *, int *, int *);
	static int (*bind)(void *, float *, float *);
	static int (*unbind)(void *);
	static void (*viewport)(void *, Rect *);
	static void (*scale)(void *, float *, float *);
	static int (*output_size)(void *, int *, int *);
	static void *(*target)(void *);
	static int (*flush)(void *);
	static int logged, said_unbound;
	if (crt.failed)
		return 0;
	if (!query) {
		*(void **)&query = dlsym(RTLD_NEXT, "SDL_QueryTexture");
		*(void **)&bind = dlsym(RTLD_NEXT, "SDL_GL_BindTexture");
		*(void **)&unbind = dlsym(RTLD_NEXT, "SDL_GL_UnbindTexture");
		*(void **)&viewport = dlsym(RTLD_NEXT, "SDL_RenderGetViewport");
		*(void **)&scale = dlsym(RTLD_NEXT, "SDL_RenderGetScale");
		*(void **)&output_size = dlsym(RTLD_NEXT, "SDL_GetRendererOutputSize");
		*(void **)&target = dlsym(RTLD_NEXT, "SDL_GetRenderTarget");
		*(void **)&flush = dlsym(RTLD_NEXT, "SDL_RenderFlush");
		if (!query || !bind || !unbind || !viewport || !scale || !output_size || !target) {
			crt.failed = 1;
			fprintf(stderr, "slot: pico8: crt: SDL lacks what it needs, no CRT\n");
			return 0;
		}
	}
	uint32_t format = 0;
	int tw = 0, th = 0;
	if (!is_screen(renderer, texture, &format, &tw, &th))
		return 0;
	int win_w = 0, win_h = 0;
	if (output_size(renderer, &win_w, &win_h) || win_w <= 0 || win_h <= 0)
		return 0;

	/* Where SDL would put the whole texture, in window pixels. */
	Rect vp;
	float sx = 1.0f, sy = 1.0f;
	viewport(renderer, &vp);
	scale(renderer, &sx, &sy);
	Rect s = src ? *src : (Rect){ 0, 0, tw, th };
	Rect d = dst ? *dst : (Rect){ 0, 0, vp.w, vp.h };
	if (s.w <= 0 || s.h <= 0 || d.w <= 0 || d.h <= 0)
		return 0;
	float kx = (float)d.w / (float)s.w, ky = (float)d.h / (float)s.h;
	float fx = ((float)vp.x + (float)d.x - (float)s.x * kx) * sx;
	float fy = ((float)vp.y + (float)d.y - (float)s.y * ky) * sy;
	float fw = (float)tw * kx * sx, fh = (float)th * ky * sy;

	struct saved_gl saved;
	if (!crt.ready) {
		if (!load_gl()) {
			crt.failed = 1;
			fprintf(stderr, "slot: pico8: crt: no GL, no CRT\n");
			return 0;
		}
		save_gl(&saved);
		int ok = crt_set_up();
		restore_gl(&saved);
		if (!ok) {
			crt.failed = 1;
			fprintf(stderr, "slot: pico8: crt: could not set up GL, no CRT\n");
			return 0;
		}
		crt.ready = 1;
	}
	save_gl(&saved);
	GLint unit1 = 0;
	gl.ActiveTexture(GL_TEXTURE1);
	gl.GetIntegerv(GL_TEXTURE_BINDING_2D, &unit1);
	gl.ActiveTexture(GL_TEXTURE0);
	if (texture != crt.screen) {
		/* SDL_GL_BindTexture binds it and tells SDL so; unbinding tells SDL
		 * nothing is bound, so it binds its own again when it next draws. */
		GLint name = 0;
		float bw = 0.0f, bh = 0.0f;
		if (bind(texture, &bw, &bh) == 0) {
			gl.GetIntegerv(GL_TEXTURE_BINDING_2D, &name);
			unbind(texture);
		}
		if (name == 0) {
			/* Not a texture of SDL's GL renderer: SDL draws it. */
			if (!said_unbound) {
				said_unbound = 1;
				fprintf(stderr, "slot: pico8: crt: could not bind PICO-8's screen, drawn plain\n");
			}
			restore_gl(&saved);
			return 0;
		}
		crt.screen = texture;
		crt.screen_gl = (GLuint)name;
		crt.swap = -1;
		crt.looked = 0;
		crt.blurred = 0;
		crt.upload_seen = 0;
		crt.trail_primed = 0;
		crt.tube_primed = 0;
	}
	if (!logged) {
		logged = 1;
		fprintf(stderr, "slot: pico8: crt: format 0x%x, %dx%d to %.1f,%.1f %.1fx%.1f of %dx%d\n",
			format, tw, th, fx, fy, fw, fh, win_w, win_h);
	}
	gl.Disable(GL_BLEND);
	gl.Disable(GL_SCISSOR_TEST);
	gl.Disable(GL_DEPTH_TEST);
	gl.Disable(GL_STENCIL_TEST);
	gl.Disable(GL_CULL_FACE);
	gl.ColorMask(1, 1, 1, 1);

	/* The glow, in four passes: the bright part blurred near across into
	 * tex[0] and down into tex[1]; that blurred wide across into tex[2], and
	 * down into tex[3] with the near glow added. Each pass draws its top row
	 * (t = 0) into the texture's last row, so tex[0] and tex[2] are upside
	 * down, and tex[1] and tex[3] the right way up again: the last pass reads
	 * tex[1] upside down to match tex[2].
	 *
	 * This runs before SDL's queued draws reach the window: the Mali draws a
	 * frame in tiles, and turning to another framebuffer once the window has
	 * draws pending would make it write the window out and read it back in.
	 * A screen PICO-8 has not changed since keeps its blur. */
	if (crt.swap < 0 && crt.looked < SWAP_TRIES && crt.copies % SWAP_EVERY == 0) {
		gl.BindFramebuffer(GL_FRAMEBUFFER, crt.fbo[0]);
		crt.looked++;
		learn_swap();
		if (crt.swap >= 0) {
			crt.blurred = 0;
			crt.trail_primed = 0;
			crt.tube_primed = 0;
		}
	}
	crt.copies++;
	float swap = crt.swap < 0 ? (format == SDL_ARGB8888 || format == SDL_XRGB8888) : (float)crt.swap;
	if (look == SHADER_CRT && (!crt.blurred || !crt.upload_seen || crt.blurred_at != crt.uploads)) {
		const float px = 1.0f / CRT_SIZE;
		const struct {
			GLuint src;
			float dx, dy, sigma, pairs, bright, swap, blur, add;
		} passes[4] = {
			{ crt.screen_gl, px, 0.0f, NEAR_SIGMA, 0.0f, 1.0f, swap, 1.0f, 0.0f },
			{ crt.tex[0], 0.0f, px, NEAR_SIGMA, 0.0f, 0.0f, 0.0f, 1.0f, 0.0f },
			{ crt.tex[1], px, 0.0f, WIDE_SIGMA, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f },
			{ crt.tex[2], 0.0f, px, WIDE_SIGMA, 1.0f, 0.0f, 0.0f, WIDE_GLOW, NEAR_GLOW },
		};
		gl.Viewport(0, 0, CRT_SIZE, CRT_SIZE);
		gl.UseProgram(crt.blur);
		gl.Uniform1i(crt.blur_tex, 0);
		gl.Uniform1i(crt.blur_add, 1);
		gl.Uniform1f(crt.blur_flip, 1.0f);
		for (int i = 0; i < 4; i++) {
			/* Never with tex[1] bound while it is drawn into. */
			gl.ActiveTexture(GL_TEXTURE1);
			gl.BindTexture(GL_TEXTURE_2D, i == 3 ? crt.tex[1] : 0);
			gl.ActiveTexture(GL_TEXTURE0);
			gl.BindFramebuffer(GL_FRAMEBUFFER, crt.fbo[i]);
			gl.BindTexture(GL_TEXTURE_2D, passes[i].src);
			gl.Uniform2f(crt.blur_step, passes[i].dx, passes[i].dy);
			gl.Uniform1f(crt.blur_sigma, passes[i].sigma);
			gl.Uniform1f(crt.blur_pairs, passes[i].pairs);
			gl.Uniform1f(crt.blur_bright, passes[i].bright);
			gl.Uniform1f(crt.blur_swap, passes[i].swap);
			gl.Uniform2f(crt.blur_mix, passes[i].blur, passes[i].add);
			quad(-1.0f, -1.0f, 1.0f, 1.0f);
		}
		crt.blurred = 1;
		crt.blurred_at = crt.uploads;
	}
	/* Circuit's afterglow takes in the screen once a frame, until it has
	 * faded out with no new screen to take in. Another look forgets it. */
	if (look != SHADER_CIRCUIT) {
		crt.trail_primed = 0;
	} else if (crt.trail_frame != ov.frame) {
		if (!crt.trail_primed || !crt.upload_seen || crt.trailed_at != crt.uploads)
			crt.fading = TRAIL_FRAMES;
		if (crt.fading > 0) {
			int next = 1 - crt.trail_shown;
			gl.Viewport(0, 0, CRT_SIZE, CRT_SIZE);
			gl.UseProgram(crt.trail);
			gl.Uniform1i(crt.trail_tex, 0);
			gl.Uniform1i(crt.trail_prev, 1);
			gl.Uniform1f(crt.trail_swap, swap);
			gl.Uniform1f(crt.trail_keep, crt.trail_primed ? TRAIL_KEEP : 0.0f);
			gl.ActiveTexture(GL_TEXTURE1);
			gl.BindTexture(GL_TEXTURE_2D, crt.trail_gl[crt.trail_shown]);
			gl.ActiveTexture(GL_TEXTURE0);
			gl.BindFramebuffer(GL_FRAMEBUFFER, crt.trail_fbo[next]);
			gl.BindTexture(GL_TEXTURE_2D, crt.screen_gl);
			/* The other way up from the glow's passes: its top row (t = 0)
			 * goes into the texture's first row, so the afterglow is the
			 * same way up as the screen. */
			quad(-1.0f, 1.0f, 1.0f, -1.0f);
			crt.trail_shown = next;
			crt.trail_primed = 1;
			crt.trailed_at = crt.uploads;
			crt.fading--;
		}
		crt.trail_frame = ov.frame;
	}
	/* Tube's composite takes in the screen once a frame, and its bloom is
	 * made from it, until the afterglow has faded out with no new screen to
	 * take in. Another look forgets it. */
	if (look != SHADER_TUBE) {
		crt.tube_primed = 0;
	} else if (!crt.tube_primed || crt.tube_frame != ov.frame) {
		if (!crt.tube_primed || !crt.upload_seen || crt.tubed_at != crt.uploads)
			crt.fading = TUBE_FRAMES;
		if (crt.fading > 0) {
			int next = 1 - crt.tube_shown;
			crt.tube_parity = !crt.tube_parity;
			gl.Viewport(0, 0, CRT_SIZE, CRT_SIZE);
			gl.UseProgram(crt.tube_comp);
			gl.Uniform1i(crt.tube_comp_tex, 0);
			gl.Uniform1i(crt.tube_comp_prev, 1);
			gl.Uniform1f(crt.tube_comp_swap, swap);
			gl.Uniform1f(crt.tube_comp_parity, (float)crt.tube_parity);
			gl.Uniform1f(crt.tube_comp_keep, crt.tube_primed ? 1.0f : 0.0f);
			gl.ActiveTexture(GL_TEXTURE1);
			gl.BindTexture(GL_TEXTURE_2D, crt.tube_gl[crt.tube_shown]);
			gl.ActiveTexture(GL_TEXTURE0);
			gl.BindFramebuffer(GL_FRAMEBUFFER, crt.tube_fbo[next]);
			gl.BindTexture(GL_TEXTURE_2D, crt.screen_gl);
			/* Each pass the same way up as the screen, as the afterglow. */
			quad(-1.0f, 1.0f, 1.0f, -1.0f);
			/* The bloom: down from the composite, then across that. */
			gl.ActiveTexture(GL_TEXTURE1);
			gl.BindTexture(GL_TEXTURE_2D, 0);
			gl.ActiveTexture(GL_TEXTURE0);
			gl.Viewport(0, 0, TUBE_BLOOM_SIZE, TUBE_BLOOM_SIZE);
			gl.UseProgram(crt.tube_bloom);
			gl.Uniform1i(crt.tube_bloom_tex, 0);
			for (int i = 0; i < 2; i++) {
				gl.BindFramebuffer(GL_FRAMEBUFFER, crt.tube_glow_fbo[i]);
				gl.BindTexture(GL_TEXTURE_2D, i == 0 ? crt.tube_gl[next] : crt.tube_glow_gl[0]);
				gl.Uniform1f(crt.tube_bloom_up, (float)i);
				quad(-1.0f, 1.0f, 1.0f, -1.0f);
			}
			crt.tube_shown = next;
			crt.tube_primed = 1;
			crt.tubed_at = crt.uploads;
			crt.fading--;
		}
		crt.tube_frame = ov.frame;
	}
	gl.ActiveTexture(GL_TEXTURE1);
	gl.BindTexture(GL_TEXTURE_2D, (GLuint)unit1);
	gl.ActiveTexture(GL_TEXTURE0);
	restore_gl(&saved);

	/* SDL batches draws: run what PICO-8 queued before this copy, then draw
	 * the screen over them. */
	if (flush)
		flush(renderer);
	save_gl(&saved);
	gl.ActiveTexture(GL_TEXTURE1);
	gl.GetIntegerv(GL_TEXTURE_BINDING_2D, &unit1);
	gl.ActiveTexture(GL_TEXTURE0);
	gl.Disable(GL_BLEND);
	gl.Disable(GL_SCISSOR_TEST);
	gl.Disable(GL_DEPTH_TEST);
	gl.Disable(GL_STENCIL_TEST);
	gl.Disable(GL_CULL_FACE);
	gl.ColorMask(1, 1, 1, 1);

	/* The screen itself, where SDL would have put it. */
	gl.BindFramebuffer(GL_FRAMEBUFFER, (GLuint)saved.framebuffer);
	gl.Viewport(0, 0, win_w, win_h);
	if (look == SHADER_TUBE && crt.tube_primed) {
		GLint unit2 = 0;
		gl.ActiveTexture(GL_TEXTURE2);
		gl.GetIntegerv(GL_TEXTURE_BINDING_2D, &unit2);
		gl.BindTexture(GL_TEXTURE_2D, crt.tube_mask_gl);
		gl.ActiveTexture(GL_TEXTURE1);
		gl.BindTexture(GL_TEXTURE_2D, crt.tube_glow_gl[1]);
		gl.ActiveTexture(GL_TEXTURE0);
		gl.BindTexture(GL_TEXTURE_2D, crt.tube_gl[crt.tube_shown]);
		gl.UseProgram(crt.tube);
		gl.Uniform1i(crt.tube_tex, 0);
		gl.Uniform1i(crt.tube_glow, 1);
		gl.Uniform1i(crt.tube_mask, 2);
		gl.Uniform1f(crt.tube_px, 1.0f / fw);
		gl.Uniform3f(crt.tube_gain, (float)hud->gain[0] / GAIN_ONE, (float)hud->gain[1] / GAIN_ONE,
			     (float)hud->gain[2] / GAIN_ONE);
		quad(fx / (float)win_w * 2.0f - 1.0f, 1.0f - (fy + fh) / (float)win_h * 2.0f,
		     (fx + fw) / (float)win_w * 2.0f - 1.0f, 1.0f - fy / (float)win_h * 2.0f);
		gl.ActiveTexture(GL_TEXTURE2);
		gl.BindTexture(GL_TEXTURE_2D, (GLuint)unit2);
		gl.ActiveTexture(GL_TEXTURE1);
		gl.BindTexture(GL_TEXTURE_2D, (GLuint)unit1);
		gl.ActiveTexture(GL_TEXTURE0);
		restore_gl(&saved);
		return 1;
	}
	if (look == SHADER_CIRCUIT) {
		gl.UseProgram(crt.circuit);
		gl.Uniform1i(crt.circuit_tex, 0);
		gl.Uniform1i(crt.circuit_trail, 1);
		gl.Uniform1f(crt.circuit_swap, swap);
		gl.Uniform1f(crt.circuit_foot, (float)CRT_SIZE / fh);
		gl.Uniform3f(crt.circuit_gain, (float)hud->gain[0] / GAIN_ONE, (float)hud->gain[1] / GAIN_ONE,
			     (float)hud->gain[2] / GAIN_ONE);
		gl.ActiveTexture(GL_TEXTURE1);
		gl.BindTexture(GL_TEXTURE_2D, crt.trail_primed ? crt.trail_gl[crt.trail_shown] : crt.screen_gl);
		gl.ActiveTexture(GL_TEXTURE0);
		gl.BindTexture(GL_TEXTURE_2D, crt.screen_gl);
		quad(fx / (float)win_w * 2.0f - 1.0f, 1.0f - (fy + fh) / (float)win_h * 2.0f,
		     (fx + fw) / (float)win_w * 2.0f - 1.0f, 1.0f - fy / (float)win_h * 2.0f);
		gl.ActiveTexture(GL_TEXTURE1);
		gl.BindTexture(GL_TEXTURE_2D, (GLuint)unit1);
		gl.ActiveTexture(GL_TEXTURE0);
		restore_gl(&saved);
		return 1;
	}
	if (look != SHADER_CRT) {
		gl.UseProgram(crt.pixel);
		gl.Uniform1i(crt.pixel_tex, 0);
		gl.Uniform1f(crt.pixel_swap, swap);
		gl.Uniform1f(crt.pixel_look, look == SHADER_GLASS ? 3.0f : look == SHADER_SHIMMERLESS ? 2.0f : 1.0f);
		gl.Uniform2f(crt.pixel_hp, 0.5f * CRT_SIZE / fw, 0.5f * CRT_SIZE / fh);
		gl.Uniform3f(crt.pixel_gain, (float)hud->gain[0] / GAIN_ONE, (float)hud->gain[1] / GAIN_ONE,
			     (float)hud->gain[2] / GAIN_ONE);
		gl.BindTexture(GL_TEXTURE_2D, crt.screen_gl);
		quad(fx / (float)win_w * 2.0f - 1.0f, 1.0f - (fy + fh) / (float)win_h * 2.0f,
		     (fx + fw) / (float)win_w * 2.0f - 1.0f, 1.0f - fy / (float)win_h * 2.0f);
		gl.ActiveTexture(GL_TEXTURE1);
		gl.BindTexture(GL_TEXTURE_2D, (GLuint)unit1);
		gl.ActiveTexture(GL_TEXTURE0);
		restore_gl(&saved);
		return 1;
	}
	gl.UseProgram(crt.final);
	gl.Uniform1i(crt.final_tex, 0);
	gl.Uniform1i(crt.final_glow, 1);
	gl.Uniform1f(crt.final_swap, swap);
	gl.Uniform1f(crt.final_foot, (float)CRT_SIZE / fh);
	gl.Uniform3f(crt.final_gain, (float)hud->gain[0] / GAIN_ONE, (float)hud->gain[1] / GAIN_ONE,
		     (float)hud->gain[2] / GAIN_ONE);
	gl.ActiveTexture(GL_TEXTURE1);
	gl.BindTexture(GL_TEXTURE_2D, crt.tex[3]);
	gl.ActiveTexture(GL_TEXTURE0);
	gl.BindTexture(GL_TEXTURE_2D, crt.screen_gl);
	quad(fx / (float)win_w * 2.0f - 1.0f, 1.0f - (fy + fh) / (float)win_h * 2.0f,
	     (fx + fw) / (float)win_w * 2.0f - 1.0f, 1.0f - fy / (float)win_h * 2.0f);

	gl.ActiveTexture(GL_TEXTURE1);
	gl.BindTexture(GL_TEXTURE_2D, (GLuint)unit1);
	gl.ActiveTexture(GL_TEXTURE0);
	restore_gl(&saved);
	return 1;
}

/* ---- PICO-8's screen, for slot's menu ----------------------------------- *
 *
 * slot stops PICO-8 to show its menu over the last frame, and the look can
 * change there. The shim cannot draw while PICO-8 is stopped, so it keeps
 * PICO-8's screen in the shared file as it goes into the texture, and where
 * the texture goes in the window, and slot draws it again with the new
 * look itself. */

/* Where red, green and blue are in a pixel of a 32-bit SDL format, by
 * byte in memory (little-endian); 0 for a format it does not know. */
static int byte_order(uint32_t format, int *r, int *g, int *b)
{
	switch (format) {
	case 0x16362004u: /* ARGB8888 */
	case 0x16161804u: /* XRGB8888 */
		*r = 2, *g = 1, *b = 0;
		return 1;
	case 0x16762004u: /* ABGR8888 */
	case 0x16561804u: /* XBGR8888 */
		*r = 0, *g = 1, *b = 2;
		return 1;
	case 0x16462004u: /* RGBA8888 */
	case 0x16261804u: /* RGBX8888 */
		*r = 3, *g = 2, *b = 1;
		return 1;
	case 0x16862004u: /* BGRA8888 */
	case 0x16661804u: /* BGRX8888 */
		*r = 1, *g = 2, *b = 3;
		return 1;
	}
	return 0;
}

/* `pixels` (rows `pitch` bytes apart) went into `rect` of `texture`, or all
 * of it: when that is PICO-8's screen, copy what it holds of the screen
 * into the file, one texel for each PICO-8 pixel. */
static void keep_screen(void *texture, const Rect *rect, const void *pixels, int pitch)
{
	static int (*query)(void *, uint32_t *, int *, int *, int *);
	static int said;
	if (!texture || !pixels || !shared() || !hud_takes_screen)
		return;
	/* Once PICO-8 has copied its screen to the window, only that texture. */
	if (crt.last && texture != crt.last)
		return;
	if (!query)
		*(void **)&query = dlsym(RTLD_NEXT, "SDL_QueryTexture");
	uint32_t format = 0;
	int access = 0, tw = 0, th = 0;
	if (!query || query(texture, &format, &access, &tw, &th))
		return;
	if (tw != th || tw < SCREEN_SIDE || tw % SCREEN_SIDE != 0 || tw > 8 * SCREEN_SIDE)
		return;
	int ro, go, bo;
	if (!byte_order(format, &ro, &go, &bo)) {
		if (!said) {
			said = 1;
			fprintf(stderr, "slot: pico8: screen: format 0x%x, not kept for the menu\n", format);
		}
		return;
	}
	Rect r = rect ? *rect : (Rect){ 0, 0, tw, th };
	int k = tw / SCREEN_SIDE;
	uint8_t *out = (uint8_t *)hud + SCREEN_AT;
	hud->screen_seq = hud->screen_seq + 1;
	__sync_synchronize();
	for (int y = 0; y < SCREEN_SIDE; y++) {
		int ty = y * k + k / 2;
		if (ty < r.y || ty >= r.y + r.h)
			continue;
		const uint8_t *row = (const uint8_t *)pixels + (size_t)(ty - r.y) * (size_t)pitch;
		uint8_t *o = out + (size_t)y * SCREEN_SIDE * 4;
		for (int x = 0; x < SCREEN_SIDE; x++) {
			int tx = x * k + k / 2;
			if (tx < r.x || tx >= r.x + r.w)
				continue;
			const uint8_t *p = row + (size_t)(tx - r.x) * 4;
			o[x * 4 + 0] = p[ro];
			o[x * 4 + 1] = p[go];
			o[x * 4 + 2] = p[bo];
			o[x * 4 + 3] = 0xff;
		}
	}
	__sync_synchronize();
	hud->screen_seq = hud->screen_seq + 1;
}

/* Where all of PICO-8's screen goes in the window, `whole` being where it
 * goes in the renderer's units (whole_rect), for slot's menu. */
static void keep_place(void *renderer, const Rect *whole)
{
	static void (*viewport)(void *, Rect *);
	static void (*scale)(void *, float *, float *);
	if (!hud_takes_screen)
		return;
	if (!viewport) {
		*(void **)&viewport = dlsym(RTLD_NEXT, "SDL_RenderGetViewport");
		*(void **)&scale = dlsym(RTLD_NEXT, "SDL_RenderGetScale");
	}
	if (!viewport || !scale)
		return;
	Rect vp;
	float sx = 1.0f, sy = 1.0f;
	viewport(renderer, &vp);
	scale(renderer, &sx, &sy);
	hud->screen_place[0] = round_int(((float)vp.x + (float)whole->x) * sx);
	hud->screen_place[1] = round_int(((float)vp.y + (float)whole->y) * sy);
	hud->screen_place[2] = round_int((float)whole->w * sx);
	hud->screen_place[3] = round_int((float)whole->h * sy);
}

/* PICO-8 puts its screen in its texture one of these two ways. Either tells
 * the CRT look the screen changed, so it blurs it again, and keeps the
 * screen for slot's menu. */
int SDL_UpdateTexture(void *texture, const void *rect, const void *pixels, int pitch)
{
	static int (*real)(void *, const void *, const void *, int);
	if (!real)
		*(void **)&real = dlsym(RTLD_NEXT, "SDL_UpdateTexture");
	if (!real)
		return -1;
	int r = real(texture, rect, pixels, pitch);
	if (r == 0)
		keep_screen(texture, (const Rect *)rect, pixels, pitch);
	crt_uploaded(texture);
	return r;
}

/* What PICO-8 locked last, to keep once it unlocks it. */
static struct {
	void *texture;
	void *pixels;
	int pitch;
	int part;
	Rect rect;
} locked;

int SDL_LockTexture(void *texture, const void *rect, void **pixels, int *pitch)
{
	static int (*real)(void *, const void *, void **, int *);
	if (!real)
		*(void **)&real = dlsym(RTLD_NEXT, "SDL_LockTexture");
	if (!real)
		return -1;
	int r = real(texture, rect, pixels, pitch);
	locked.texture = NULL;
	if (r == 0 && pixels && *pixels && pitch) {
		locked.texture = texture;
		locked.pixels = *pixels;
		locked.pitch = *pitch;
		locked.part = rect != NULL;
		if (rect)
			locked.rect = *(const Rect *)rect;
	}
	return r;
}

void SDL_UnlockTexture(void *texture)
{
	static void (*real)(void *);
	if (!real)
		*(void **)&real = dlsym(RTLD_NEXT, "SDL_UnlockTexture");
	/* Before SDL takes the pixels: they are only PICO-8's while locked. */
	if (texture && texture == locked.texture)
		keep_screen(texture, locked.part ? &locked.rect : NULL, locked.pixels, locked.pitch);
	locked.texture = NULL;
	if (real)
		real(texture);
	crt_uploaded(texture);
}

/* The shim knows PICO-8's screen by its SDL texture and that texture's GL
 * name. Once SDL lets go of it, a texture SDL makes later can come at the
 * same address and GL can hand out the same name, so forget it: the shim
 * would otherwise draw from a texture that is gone, or from one that only
 * looks like the old. */
static void forget_texture(void *texture)
{
	if (!texture)
		return;
	if (texture == crt.screen) {
		crt.screen = NULL;
		crt.screen_gl = 0;
		crt.blurred = 0;
		crt.upload_seen = 0;
		crt.trail_primed = 0;
		crt.tube_primed = 0;
	}
	if (texture == crt.last) {
		crt.last = NULL;
		crt.redraw = 0;
		crt.fading = 0;
	}
	if (texture == locked.texture)
		locked.texture = NULL;
}

void SDL_DestroyTexture(void *texture)
{
	static void (*real)(void *);
	if (!real)
		*(void **)&real = dlsym(RTLD_NEXT, "SDL_DestroyTexture");
	forget_texture(texture);
	if (real)
		real(texture);
}

/* SDL destroys a renderer's textures itself, without SDL_DestroyTexture,
 * and its GL context with them, so whatever the shim made in that context
 * is gone too: set it up again in the next one. */
void SDL_DestroyRenderer(void *renderer)
{
	static void (*real)(void *);
	if (!real)
		*(void **)&real = dlsym(RTLD_NEXT, "SDL_DestroyRenderer");
	forget_texture(crt.screen);
	forget_texture(crt.last);
	locked.texture = NULL;
	crt.ready = 0;
	ov.ready = 0;
	ov.have_clean = 0;
	ov.restoring = 0;
	for (int i = 0; i < HISTORY; i++)
		ov.history[i].frame = -1;
	if (real)
		real(renderer);
}

/* Whether the shim draws PICO-8's screen with `look` itself. */
static int drawn_by_shim(uint32_t look)
{
	return look == SHADER_CRT || look == SHADER_GRID || look == SHADER_SHIMMERLESS || look == SHADER_GLASS ||
	       look == SHADER_CIRCUIT || look == SHADER_TUBE;
}

/* What SDL_RenderCopy does without the CRT look: tinted by slot's blue
 * light and dim gain, as slot's compositor tints its frames. */
static int plain_copy(void *renderer, void *texture, const void *src, const void *dst)
{
	static int (*real)(void *, void *, const void *, const void *);
	static int (*color_mod)(void *, uint8_t, uint8_t, uint8_t);
	static int logged;
	if (!real) {
		*(void **)&real = dlsym(RTLD_NEXT, "SDL_RenderCopy");
		*(void **)&color_mod = dlsym(RTLD_NEXT, "SDL_SetTextureColorMod");
	}
	if (!real)
		return -1;
	if (shared() && color_mod && texture) {
		uint8_t r = gain8(0), g = gain8(1), b = gain8(2);
		color_mod(texture, r, g, b);
		if (!logged) {
			logged = 1;
			fprintf(stderr, "slot: pico8: tint %u %u %u, copies %s to %s\n", r, g, b,
				src ? "part" : "all", dst ? "a rect" : "the window");
		}
	}
	return real(renderer, texture, src, dst);
}

/* PICO-8 draws its screen with SDL_RenderCopy: tint it, or draw it with the
 * CRT look when slot's PICO-8 shader is CRT. Either way, keep where the
 * whole screen goes, for when the look changes. */
int SDL_RenderCopy(void *renderer, void *texture, const void *src, const void *dst)
{
	if (texture && shared()) {
		uint32_t format = 0;
		int tw = 0, th = 0;
		Rect whole;
		if (is_screen(renderer, texture, &format, &tw, &th) &&
		    whole_rect(renderer, tw, th, (const Rect *)src, (const Rect *)dst, &whole)) {
			crt.last = texture;
			crt.whole = whole;
			keep_place(renderer, &whole);
		}
		uint32_t look = hud->shader;
		if (drawn_by_shim(look) && crt_copy(renderer, texture, (const Rect *)src, (const Rect *)dst, look))
			return 0;
	}
	return plain_copy(renderer, texture, src, dst);
}

/* PICO-8 only redraws what changes, so after the look changes (in slot's
 * menu, say) the rest of its screen would keep the old one. Draw the whole
 * screen again with the new look, for as many frames as the window keeps
 * buffers, before the frame is shown. */
static void crt_present(void *renderer)
{
	uint32_t as = drawn_by_shim(hud->shader) ? hud->shader : SHADER_OFF;
	if (crt.drawn_as < 0)
		crt.drawn_as = (int)as;
	if ((int)as != crt.drawn_as) {
		crt.drawn_as = (int)as;
		crt.redraw = HISTORY;
		fprintf(stderr, "slot: pico8: crt: shader %u\n", as);
	}
	/* Circuit's and Tube's afterglow fade out frame by frame, also when
	 * PICO-8 did not copy its screen this frame: draw it again until it
	 * has. */
	long took = as == SHADER_TUBE ? crt.tube_frame : crt.trail_frame;
	if (crt.redraw <= 0 && (as == SHADER_CIRCUIT || as == SHADER_TUBE) && crt.last && crt.fading > 0 &&
	    took != ov.frame) {
		if (!crt_copy(renderer, crt.last, NULL, &crt.whole, as))
			plain_copy(renderer, crt.last, NULL, &crt.whole);
		return;
	}
	if (crt.redraw <= 0 || !crt.last)
		return;
	crt.redraw--;
	if (as != SHADER_OFF && crt_copy(renderer, crt.last, NULL, &crt.whole, as))
		return;
	plain_copy(renderer, crt.last, NULL, &crt.whole);
}

void SDL_RenderPresent(void *renderer)
{
	static void (*real)(void *);
	static int (*flush)(void *);
	if (!real) {
		*(void **)&real = dlsym(RTLD_NEXT, "SDL_RenderPresent");
		*(void **)&flush = dlsym(RTLD_NEXT, "SDL_RenderFlush");
	}
	if (!real)
		return;
	if (shared())
		crt_present(renderer);
	if (shared() && !ov.failed && (hud->shown || ov.restoring > 0)) {
		/* SDL batches PICO-8's draws until it presents: run them first,
		 * so the strip goes over this frame and not under it. */
		if (flush)
			flush(renderer);
		overlay(renderer);
	}
	ov.frame++;
	real(renderer);
}
