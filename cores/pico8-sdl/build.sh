#!/bin/sh
# Builds the 32-bit ARM SDL_Init shim PICO-8 runs with, see sdl_init.c.
# usage: build.sh OUT
# Uses $CC, else arm-linux-gnueabihf-gcc, else zig cc.
#
# The shim loads into PICO-8's own 32-bit libraries on the device, so it
# asks for no newer glibc than a release builds it against: Debian
# bullseye's 2.31 (zig is held to 2.28). A newer cross gcc, such as Ubuntu
# 24.04's, binds dlsym at GLIBC_2.34, and PICO-8 could then not load the
# shim at all, so such a build fails here rather than on the device.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
out="$1"
max_glibc=2.31
mkdir -p "$(dirname "$out")"
if [ -n "${CC:-}" ]; then
	set -- $CC
elif command -v arm-linux-gnueabihf-gcc >/dev/null 2>&1; then
	set -- arm-linux-gnueabihf-gcc
elif command -v zig >/dev/null 2>&1; then
	set -- zig cc -target arm-linux-gnueabihf.2.28
else
	echo "build.sh: no 32-bit ARM compiler, install gcc-arm-linux-gnueabihf or zig" >&2
	exit 1
fi
"$@" -shared -fPIC -O2 -s -Wall -o "$out" "$here/sdl_init.c" -ldl

readelf=""
for r in arm-linux-gnueabihf-readelf readelf; do
	if command -v "$r" >/dev/null 2>&1; then
		readelf="$r"
		break
	fi
done
if [ -z "$readelf" ]; then
	echo "build.sh: no readelf, so not checked against glibc $max_glibc" >&2
else
	newest="$("$readelf" -V --wide "$out" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)"
	if [ -n "$newest" ] && [ "$(printf '%s\n%s\n' "$newest" "$max_glibc" | sort -V | tail -n 1)" != "$max_glibc" ]; then
		rm -f "$out"
		echo "build.sh: the shim asks for glibc $newest, newer than the $max_glibc a release" \
			"builds it against; build it with zig or Debian bullseye's cross gcc" >&2
		exit 1
	fi
fi
echo "built $out"
