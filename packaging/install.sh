#!/bin/sh
# Standalone TmuxLive installer (a binary that updates itself).
#
#   curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- server
#   curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- client
#
# Installs into ~/.local/bin (change it with TMUXLIVE_PREFIX). For the server,
# it also installs and enables the systemd user service; for the app (client),
# on Linux, also the application menu entry. Verifies the Ed25519 signature of
# the release manifest and the package's SHA-256 before installing.
set -eu

REPO=TmuxLive/tmuxlive
WHAT=${1:-client}
PREFIX=${TMUXLIVE_PREFIX:-$HOME/.local/bin}
# Release signing public key (filled in when this script is published).
PUBKEY="@RELEASE_PUBKEY@"

say() { printf '%s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "the '$1' command is required"; }

case "$WHAT" in client | server) ;; *) die "usage: install.sh [client|server]" ;; esac

os=$(uname -s)
arch=$(uname -m)
case "$os-$arch" in
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-musl ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  *) die "unsupported platform: $os $arch" ;;
esac
[ "$WHAT" = server ] && [ "$os" != Linux ] && die "the server only runs on Linux"
# on Linux, the server is static (musl) and the app uses the system glibc
if [ "$WHAT" = client ] && [ "$os" = Linux ]; then
  target=$(printf '%s' "$target" | sed 's/-musl$/-gnu/')
fi
need curl
need tar

tag=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" |
  sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)
[ -n "$tag" ] || die "could not find out the latest version"
name="tmuxlive-$tag-$target.tar.gz"
base="https://github.com/$REPO/releases/download/$tag"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM
say "downloading $name ..."
curl -fsSL -o "$tmp/$name" "$base/$name"
curl -fsSL -o "$tmp/SHA256SUMS" "$base/SHA256SUMS"
curl -fsSL -o "$tmp/SHA256SUMS.sig" "$base/SHA256SUMS.sig"

# 1) manifest signature (Ed25519; needs OpenSSL 3+)
case "$PUBKEY" in
  @*) say "warning: this installer has no public key; signature NOT verified" ;;
  *)
    if command -v openssl >/dev/null 2>&1 && openssl version | grep -q '^OpenSSL [3-9]'; then
      # DER prefix of an Ed25519 public key + the key's 32 bytes
      printf -- '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEA%s\n-----END PUBLIC KEY-----\n' "$PUBKEY" >"$tmp/pub.pem"
      openssl base64 -d -A -in "$tmp/SHA256SUMS.sig" -out "$tmp/sig.bin"
      openssl pkeyutl -verify -pubin -inkey "$tmp/pub.pem" -rawin -in "$tmp/SHA256SUMS" \
        -sigfile "$tmp/sig.bin" >/dev/null 2>&1 || die "INVALID SIGNATURE on the release manifest"
      say "signature verified"
    else
      say "warning: OpenSSL 3+ not found; signature not verified (SHA-256 only)"
    fi
    ;;
esac

# 2) the package's SHA-256 against the manifest
expected=$(awk -v n="$name" '$2 == n || $2 == "*" n { print $1 }' "$tmp/SHA256SUMS")
[ -n "$expected" ] || die "the manifest does not list $name"
if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum "$tmp/$name" | awk '{print $1}')
else
  actual=$(shasum -a 256 "$tmp/$name" | awk '{print $1}')
fi
[ "$expected" = "$actual" ] || die "SHA-256 mismatch for $name"

tar -xzf "$tmp/$name" -C "$tmp"
dir="$tmp/tmuxlive-$tag-$target"
mkdir -p "$PREFIX"

if [ "$WHAT" = client ]; then
  install -m 755 "$dir/tmuxlive" "$PREFIX/tmuxlive"
  say "TmuxLive $tag installed in $PREFIX/tmuxlive"
  if [ "$os" = Linux ]; then
    data=${XDG_DATA_HOME:-$HOME/.local/share}
    app=io.github.TmuxLive.tmuxlive
    mkdir -p "$data/applications" "$data/icons/hicolor/scalable/apps" "$data/icons/hicolor/256x256/apps"
    # full path in Exec: ~/.local/bin may not be on the graphical session's PATH
    sed "s|^Exec=.*|Exec=$PREFIX/tmuxlive|" "$dir/share/applications/$app.desktop" \
      >"$data/applications/$app.desktop"
    cp "$dir/share/icons/hicolor/scalable/apps/$app.svg" "$data/icons/hicolor/scalable/apps/"
    cp "$dir/share/icons/hicolor/256x256/apps/$app.png" "$data/icons/hicolor/256x256/apps/"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" || true
    say "\"TmuxLive\" entry added to the application menu"
  fi
  say "open TmuxLive and add your server with the + button"
  say "the app checks for and installs signed updates on its own"
else
  need tmux
  install -m 755 "$dir/tmuxlive-server" "$PREFIX/tmuxlive-server"
  unit_dir="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
  mkdir -p "$unit_dir"
  sed "s|%h/.local/bin/tmuxlive-server|$PREFIX/tmuxlive-server|" \
    "$dir/deploy/tmuxlive-server.service" >"$unit_dir/tmuxlive-server.service"
  say "tmuxlive-server $tag installed in $PREFIX/tmuxlive-server"
  if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload
    systemctl --user enable --now tmuxlive-server
    sleep 1
    say "service running. Access token: ${XDG_CONFIG_HOME:-$HOME/.config}/tmuxlive/token"
    say "to keep it running while you are logged out: sudo loginctl enable-linger $(id -un)"
  else
    say "systemd not found; start it with: $PREFIX/tmuxlive-server --token-file ~/.config/tmuxlive/token"
  fi
  say "the server checks for and installs signed updates on its own (turn off with --no-auto-update)"
fi

case ":$PATH:" in *":$PREFIX:"*) ;; *) say "warning: $PREFIX is not on your PATH" ;; esac
