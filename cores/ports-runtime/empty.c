/*
 * An empty library, of which build.sh makes two for ports on BaseOS:
 *
 * libpulse.so.0, with PulseAudio's symbol version PULSE_0 and nothing in
 * it. Some ports link it and never call it (Sonic 1 and 2's sonic2013,
 * libmikmod); BaseOS has no PulseAudio, and a port that does call it fails
 * as it would without it.
 *
 * libGLESv1_CM.so, which only needs BaseOS's libGLESv1_CM.so.1, so that
 * ports linked against the unversioned name (Neverball, AvP) get Mali's
 * OpenGL ES 1 through it.
 */
