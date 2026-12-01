#!/bin/sh
# Builds ports-runtime.zip: what PortMaster ports need on BaseOS and BaseOS
# lacks. slot downloads it from the release the first time Ports is opened
# and unpacks it at the card's root, where it is:
#
#   BIOS/PORTS/bin/bash          bash, which port scripts are (Ubuntu's static build)
#   BIOS/PORTS/lib/              a 64-bit SDL2 for Mali (cores/sdl2), a stand-in
#                                for libpulse-simple, and the libraries ports
#                                expect of an Ubuntu system but BaseOS left out
#   BIOS/PORTS/PortMaster/       PortMaster, with slot's control.txt and mod_slot.txt
#   BIOS/PORTS/licenses/         the licences of all of the above
#   BIOS/PORTS/VERSION           what went in
#
# Not in System/: slot's updater clears what its release does not ship.
#
# usage: build.sh OUT.zip [CACHE]
# Runs in the image cores/ports-runtime/Dockerfile makes, or on an aarch64
# Ubuntu 22.04 with CROSS= (empty) and the packages that image installs.
# CACHE keeps the downloads between runs.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$1"
cache="${2:-${TMPDIR:-/tmp}/ports-runtime-cache}"
cross="${CROSS-aarch64-linux-gnu-}"

SDL2_VERSION=2.32.10
SDL2_URL="https://github.com/libsdl-org/SDL/releases/download/release-$SDL2_VERSION/SDL2-$SDL2_VERSION.tar.gz"
SDL2_SHA256=5f5993c530f084535c65a6879e9b26ad441169b3e25d789d83287040a9ca5165
PORTMASTER_VERSION=2026.11.17-0700
PORTMASTER_URL="https://github.com/PortsMaster/PortMaster-GUI/releases/download/$PORTMASTER_VERSION/PortMaster.zip"
PORTMASTER_SHA256=d96a921ed3110f3c1b56b1f5b88d34539241723bd2fb003f29edbce5402a4fef
# Ubuntu 22.04's, whose glibc is BaseOS's.
DEBS="bash-static=5.1-6ubuntu1.1
libogg0=1.3.5-0ubuntu3
libvorbis0a=1.3.7-1build2
libvorbisfile3=1.3.7-1build2
libvorbisenc2=1.3.7-1build2
libsamplerate0=0.2.2-1build1"
LIBS="libogg.so.0 libvorbis.so.0 libvorbisfile.so.3 libvorbisenc.so.2 libsamplerate.so.0"

# fetch URL SHA256 NAME: a download in $cache, checked.
fetch() {
	mkdir -p "$cache"
	if ! echo "$2  $cache/$3" | sha256sum -c - >/dev/null 2>&1; then
		curl -fsSL "$1" -o "$cache/$3.part"
		mv "$cache/$3.part" "$cache/$3"
		echo "$2  $cache/$3" | sha256sum -c - >/dev/null || {
			echo "build.sh: $3 from $1 is not the one expected" >&2
			exit 1
		}
	fi
	echo "$cache/$3"
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
stage="$work/BIOS/PORTS"
mkdir -p "$stage/bin" "$stage/lib" "$stage/licenses"

# SDL2
sdl2="$(fetch "$SDL2_URL" "$SDL2_SHA256" "SDL2-$SDL2_VERSION.tar.gz")"
CROSS="$cross" sh "$root/cores/sdl2/build.sh" "$sdl2" "$work/sdl2"
cp "$work/sdl2/libSDL2-2.0.so.0" "$stage/lib/"
tar -xzOf "$sdl2" "SDL2-$SDL2_VERSION/LICENSE.txt" > "$stage/licenses/SDL2.txt"

# libpulse-simple
"${cross}gcc" -shared -fPIC -O2 -s -Wall -o "$stage/lib/libpulse-simple.so.0" \
	-Wl,-soname,libpulse-simple.so.0 -Wl,--version-script,"$here/pulse.map" "$here/pulse_simple.c"

# Ubuntu's packages, pinned
[ -n "$(ls /var/lib/apt/lists/*jammy*arm64* 2>/dev/null)" ] || apt-get update -qq
mkdir -p "$work/debs" "$work/root"
(
	cd "$work/debs"
	# shellcheck disable=SC2086
	apt-get download -qq $(echo "$DEBS" | sed 's/^\([^=]*\)=/\1:arm64=/')
)
for deb in "$work"/debs/*.deb; do
	dpkg-deb -x "$deb" "$work/root"
	pkg="$(dpkg-deb -f "$deb" Package)"
	cp "$work/root/usr/share/doc/$pkg/copyright" "$stage/licenses/$pkg.txt"
done
cp "$work/root/bin/bash-static" "$stage/bin/bash"
for lib in $LIBS; do
	cp -L "$work/root/usr/lib/aarch64-linux-gnu/$lib" "$stage/lib/$lib"
done

# PortMaster
portmaster="$(fetch "$PORTMASTER_URL" "$PORTMASTER_SHA256" "PortMaster-$PORTMASTER_VERSION.zip")"
unzip -q "$portmaster" -d "$stage"
cp "$here/control.txt" "$here/mod_slot.txt" "$stage/PortMaster/"
# PortMaster is MIT licensed; the tools it bundles keep their licences in
# PortMaster/licenses.
printf '%s\n' "PortMaster $PORTMASTER_VERSION, MIT licensed: https://github.com/PortsMaster/PortMaster-GUI" \
	"The tools it bundles carry their licences in PortMaster/licenses." > "$stage/licenses/PortMaster.txt"

{
	echo "SDL2 $SDL2_VERSION"
	echo "PortMaster $PORTMASTER_VERSION"
	echo "$DEBS"
} > "$stage/VERSION"

rm -f "$out"
out_abs="$(cd "$(dirname "$out")" && pwd)/$(basename "$out")"
(cd "$work" && zip -qrX "$out_abs" BIOS)
echo "built $out ($(du -h "$out" | cut -f1))"
