#!/bin/sh
# Builds the SDL2 ports run with on BaseOS: aarch64, with a video driver
# for Mali's fbdev EGL (src/video/mali, registered by mali.patch) and evdev
# input without udev, which BaseOS does not run. Ports name their keyboard
# and pads in $SDL_EVDEV_DEVICES ("2:/dev/input/event3") and
# $SDL_JOYSTICK_DEVICE. gamepad-without-sticks.patch lets SDL take the
# built-in pad, which has no sticks, for a joystick.
#
# usage: build.sh SDL2-2.32.10.tar.gz OUTDIR
# Needs cmake, an aarch64 gcc and the aarch64 ALSA headers
# (libasound2-dev:arm64), as the image cores/ports-runtime/Dockerfile has.
# $CROSS is the compiler's prefix, aarch64-linux-gnu- unless set; set it
# empty on an aarch64 machine.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
tarball="$1"
out="$2"
version=2.32.10
sha256=5f5993c530f084535c65a6879e9b26ad441169b3e25d789d83287040a9ca5165
cross="${CROSS-aarch64-linux-gnu-}"

echo "$sha256  $tarball" | sha256sum -c - >/dev/null || {
	echo "build.sh: $tarball is not SDL2 $version" >&2
	exit 1
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
tar -xzf "$tarball" -C "$work"
src="$work/SDL2-$version"
cp -r "$here/src/video/mali" "$src/src/video/mali"
for p in "$here"/*.patch; do
	patch -d "$src" -p1 -s < "$p"
done

# SDL's own Khronos headers stand in for the system's: EGL and GLES are
# loaded at run time from BaseOS's Mali libraries.
cmake -S "$src" -B "$work/build" \
	-DCMAKE_BUILD_TYPE=Release \
	-DCMAKE_SYSTEM_NAME=Linux \
	-DCMAKE_SYSTEM_PROCESSOR=aarch64 \
	-DCMAKE_C_COMPILER="${cross}gcc" \
	-DCMAKE_C_FLAGS="-I$src/src/video/khronos" \
	-DCMAKE_FIND_ROOT_PATH=/usr/aarch64-linux-gnu \
	-DSDL_SHARED=ON -DSDL_STATIC=OFF -DSDL_TEST=OFF \
	-DSDL_MALI=ON -DSDL_OPENGLES=ON -DSDL_OPENGL=OFF \
	-DSDL_X11=OFF -DSDL_WAYLAND=OFF -DSDL_KMSDRM=OFF -DSDL_VIVANTE=OFF \
	-DSDL_RPI=OFF -DSDL_DIRECTFB=OFF -DSDL_OFFSCREEN=ON -DSDL_VULKAN=OFF \
	-DSDL_LIBUDEV=OFF -DSDL_DBUS=OFF -DSDL_IBUS=OFF \
	-DSDL_ALSA=ON -DSDL_ALSA_SHARED=ON \
	-DSDL_PULSEAUDIO=OFF -DSDL_PIPEWIRE=OFF -DSDL_JACK=OFF -DSDL_SNDIO=OFF \
	-DSDL_HIDAPI=OFF -DSDL_LIBSAMPLERATE=OFF \
	> "$work/cmake.log" || { cat "$work/cmake.log" >&2; exit 1; }
grep -E "SDL_VIDEO_DRIVER_MALI|SDL_VIDEO_OPENGL_EGL|SDL_VIDEO_OPENGL_ES2|SDL_VIDEO_RENDER_OGL_ES2|SDL_INPUT_LINUXEV|SDL_AUDIO_DRIVER_ALSA |SDL_USE_LIBUDEV|SDL_JOYSTICK_LINUX" \
	"$work/build/include/SDL_config.h" "$work/build/include-config-release/SDL_config.h" 2>/dev/null || true
cmake --build "$work/build" -j"$(nproc)" > "$work/build.log" 2>&1 || { tail -40 "$work/build.log" >&2; exit 1; }

mkdir -p "$out"
cp -L "$work/build/libSDL2-2.0.so.0" "$out/libSDL2-2.0.so.0"
"${cross}strip" "$out/libSDL2-2.0.so.0"
echo "built $out/libSDL2-2.0.so.0"
