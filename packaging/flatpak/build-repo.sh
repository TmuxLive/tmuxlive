#!/usr/bin/env bash
# Builds (or updates) the app's Flatpak repository from the already compiled
# Linux (glibc) binaries. Nothing is compiled inside the Flatpak: the binary
# only uses the runtime's glibc, OpenGL and Wayland/X11.
#
# usage: build-repo.sh <repo-dir> <gpg-key-id> <x86_64-bin> <aarch64-bin>
# requires: flatpak, the GPG private key in the keyring (GNUPGHOME) and the
# org.freedesktop.Platform//$RUNTIME_VERSION runtime installed for both
# architectures (build-init needs it). Nothing runs inside the sandbox, so the
# aarch64 runtime only has to be downloaded, with no emulation.
set -euo pipefail

REPO=$1
KEY=$2
declare -A BINS=([x86_64]=$3 [aarch64]=$4)
HERE=$(cd "$(dirname "$0")/.." && pwd)

APP=io.github.TmuxLive.tmuxlive
BRANCH=stable
RUNTIME=org.freedesktop.Platform
RUNTIME_VERSION=${RUNTIME_VERSION:-25.08}

for arch in x86_64 aarch64; do
  bin=${BINS[$arch]}
  echo "==> $APP ($arch) a partir de $bin"

  build=$(mktemp -d)/build
  # The runtime acts as the SDK: there is nothing to compile.
  flatpak build-init --arch="$arch" "$build" "$APP" "$RUNTIME" "$RUNTIME" "$RUNTIME_VERSION"
  install -Dm755 "$bin" "$build/files/bin/tmuxlive"
  install -Dm644 "$HERE/desktop/$APP.desktop" "$build/files/share/applications/$APP.desktop"
  install -Dm644 "$HERE/desktop/tmuxlive.svg" "$build/files/share/icons/hicolor/scalable/apps/$APP.svg"
  install -Dm644 "$HERE/desktop/tmuxlive.png" "$build/files/share/icons/hicolor/256x256/apps/$APP.png"
  install -Dm644 "$HERE/../LICENSE" "$build/files/share/licenses/$APP/LICENSE"
  # network, window (Wayland, or X11 as a fallback) and GPU acceleration
  flatpak build-finish "$build" --command=tmuxlive \
    --share=network --socket=wayland --socket=fallback-x11 --share=ipc --device=dri
  flatpak build-export --arch="$arch" --gpg-sign="$KEY" "$REPO" "$build" "$BRANCH"
done

flatpak build-update-repo --generate-static-deltas --prune --gpg-sign="$KEY" --title="TmuxLive" "$REPO"
