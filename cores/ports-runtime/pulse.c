/*
 * libpulse.so.0 for ports on BaseOS, which has no PulseAudio.
 *
 * Ports and the libraries they bring link it for a PulseAudio they may
 * never use: sonic2013, libmikmod; fluidsynth, which SDL_mixer brings
 * along, wants pa_strerror; an SDL2 built against PulseAudio wants the
 * functions below. A program linked with -z now, or one that does call
 * them, needs every one of them there, or it stops with a symbol lookup
 * error before it gets to ALSA. So they are, as PulseAudio's at its
 * symbol version PULSE_0 (pulse.map), and each fails as PulseAudio does
 * when no server answers: what would be made is NULL, what would connect
 * fails, and a context or stream that does not exist says it has failed.
 * The few helpers that need no server do what PulseAudio's do.
 *
 * The functions are SDL2's (2.30 and 2.32), fluidsynth's, libao's and
 * libmikmod's (pulse_simple.c has the simple API). A program that looks
 * up all of SDL2's with dlopen finds them, starts PulseAudio, sees
 * pa_threaded_mainloop_new fail and goes on to ALSA, as it would with no
 * server running.
 */
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

/* pa_error_code_t, pa_context_state_t, pa_stream_state_t and
 * pa_operation_state_t, as PulseAudio's <pulse/def.h> numbers them. */
#define PA_ERR_CONNECTIONREFUSED 6
#define PA_CONTEXT_FAILED 5
#define PA_STREAM_FAILED 3
#define PA_OPERATION_CANCELLED 2

/* pa_channel_map, as <pulse/channelmap.h> lays it out. */
#define PA_CHANNELS_MAX 32
#define PA_CHANNEL_POSITION_INVALID (-1)
typedef struct {
	uint8_t channels;
	int map[PA_CHANNELS_MAX];
} channel_map;

const char *pa_strerror(int error)
{
	(void)error;
	return "PulseAudio is not on this system";
}

/* Old enough that nothing takes it for a PulseAudio with features to try. */
const char *pa_get_library_version(void)
{
	return "0.0.0";
}

/* ---- what needs no server ------------------------------------------------ */

void *pa_xmalloc(size_t size)
{
	void *p = malloc(size ? size : 1);
	if (!p)
		abort();
	return p;
}

void pa_xfree(void *p)
{
	free(p);
}

char *pa_get_binary_name(char *s, size_t l)
{
	(void)s;
	(void)l;
	return NULL;
}

const char *pa_path_get_filename(const char *p)
{
	const char *slash;
	if (!p)
		return NULL;
	slash = strrchr(p, '/');
	return slash ? slash + 1 : p;
}

void *pa_channel_map_init(void *m)
{
	channel_map *map = m;
	map->channels = 0;
	for (int i = 0; i < PA_CHANNELS_MAX; i++)
		map->map[i] = PA_CHANNEL_POSITION_INVALID;
	return m;
}

void *pa_channel_map_init_auto(void *m, unsigned channels, int def)
{
	(void)m;
	(void)channels;
	(void)def;
	return NULL;
}

/* ---- the main loop --------------------------------------------------------- */

void *pa_threaded_mainloop_new(void)
{
	return NULL;
}

void pa_threaded_mainloop_free(void *m)
{
	(void)m;
}

int pa_threaded_mainloop_start(void *m)
{
	(void)m;
	return -1;
}

void pa_threaded_mainloop_stop(void *m)
{
	(void)m;
}

void pa_threaded_mainloop_lock(void *m)
{
	(void)m;
}

void pa_threaded_mainloop_unlock(void *m)
{
	(void)m;
}

void pa_threaded_mainloop_wait(void *m)
{
	(void)m;
}

void pa_threaded_mainloop_signal(void *m, int wait_for_accept)
{
	(void)m;
	(void)wait_for_accept;
}

void *pa_threaded_mainloop_get_api(void *m)
{
	(void)m;
	return NULL;
}

void pa_threaded_mainloop_set_name(void *m, const char *name)
{
	(void)m;
	(void)name;
}

/* ---- the context ----------------------------------------------------------- */

void *pa_context_new(void *api, const char *name)
{
	(void)api;
	(void)name;
	return NULL;
}

void pa_context_unref(void *c)
{
	(void)c;
}

int pa_context_connect(void *c, const char *server, int flags, const void *api)
{
	(void)c;
	(void)server;
	(void)flags;
	(void)api;
	return -PA_ERR_CONNECTIONREFUSED;
}

void pa_context_disconnect(void *c)
{
	(void)c;
}

int pa_context_get_state(void *c)
{
	(void)c;
	return PA_CONTEXT_FAILED;
}

int pa_context_errno(void *c)
{
	(void)c;
	return PA_ERR_CONNECTIONREFUSED;
}

void pa_context_set_state_callback(void *c, void *cb, void *userdata)
{
	(void)c;
	(void)cb;
	(void)userdata;
}

void pa_context_set_subscribe_callback(void *c, void *cb, void *userdata)
{
	(void)c;
	(void)cb;
	(void)userdata;
}

/* Every pa_operation is NULL: none can start without a server. */
void *pa_context_subscribe(void *c, int mask, void *cb, void *userdata)
{
	(void)c;
	(void)mask;
	(void)cb;
	(void)userdata;
	return NULL;
}

void *pa_context_get_server_info(void *c, void *cb, void *userdata)
{
	(void)c;
	(void)cb;
	(void)userdata;
	return NULL;
}

void *pa_context_get_sink_info_list(void *c, void *cb, void *userdata)
{
	(void)c;
	(void)cb;
	(void)userdata;
	return NULL;
}

void *pa_context_get_source_info_list(void *c, void *cb, void *userdata)
{
	(void)c;
	(void)cb;
	(void)userdata;
	return NULL;
}

void *pa_context_get_sink_info_by_index(void *c, uint32_t idx, void *cb, void *userdata)
{
	(void)c;
	(void)idx;
	(void)cb;
	(void)userdata;
	return NULL;
}

void *pa_context_get_source_info_by_index(void *c, uint32_t idx, void *cb, void *userdata)
{
	(void)c;
	(void)idx;
	(void)cb;
	(void)userdata;
	return NULL;
}

int pa_operation_get_state(void *o)
{
	(void)o;
	return PA_OPERATION_CANCELLED;
}

void pa_operation_cancel(void *o)
{
	(void)o;
}

void pa_operation_unref(void *o)
{
	(void)o;
}

/* ---- streams --------------------------------------------------------------- */

void *pa_stream_new(void *c, const char *name, const void *ss, const void *map)
{
	(void)c;
	(void)name;
	(void)ss;
	(void)map;
	return NULL;
}

void pa_stream_unref(void *s)
{
	(void)s;
}

int pa_stream_connect_playback(void *s, const char *dev, const void *attr, int flags,
			       const void *volume, void *sync_stream)
{
	(void)s;
	(void)dev;
	(void)attr;
	(void)flags;
	(void)volume;
	(void)sync_stream;
	return -PA_ERR_CONNECTIONREFUSED;
}

int pa_stream_connect_record(void *s, const char *dev, const void *attr, int flags)
{
	(void)s;
	(void)dev;
	(void)attr;
	(void)flags;
	return -PA_ERR_CONNECTIONREFUSED;
}

int pa_stream_disconnect(void *s)
{
	(void)s;
	return -PA_ERR_CONNECTIONREFUSED;
}

int pa_stream_get_state(void *s)
{
	(void)s;
	return PA_STREAM_FAILED;
}

void pa_stream_set_state_callback(void *s, void *cb, void *userdata)
{
	(void)s;
	(void)cb;
	(void)userdata;
}

void pa_stream_set_write_callback(void *s, void *cb, void *userdata)
{
	(void)s;
	(void)cb;
	(void)userdata;
}

void pa_stream_set_read_callback(void *s, void *cb, void *userdata)
{
	(void)s;
	(void)cb;
	(void)userdata;
}

size_t pa_stream_writable_size(void *s)
{
	(void)s;
	return (size_t)-1;
}

size_t pa_stream_readable_size(void *s)
{
	(void)s;
	return (size_t)-1;
}

int pa_stream_write(void *s, const void *data, size_t bytes, void *free_cb, int64_t offset, int seek)
{
	(void)s;
	(void)data;
	(void)bytes;
	(void)free_cb;
	(void)offset;
	(void)seek;
	return -PA_ERR_CONNECTIONREFUSED;
}

int pa_stream_peek(void *s, const void **data, size_t *bytes)
{
	(void)s;
	if (data)
		*data = NULL;
	if (bytes)
		*bytes = 0;
	return -PA_ERR_CONNECTIONREFUSED;
}

int pa_stream_drop(void *s)
{
	(void)s;
	return -PA_ERR_CONNECTIONREFUSED;
}

void *pa_stream_drain(void *s, void *cb, void *userdata)
{
	(void)s;
	(void)cb;
	(void)userdata;
	return NULL;
}

void *pa_stream_flush(void *s, void *cb, void *userdata)
{
	(void)s;
	(void)cb;
	(void)userdata;
	return NULL;
}
