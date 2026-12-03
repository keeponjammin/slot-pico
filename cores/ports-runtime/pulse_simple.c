/*
 * libpulse-simple.so.0 for ports on BaseOS, which has no PulseAudio.
 *
 * Some ports link it without using it: fluidsynth, which SDL_mixer brings
 * along, binds pa_simple_* at version PULSE_0 when it loads, libmikmod
 * wants pa_simple_flush too, and libao pa_simple_get_latency. Asking for a
 * PulseAudio stream fails here, so a port that tries falls back to ALSA.
 * Built with pulse.map for the symbol versions; pulse.c is libpulse.
 */
#include <stddef.h>
#include <stdint.h>

void *pa_simple_new(const char *server, const char *name, int dir, const char *dev,
		    const char *stream, const void *ss, const void *map, const void *attr,
		    int *error)
{
	(void)server;
	(void)name;
	(void)dir;
	(void)dev;
	(void)stream;
	(void)ss;
	(void)map;
	(void)attr;
	if (error)
		*error = 1;
	return NULL;
}

int pa_simple_write(void *s, const void *data, size_t bytes, int *error)
{
	(void)s;
	(void)data;
	(void)bytes;
	if (error)
		*error = 1;
	return -1;
}

int pa_simple_drain(void *s, int *error)
{
	(void)s;
	if (error)
		*error = 1;
	return -1;
}

void pa_simple_free(void *s)
{
	(void)s;
}

int pa_simple_read(void *s, void *data, size_t bytes, int *error)
{
	(void)s;
	(void)data;
	(void)bytes;
	if (error)
		*error = 1;
	return -1;
}

int pa_simple_flush(void *s, int *error)
{
	(void)s;
	if (error)
		*error = 1;
	return -1;
}

/* pa_usec_t, PulseAudio's microseconds, is 64 bits; (pa_usec_t)-1 is its
 * failure. */
uint64_t pa_simple_get_latency(void *s, int *error)
{
	(void)s;
	if (error)
		*error = 1;
	return (uint64_t)-1;
}
