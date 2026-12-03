/*
 * An empty library, of which build.sh makes two for ports on BaseOS:
 *
 * libGLESv1_CM.so, which only needs BaseOS's libGLESv1_CM.so.1, so that
 * ports linked against the unversioned name (Neverball, AvP) get Mali's
 * OpenGL ES 1 through it.
 *
 * libSDL2.so, which only needs the runtime's libSDL2-2.0.so.0, for ports
 * that open SDL2 by its unversioned name with dlopen and look its functions
 * up through that handle. SoLoud's SDL2 backend does (Apotris): without
 * it SoLoud starts without sound, and Apotris then crashes as it stops its
 * menu music. A copy of the library would load a second SDL2; through this
 * one the port gets the SDL2 it already has.
 */
