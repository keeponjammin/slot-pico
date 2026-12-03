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

/* Altered for slot: a video driver for ARM Mali's fbdev EGL, modelled on
   the raspberry and vivante drivers. The framebuffer is the one display;
   every window covers all of it and draws through OpenGL ES, and input
   comes from evdev. */

#include "../../SDL_internal.h"

#ifdef SDL_VIDEO_DRIVER_MALI

#include <fcntl.h>
#include <linux/fb.h>
#include <sys/ioctl.h>
#include <unistd.h>

#include "SDL_hints.h"
#include "SDL_syswm.h"
#include "../SDL_sysvideo.h"
#include "../../events/SDL_keyboard_c.h"
#include "../../events/SDL_mouse_c.h"
#include "../../events/SDL_windowevents_c.h"

#ifdef SDL_INPUT_LINUXEV
#include "../../core/linux/SDL_evdev.h"
#endif

#include "SDL_malivideo.h"

/* The framebuffer the display is: $SDL_FBDEV, else /dev/fb0. */
static const char *MALI_Framebuffer(void)
{
    const char *fb = SDL_getenv("SDL_FBDEV");
    return fb ? fb : "/dev/fb0";
}

static int MALI_VideoInit(_THIS)
{
    SDL_VideoDisplay display;
    SDL_DisplayMode mode;
    SDL_DisplayData *data;
    struct fb_var_screeninfo info;
    int fd;

    fd = open(MALI_Framebuffer(), O_RDONLY | O_CLOEXEC);
    if (fd < 0) {
        return SDL_SetError("mali: could not open %s", MALI_Framebuffer());
    }
    if (ioctl(fd, FBIOGET_VSCREENINFO, &info) < 0) {
        close(fd);
        return SDL_SetError("mali: could not read the size of %s", MALI_Framebuffer());
    }
    close(fd);

    data = (SDL_DisplayData *)SDL_calloc(1, sizeof(*data));
    if (!data) {
        return SDL_OutOfMemory();
    }
    data->w = (int)info.xres;
    data->h = (int)info.yres;

    SDL_zero(mode);
    mode.w = data->w;
    mode.h = data->h;
    mode.refresh_rate = 60;
    mode.format = info.bits_per_pixel == 16 ? SDL_PIXELFORMAT_RGB565 : SDL_PIXELFORMAT_ARGB8888;

    SDL_zero(display);
    display.name = "Mali fbdev";
    display.desktop_mode = mode;
    display.current_mode = mode;
    display.driverdata = data;
    SDL_AddVideoDisplay(&display, SDL_FALSE);

#ifdef SDL_INPUT_LINUXEV
    if (SDL_EVDEV_Init() < 0) {
        return -1;
    }
#endif
    return 0;
}

static void MALI_VideoQuit(_THIS)
{
#ifdef SDL_INPUT_LINUXEV
    SDL_EVDEV_Quit();
#endif
}

static void MALI_GetDisplayModes(_THIS, SDL_VideoDisplay *display)
{
    SDL_AddDisplayMode(display, &display->current_mode);
}

static int MALI_SetDisplayMode(_THIS, SDL_VideoDisplay *display, SDL_DisplayMode *mode)
{
    return 0;
}

static int MALI_CreateWindow(_THIS, SDL_Window *window)
{
    SDL_VideoDisplay *display = SDL_GetDisplayForWindow(window);
    SDL_WindowData *data;

    data = (SDL_WindowData *)SDL_calloc(1, sizeof(*data));
    if (!data) {
        return SDL_OutOfMemory();
    }

    /* The panel is the window, whatever size was asked for: the game
       scales to it, through SDL's renderer or its own GL. */
    window->x = 0;
    window->y = 0;
    window->w = display->desktop_mode.w;
    window->h = display->desktop_mode.h;
    /* Not SDL_WINDOW_FULLSCREEN: SDL would then look for a display mode the
       size the game asked for, find none bigger than the panel, and size
       the window as asked after all. */
    window->flags |= SDL_WINDOW_OPENGL;

    data->native.width = (unsigned short)window->w;
    data->native.height = (unsigned short)window->h;

    /* Loaded here, the library is not unloaded here should the surface
       fail: the window is SDL_WINDOW_OPENGL by now, and SDL unloads the
       library for such a window as it destroys it, which SDL_CreateWindow
       does at once when this fails. */
    if (!_this->egl_data) {
        if (SDL_GL_LoadLibrary(NULL) < 0) {
            SDL_free(data);
            return -1;
        }
    }
    data->egl_surface = SDL_EGL_CreateSurface(_this, (NativeWindowType)&data->native);
    if (data->egl_surface == EGL_NO_SURFACE) {
        SDL_free(data);
        return SDL_SetError("mali: could not create an EGL surface");
    }

    window->driverdata = data;

    /* One window, so it always has the mouse and keyboard. */
    SDL_SetMouseFocus(window);
    SDL_SetKeyboardFocus(window);
    return 0;
}

static void MALI_DestroyWindow(_THIS, SDL_Window *window)
{
    SDL_WindowData *data = window->driverdata;

    if (data) {
        if (data->egl_surface != EGL_NO_SURFACE) {
            SDL_EGL_MakeCurrent(_this, EGL_NO_SURFACE, EGL_NO_CONTEXT);
            SDL_EGL_DestroySurface(_this, data->egl_surface);
        }
        SDL_free(data);
        window->driverdata = NULL;
    }
}

static void MALI_SetWindowTitle(_THIS, SDL_Window *window)
{
}

static void MALI_SetWindowPosition(_THIS, SDL_Window *window)
{
}

/* The window stays the size of the panel, which is the size of its EGL
   surface: a game that asks for another size gets told it is the panel's,
   and SDL's renderer scales to that. */
static void MALI_KeepPanelSize(SDL_Window *window)
{
    SDL_VideoDisplay *display = SDL_GetDisplayForWindow(window);

    if (display && (window->w != display->desktop_mode.w || window->h != display->desktop_mode.h)) {
        SDL_SendWindowEvent(window, SDL_WINDOWEVENT_RESIZED,
                            display->desktop_mode.w, display->desktop_mode.h);
    }
}

static void MALI_SetWindowSize(_THIS, SDL_Window *window)
{
    MALI_KeepPanelSize(window);
}

static void MALI_ShowWindow(_THIS, SDL_Window *window)
{
    MALI_KeepPanelSize(window);
}

static void MALI_SetWindowFullscreen(_THIS, SDL_Window *window, SDL_VideoDisplay *display, SDL_bool fullscreen)
{
    MALI_KeepPanelSize(window);
}

static void MALI_HideWindow(_THIS, SDL_Window *window)
{
}

static SDL_bool MALI_GetWindowWMInfo(_THIS, SDL_Window *window, struct SDL_SysWMinfo *info)
{
    if (info->version.major == SDL_MAJOR_VERSION) {
        return SDL_TRUE;
    }
    SDL_SetError("Application not compiled with SDL %d", SDL_MAJOR_VERSION);
    return SDL_FALSE;
}

static void MALI_PumpEvents(_THIS)
{
#ifdef SDL_INPUT_LINUXEV
    SDL_EVDEV_Poll();
#endif
}

static int MALI_GLES_LoadLibrary(_THIS, const char *path)
{
    return SDL_EGL_LoadLibrary(_this, path, EGL_DEFAULT_DISPLAY, 0);
}

SDL_EGL_CreateContext_impl(MALI)
SDL_EGL_SwapWindow_impl(MALI)
SDL_EGL_MakeCurrent_impl(MALI)

static void MALI_Destroy(SDL_VideoDevice *device)
{
    SDL_free(device);
}

static SDL_VideoDevice *MALI_Create(void)
{
    SDL_VideoDevice *device = (SDL_VideoDevice *)SDL_calloc(1, sizeof(SDL_VideoDevice));
    if (!device) {
        SDL_OutOfMemory();
        return NULL;
    }

    device->free = MALI_Destroy;
    device->VideoInit = MALI_VideoInit;
    device->VideoQuit = MALI_VideoQuit;
    device->GetDisplayModes = MALI_GetDisplayModes;
    device->SetDisplayMode = MALI_SetDisplayMode;
    device->CreateSDLWindow = MALI_CreateWindow;
    device->SetWindowTitle = MALI_SetWindowTitle;
    device->SetWindowPosition = MALI_SetWindowPosition;
    device->SetWindowSize = MALI_SetWindowSize;
    device->ShowWindow = MALI_ShowWindow;
    device->HideWindow = MALI_HideWindow;
    device->SetWindowFullscreen = MALI_SetWindowFullscreen;
    device->DestroyWindow = MALI_DestroyWindow;
    device->GetWindowWMInfo = MALI_GetWindowWMInfo;
    device->PumpEvents = MALI_PumpEvents;

    device->GL_LoadLibrary = MALI_GLES_LoadLibrary;
    device->GL_GetProcAddress = SDL_EGL_GetProcAddress;
    device->GL_UnloadLibrary = SDL_EGL_UnloadLibrary;
    device->GL_CreateContext = MALI_GLES_CreateContext;
    device->GL_MakeCurrent = MALI_GLES_MakeCurrent;
    device->GL_SetSwapInterval = SDL_EGL_SetSwapInterval;
    device->GL_GetSwapInterval = SDL_EGL_GetSwapInterval;
    device->GL_SwapWindow = MALI_GLES_SwapWindow;
    device->GL_DeleteContext = SDL_EGL_DeleteContext;

    return device;
}

VideoBootStrap MALI_bootstrap = {
    "mali",
    "Mali fbdev EGL video driver",
    MALI_Create,
    NULL /* no ShowMessageBox implementation */
};

#endif /* SDL_VIDEO_DRIVER_MALI */

/* vi: set ts=4 sw=4 expandtab: */
