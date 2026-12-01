# The image build.sh runs in: Ubuntu 22.04, whose glibc (2.35) is BaseOS's,
# with an aarch64 cross gcc, cmake and the aarch64 ALSA headers.
#   docker build -t slot-sdl2 cores/sdl2
#   docker run --rm -v "$PWD:/src" -w /src slot-sdl2 sh cores/sdl2/build.sh SDL2-2.32.10.tar.gz OUT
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
		cmake make patch ca-certificates libasound2-dev:arm64 \
	&& rm -rf /var/lib/apt/lists/*
