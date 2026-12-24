#!/usr/bin/env bash
# Build and packaging prerequisites for Debian 12. Run as root.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends \
    build-essential cmake nasm pkg-config libclang-dev libssl-dev libzstd-dev \
    libfontconfig1-dev libfreetype-dev libxkbcommon-dev libxkbcommon-x11-dev \
    libwayland-dev libvulkan-dev libxcb1-dev libx11-xcb-dev libx11-dev libxi-dev \
    libxrandr-dev libxext-dev libxrender-dev libxfixes-dev libxcb-shape0-dev \
    libxcb-xfixes0-dev libxcb-randr0-dev libxcb-xkb-dev libasound2-dev \
    libdbus-1-dev libsqlite3-dev libglib2.0-dev libgtk-3-dev \
    ca-certificates curl python3 rpm desktop-file-utils zstd squashfs-tools zsync \
    libarchive-tools librsvg2-bin pacman-package-manager \
    xvfb xauth xdotool imagemagick appstream mesa-vulkan-drivers fonts-dejavu-core dbus-x11 \
    libheif1
# libheif1 lets the HEIC tests run; Debian 12 builds its HEVC codecs in.
