/*
  Simple DirectMedia Layer
  Copyright (C) 1997-2025 Sam Lantinga <slouken@libsdl.org>

  This software is provided 'as-is', without any express or implied
  warranty.  In no event will the authors be held liable for any damages
  arising from the use of this software.

  Permission is granted to anyone to use this software for any purpose,
  including commercial applications, and to alter it and redistribute it
  freely, subject to the following restrictions:

  1. The origin of this software must not be misrepresented; you must not
     claim that you wrote the original software. If you use this software
     in a product, an acknowledgment in the product documentation would be
     appreciated but is not required.
  2. Altered source versions must be plainly marked as such, and must not be
     misrepresented as being the original software.
  3. This notice may not be removed or altered from any source distribution.
*/

/* Altered for slot: a video driver for ARM Mali's fbdev EGL, as the
   Allwinner H700 handhelds running BaseOS have it. */

#ifndef SDL_malivideo_h_
#define SDL_malivideo_h_

#include "../../SDL_internal.h"
#include "../SDL_sysvideo.h"
#include "../SDL_egl_c.h"

/* What Mali's fbdev EGL takes as a native window: the size of the surface
   it gives the framebuffer. */
typedef struct MALI_NativeWindow
{
    unsigned short width;
    unsigned short height;
} MALI_NativeWindow;

typedef struct SDL_DisplayData
{
    int w, h;
} SDL_DisplayData;

typedef struct SDL_WindowData
{
    MALI_NativeWindow native;
    EGLSurface egl_surface;
} SDL_WindowData;

#endif /* SDL_malivideo_h_ */

/* vi: set ts=4 sw=4 expandtab: */
