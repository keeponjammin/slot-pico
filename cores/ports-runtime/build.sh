#!/bin/sh
# Builds ports-runtime.zip: what PortMaster ports need on BaseOS and BaseOS
# lacks. slot downloads it from the release the first time Ports is opened
# and unpacks it at the card's root, where it is:
#
#   BIOS/PORTS/bin/bash          bash, which port scripts are (Ubuntu's static build)
#   BIOS/PORTS/bin/python3       Python, which PortMaster's own app is (Ubuntu's)
#   BIOS/PORTS/lib/              a 64-bit SDL2 for Mali (cores/sdl2) with SDL2_ttf,
#                                SDL2_image and SDL2_mixer, stand-ins for libpulse
#                                and libpulse-simple, a libcurl on BaseOS's OpenSSL,
#                                the libraries ports expect of an Ubuntu system but
#                                BaseOS left out, and Python's own library
#                                (lib/python3.10)
#   BIOS/PORTS/PortMaster/       PortMaster, with slot's control.txt and mod_slot.txt,
#                                and in slot/ what runs PortMaster's app under slot
#   BIOS/PORTS/licenses/         the licences of all of the above
#   BIOS/PORTS/VERSION           what went in, after the runtime's generation
#
# Next to OUT.zip, OUT-sources.tar holds the source of all of it, which
# licenses/SOURCES.txt in the runtime points to.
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
# What PortMaster's app (pysdl2) needs besides SDL2, built against it.
SDL2_TTF_VERSION=2.24.0
SDL2_TTF_SHA256=0b2bf1e7b6568adbdbc9bb924643f79d9dedafe061fa1ed687d1d9ac4e453bfd
SDL2_IMAGE_VERSION=2.8.8
SDL2_IMAGE_SHA256=2213b56fdaff2220d0e38c8e420cbe1a83c87374190cba8c70af2156097ce30a
SDL2_MIXER_VERSION=2.8.1
SDL2_MIXER_SHA256=cb760211b056bfe44f4a1e180cc7cb201137e4d1572f2002cc1be728efd22660
PORTMASTER_VERSION=2026.11.17-0700
PORTMASTER_URL="https://github.com/PortsMaster/PortMaster-GUI/releases/download/$PORTMASTER_VERSION/PortMaster.zip"
PORTMASTER_SHA256=d96a921ed3110f3c1b56b1f5b88d34539241723bd2fb003f29edbce5402a4fef
# Ubuntu 22.04's, whose glibc is BaseOS's.
DEBS="bash-static=5.1-6ubuntu1.1
libogg0=1.3.5-0ubuntu3
libvorbis0a=1.3.7-1build2
libvorbisfile3=1.3.7-1build2
libvorbisenc2=1.3.7-1build2
libsamplerate0=0.2.2-1build1
libopenal1=1:1.19.1-2build3
libsndio7.0=1.8.1-1.1
libbsd0=0.11.5-1
libmd0=1.0.4-1build1
libmpg123-0=1.29.3-1ubuntu0.1
libjpeg-turbo8=2.1.2-0ubuntu1
libsndfile1=1.0.31-2ubuntu0.3
libflac8=1.3.3-2ubuntu0.2
libopus0=1.3.1-0.1build2
libsdl2-net-2.0-0=2.0.1+dfsg1-7
libsdl2-gfx-1.0-0=1.0.4+dfsg-4
libgomp1=12.3.0-1ubuntu1~22.04.3
gcc-12-base=12.3.0-1ubuntu1~22.04.3
libevdev2=1.12.1+dfsg-1
libfontconfig1=2.13.1-4.2ubuntu5
libuuid1=2.37.2-4ubuntu3.6
libmodplug1=1:0.8.9.0-3
libopusfile0=0.9+20170913-1.1build1"
# PortMaster's LÖVE runtime (love_11.5, which LÖVE ports and PortMaster's
# own splash run on) brings its own LÖVE but wants OpenAL and mpg123 of the
# system; OpenAL links sndio, which links libbsd and libmd. Ports that bring
# SDL 1.2's image and mixer want JPEG and sndfile (FLAC, Opus) of the system.
# The rest is what a sample of 122 popular ready-to-run ports (2026-12)
# wanted most of the system and did not bring: SDL2_net (Crispy Doom,
# LZWolf, Xmoto), SDL2_gfx (Freeciv), OpenMP (GZDoom), libevdev
# (oga_controls, which some ports use for their buttons), fontconfig and
# its uuid (OpenTTD, Half-Life's menu; without a config it finds no fonts,
# and they fall back to their own), modplug (ports that bring their own
# LÖVE) and opusfile (Xash3D, Counter-Strike). gcc-12-base only for
# libgomp1's licence.
LIBS="libogg.so.0 libvorbis.so.0 libvorbisfile.so.3 libvorbisenc.so.2 libsamplerate.so.0
libopenal.so.1 libsndio.so.7 libbsd.so.0 libmd.so.0 libmpg123.so.0
libjpeg.so.8 libsndfile.so.1 libFLAC.so.8 libopus.so.0
libSDL2_net-2.0.so.0 libSDL2_gfx-1.0.so.0 libgomp.so.1 libevdev.so.2
libfontconfig.so.1 libuuid.so.1 libmodplug.so.1 libopusfile.so.0"
# libcurl, which Doom 3 (dhewm3), Jazz2, Commander Genius, Freeciv, Xmoto
# and Simple Sokoban link. Ubuntu's would bring 22 more libraries (Kerberos,
# LDAP, GnuTLS: 11 MB); this one is built with only BaseOS's own OpenSSL and
# zlib, with Ubuntu's symbol versions (CURL_OPENSSL_4), and trusts BaseOS's
# certificates. Its headers come from Ubuntu's libssl-dev and zlib1g-dev,
# the newest in jammy-updates, only to build against.
CURL_VERSION=8.23.0
CURL_SHA256=e3de77cfa6367083c776a26647fc9f633b538c06c3baa73d931a252ac8f72b49
CURL_BUILD_DEBS="libssl-dev libssl3 zlib1g-dev zlib1g"
# Python for PortMaster's app, also Ubuntu 22.04's: the newest in
# jammy-updates when built, as it talks to the internet. VERSION says which.
# Its modules link BaseOS's own OpenSSL, libffi, zlib, expat, bz2, lzma and
# sqlite3.
PYTHON=python3.10
PYTHON_DEBS="python3.10-minimal libpython3.10-minimal libpython3.10-stdlib libmpdec3"
# What of Python's library PortMaster never uses.
PYTHON_UNUSED="ensurepip idlelib lib2to3 pydoc_data tkinter turtledemo turtle.py config-3.10-aarch64-linux-gnu"
# The runtime's generation: slot asks for at least the one it was made
# with, and gets the runtime again when the card has an older one. Raise it
# whenever slot needs something a runtime on a card may not have.
GENERATION=5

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

# SDL2 and its extensions
sdl2="$(fetch "$SDL2_URL" "$SDL2_SHA256" "SDL2-$SDL2_VERSION.tar.gz")"
libsdl="https://github.com/libsdl-org"
ttf="$(fetch "$libsdl/SDL_ttf/releases/download/release-$SDL2_TTF_VERSION/SDL2_ttf-$SDL2_TTF_VERSION.tar.gz" \
	"$SDL2_TTF_SHA256" "SDL2_ttf-$SDL2_TTF_VERSION.tar.gz")"
image="$(fetch "$libsdl/SDL_image/releases/download/release-$SDL2_IMAGE_VERSION/SDL2_image-$SDL2_IMAGE_VERSION.tar.gz" \
	"$SDL2_IMAGE_SHA256" "SDL2_image-$SDL2_IMAGE_VERSION.tar.gz")"
mixer="$(fetch "$libsdl/SDL_mixer/releases/download/release-$SDL2_MIXER_VERSION/SDL2_mixer-$SDL2_MIXER_VERSION.tar.gz" \
	"$SDL2_MIXER_SHA256" "SDL2_mixer-$SDL2_MIXER_VERSION.tar.gz")"
CROSS="$cross" sh "$root/cores/sdl2/build.sh" "$sdl2" "$work/sdl2" "$ttf" "$image" "$mixer"
cp "$work/sdl2"/libSDL2*.so.0 "$stage/lib/"
tar -xzOf "$sdl2" "SDL2-$SDL2_VERSION/LICENSE.txt" > "$stage/licenses/SDL2.txt"
tar -xzOf "$ttf" "SDL2_ttf-$SDL2_TTF_VERSION/LICENSE.txt" > "$stage/licenses/SDL2_ttf.txt"
tar -xzOf "$ttf" "SDL2_ttf-$SDL2_TTF_VERSION/external/freetype/docs/FTL.TXT" > "$stage/licenses/FreeType.txt"
tar -xzOf "$image" "SDL2_image-$SDL2_IMAGE_VERSION/LICENSE.txt" > "$stage/licenses/SDL2_image.txt"
tar -xzOf "$mixer" "SDL2_mixer-$SDL2_MIXER_VERSION/LICENSE.txt" > "$stage/licenses/SDL2_mixer.txt"

# libpulse-simple and libpulse, stand-ins that fail as PulseAudio does
# with no server (pulse_simple.c and pulse.c say why)
"${cross}gcc" -shared -fPIC -O2 -s -Wall -o "$stage/lib/libpulse-simple.so.0" \
	-Wl,-soname,libpulse-simple.so.0 -Wl,--version-script,"$here/pulse.map" "$here/pulse_simple.c"
"${cross}gcc" -shared -fPIC -O2 -s -Wall -o "$stage/lib/libpulse.so.0" \
	-Wl,-soname,libpulse.so.0 -Wl,--version-script,"$here/pulse.map" "$here/pulse.c"
# libGLESv1_CM.so and libSDL2.so, which empty.c says why
mkdir -p "$work/gles"
"${cross}gcc" -shared -fPIC -s -o "$work/gles/libGLESv1_CM.so.1" -Wl,-soname,libGLESv1_CM.so.1 "$here/empty.c"
"${cross}gcc" -shared -fPIC -s -o "$stage/lib/libGLESv1_CM.so" -Wl,-soname,libGLESv1_CM.so \
	"$here/empty.c" -Wl,--no-as-needed "$work/gles/libGLESv1_CM.so.1"
"${cross}gcc" -shared -fPIC -s -o "$stage/lib/libSDL2.so" -Wl,-soname,libSDL2.so \
	"$here/empty.c" -Wl,--no-as-needed "$stage/lib/libSDL2-2.0.so.0"

# Ubuntu's packages, pinned but for Python's
[ -n "$(ls /var/lib/apt/lists/*jammy*arm64* 2>/dev/null)" ] || apt-get update -qq
mkdir -p "$work/debs" "$work/root"
(
	cd "$work/debs"
	# shellcheck disable=SC2086
	apt-get download -qq $(echo "$DEBS" | sed 's/^\([^=]*\)=/\1:arm64=/')
	# shellcheck disable=SC2086
	apt-get download -qq $(for p in $PYTHON_DEBS; do echo "$p:arm64"; done)
)
for deb in "$work"/debs/*.deb; do
	dpkg-deb -x "$deb" "$work/root"
done
# after all of them: some packages' docs are a link to another's
for deb in "$work"/debs/*.deb; do
	pkg="$(dpkg-deb -f "$deb" Package)"
	cp "$work/root/usr/share/doc/$pkg/copyright" "$stage/licenses/$pkg.txt"
done
cp "$work/root/bin/bash-static" "$stage/bin/bash"
for lib in $LIBS; do
	# opusfile is in /usr/lib
	src="$work/root/usr/lib/aarch64-linux-gnu/$lib"
	[ -e "$src" ] || src="$work/root/usr/lib/$lib"
	cp -L "$src" "$stage/lib/$lib"
done

# libcurl
curl_src="$(fetch "https://curl.se/download/curl-$CURL_VERSION.tar.gz" "$CURL_SHA256" "curl-$CURL_VERSION.tar.gz")"
mkdir -p "$work/curl-debs" "$work/sysroot"
(
	cd "$work/curl-debs"
	# shellcheck disable=SC2086
	apt-get download -qq $(for p in $CURL_BUILD_DEBS; do echo "$p:arm64"; done)
)
for deb in "$work"/curl-debs/*.deb; do
	dpkg-deb -x "$deb" "$work/sysroot"
done
sysroot_lib="$work/sysroot/usr/lib/aarch64-linux-gnu"
tar -xzf "$curl_src" -C "$work"
cmake -S "$work/curl-$CURL_VERSION" -B "$work/curl" \
	-DCMAKE_BUILD_TYPE=Release \
	-DCMAKE_SYSTEM_NAME=Linux \
	-DCMAKE_SYSTEM_PROCESSOR=aarch64 \
	-DCMAKE_C_COMPILER="${cross}gcc" \
	-DCMAKE_C_FLAGS="-I$work/sysroot/usr/include/aarch64-linux-gnu" \
	-DCMAKE_SHARED_LINKER_FLAGS="-Wl,-rpath-link,$sysroot_lib" \
	-DBUILD_SHARED_LIBS=ON -DBUILD_STATIC_LIBS=OFF -DBUILD_CURL_EXE=OFF -DBUILD_TESTING=OFF \
	-DBUILD_LIBCURL_DOCS=OFF -DBUILD_MISC_DOCS=OFF -DENABLE_CURL_MANUAL=OFF -DCURL_USE_PKGCONFIG=OFF \
	-DCURL_USE_OPENSSL=ON -DCURL_LIBCURL_VERSIONED_SYMBOLS=ON \
	-DOPENSSL_INCLUDE_DIR="$work/sysroot/usr/include" \
	-DOPENSSL_SSL_LIBRARY="$sysroot_lib/libssl.so" -DOPENSSL_CRYPTO_LIBRARY="$sysroot_lib/libcrypto.so" \
	-DZLIB_INCLUDE_DIR="$work/sysroot/usr/include" -DZLIB_LIBRARY="$work/sysroot/lib/aarch64-linux-gnu/libz.so.1" \
	-DCURL_BROTLI=OFF -DCURL_ZSTD=OFF -DUSE_NGHTTP2=OFF -DUSE_LIBIDN2=OFF -DCURL_USE_LIBPSL=OFF \
	-DCURL_USE_LIBSSH2=OFF -DCURL_USE_GSSAPI=OFF -DCURL_DISABLE_LDAP=ON \
	-DCURL_CA_BUNDLE=/etc/ssl/certs/ca-certificates.crt -DCURL_CA_PATH=/etc/ssl/certs \
	> "$work/curl-cmake.log" || { cat "$work/curl-cmake.log" >&2; exit 1; }
cmake --build "$work/curl" -j"$(nproc)" > "$work/curl-build.log" 2>&1 || { tail -40 "$work/curl-build.log" >&2; exit 1; }
cp -L "$work/curl/lib/libcurl.so.4" "$stage/lib/libcurl.so.4"
"${cross}strip" "$stage/lib/libcurl.so.4"
cp "$work/curl-$CURL_VERSION/COPYING" "$stage/licenses/curl.txt"
# Python finds its library under PYTHONHOME, which slot's launcher for
# PortMaster sets to BIOS/PORTS.
cp "$work/root/usr/bin/$PYTHON" "$stage/bin/python3"
cp -a "$work/root/usr/lib/$PYTHON" "$stage/lib/$PYTHON"
cp -L "$work/root/usr/lib/aarch64-linux-gnu/libmpdec.so.3" "$stage/lib/"
for unused in $PYTHON_UNUSED; do
	rm -rf "${stage:?}/lib/$PYTHON/$unused"
done
python_debs=""
for deb in "$work"/debs/*python3.10*.deb "$work"/debs/libmpdec3*.deb; do
	python_debs="$python_debs
$(dpkg-deb -f "$deb" Package)=$(dpkg-deb -f "$deb" Version)"
done

# PortMaster
portmaster="$(fetch "$PORTMASTER_URL" "$PORTMASTER_SHA256" "PortMaster-$PORTMASTER_VERSION.zip")"
unzip -q "$portmaster" -d "$stage"
cp "$here/control.txt" "$here/mod_slot.txt" "$stage/PortMaster/"
# PortMaster updates itself over its own folder, control.txt and all: slot
# keeps its own in slot/ and puts them back before every port.
mkdir -p "$stage/PortMaster/slot"
cp "$here/control.txt" "$here/mod_slot.txt" "$here/launch_hooks.txt" "$stage/PortMaster/slot/"
# PortMaster is MIT licensed; the tools it bundles keep their licences in
# PortMaster/licenses.
printf '%s\n' "PortMaster $PORTMASTER_VERSION, MIT licensed: https://github.com/PortsMaster/PortMaster-GUI" \
	"The tools it bundles carry their licences in PortMaster/licenses." > "$stage/licenses/PortMaster.txt"

{
	echo "slot ports runtime $GENERATION"
	echo "SDL2 $SDL2_VERSION"
	echo "SDL2_ttf $SDL2_TTF_VERSION"
	echo "SDL2_image $SDL2_IMAGE_VERSION"
	echo "SDL2_mixer $SDL2_MIXER_VERSION"
	echo "curl $CURL_VERSION"
	echo "PortMaster $PORTMASTER_VERSION"
	echo "$DEBS$python_debs"
} > "$stage/VERSION"

# The source of what went in, in ports-runtime-sources.tar next to
# ports-runtime.zip, which the release publishes beside the zip. bash,
# libgomp, OpenAL, mpg123, libsndfile and others of Ubuntu's are
# GPL or LGPL: their source goes out with every runtime as Ubuntu's source
# packages, at the versions that went in. With them, the source archives of
# SDL2, its extensions and curl, and the scripts that built all of it.
sources_out="${out%.zip}-sources.tar"
sources="$work/ports-runtime-sources"
mkdir -p "$sources/ubuntu" "$sources/upstream" "$sources/build" "$cache/ubuntu-src"
# apt only finds source packages through deb-src lines, which Ubuntu's
# images leave commented out: one for every deb line, without its options.
if [ -z "$(ls /var/lib/apt/lists/*jammy*_Sources* 2>/dev/null)" ]; then
	grep -hs '^deb ' /etc/apt/sources.list /etc/apt/sources.list.d/*.list |
		sed 's/^deb \(\[[^]]*\] \)\{0,1\}/deb-src /' | sort -u > "$work/deb-src.list"
	cp "$work/deb-src.list" /etc/apt/sources.list.d/ports-runtime-src.list
	apt-get update -qq
fi
# Each package's source package, and its version when that differs, as
# "name (version)" in its Source field; a package without one is its own.
for deb in "$work"/debs/*.deb; do
	pkg="$(dpkg-deb -f "$deb" Package)"
	ver="$(dpkg-deb -f "$deb" Version)"
	from="$(dpkg-deb -f "$deb" Source)"
	name="${from%% *}"
	[ -n "$name" ] || name="$pkg"
	case "$from" in
	*"("*")"*)
		ver="${from#*(}"
		ver="${ver%)}"
		;;
	esac
	echo "$pkg $(dpkg-deb -f "$deb" Version) from $name $ver" >> "$sources/ubuntu/PACKAGES.txt"
	echo "$name=$ver" >> "$work/source-packages.all"
done
sort -u "$work/source-packages.all" > "$work/source-packages"
(
	cd "$cache/ubuntu-src"
	# shellcheck disable=SC2046
	apt-get source --download-only -qq $(cat "$work/source-packages")
)
# Only this runtime's: the cache may hold other versions. A .dsc lists the
# files of its source package under Files:, and has no epoch in its name.
while IFS='=' read -r name ver; do
	dsc="${name}_${ver#*:}.dsc"
	if [ ! -f "$cache/ubuntu-src/$dsc" ]; then
		echo "build.sh: apt-get source brought no $dsc" >&2
		exit 1
	fi
	cp "$cache/ubuntu-src/$dsc" "$sources/ubuntu/"
	awk '/^Files:/ { f = 1; next } /^[^ ]/ { f = 0 } f && NF == 3 { print $3 }' "$cache/ubuntu-src/$dsc" |
		while IFS= read -r f; do
			cp "$cache/ubuntu-src/$f" "$sources/ubuntu/"
		done
done < "$work/source-packages"
cp "$sdl2" "$ttf" "$image" "$mixer" "$curl_src" "$sources/upstream/"
cp -R "$here" "$root/cores/sdl2" "$sources/build/"
cat > "$sources/README.txt" <<EOF
The source of ports-runtime.zip, slot ports runtime $GENERATION.

ubuntu/    Ubuntu 22.04's source packages of every package the runtime
           took files from (PACKAGES.txt says which is which). Unpack one
           with dpkg-source -x NAME_VERSION.dsc.
upstream/  SDL2 $SDL2_VERSION, SDL2_ttf $SDL2_TTF_VERSION, SDL2_image $SDL2_IMAGE_VERSION,
           SDL2_mixer $SDL2_MIXER_VERSION and curl $CURL_VERSION, as their authors publish them.
build/     the scripts that built the runtime and SDL2's patches:
           ports-runtime/build.sh is where to start.
EOF
# What the runtime says about it.
cat > "$stage/licenses/SOURCES.txt" <<EOF
Some of what is in BIOS/PORTS is free software under the GNU GPL or LGPL:
bash, libgomp (GCC's), OpenAL Soft, mpg123, libsndfile and others of
Ubuntu 22.04's, whose licences are the other files here.

Their complete source, as Ubuntu built them, is in
ports-runtime-sources.tar, published next to ports-runtime.zip on every
release of slot with PICO-8 that ships this runtime:

  https://github.com/keeponjammin/slot-pico/releases

It also holds the source of SDL2, its extensions and curl, and the scripts
that built this runtime.

PortMaster, in PortMaster/, is as PortMaster publishes it; its own
licences are in PortMaster/licenses.

For three years after the release this runtime came with, anyone can also
have that source from us on request, by opening an issue at
https://github.com/keeponjammin/slot-pico/issues.
EOF
rm -f "$sources_out"
tar -cf "$sources_out" -C "$work" ports-runtime-sources
echo "built $sources_out ($(du -h "$sources_out" | cut -f1))"

rm -f "$out"
out_abs="$(cd "$(dirname "$out")" && pwd)/$(basename "$out")"
(cd "$work" && zip -qrX "$out_abs" BIOS)
echo "built $out ($(du -h "$out" | cut -f1))"
