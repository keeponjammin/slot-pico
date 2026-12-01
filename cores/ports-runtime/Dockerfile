# The image cores/ports-runtime/build.sh and cores/sdl2/build.sh run in:
# Ubuntu 22.04, whose glibc (2.35) is BaseOS's, with an aarch64 cross gcc,
# cmake, the aarch64 ALSA headers, and apt set up to fetch arm64 packages.
#   docker build -t slot-ports cores/ports-runtime
#   docker run --rm -v "$PWD:/src" -w /src slot-ports sh cores/ports-runtime/build.sh ports-runtime.zip
FROM ubuntu:22.04
RUN dpkg --add-architecture arm64 \
	&& sed -i 's|^deb http|deb [arch=amd64] http|' /etc/apt/sources.list \
	&& printf '%s\n' \
		'deb [arch=arm64] http://ports.ubuntu.com/ubuntu-ports jammy main universe' \
		'deb [arch=arm64] http://ports.ubuntu.com/ubuntu-ports jammy-updates main universe' \
		> /etc/apt/sources.list.d/arm64.list \
	&& apt-get update \
	&& DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
		gcc-aarch64-linux-gnu libc6-dev-arm64-cross binutils-aarch64-linux-gnu \
		cmake make patch ca-certificates curl zip unzip libasound2-dev:arm64
