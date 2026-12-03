#!/usr/bin/env bash
# Builds the GitHub Pages site with the TmuxLive package repositories:
#   apt/      Debian/Ubuntu repository (signed Release: InRelease/Release.gpg)
#   rpm/      Fedora/RHEL/openSUSE repository (signed repomd.xml; signed rpms)
#   flatpak/  Flatpak OSTree repository (signed commits and summary)
#   packages.asc, tmuxlive.repo, tmuxlive.flatpakrepo, install.sh, index.html
#
# usage: build-pages.sh <site> <dist> <flatpak-repo> <gpg-key-id> <version>
#   dist: directory with the release's .deb and .rpm files
# requires: apt-ftparchive (apt-utils), createrepo_c, gpg with the private key
set -euo pipefail

SITE=$1
DIST=$2
FLATPAK_REPO=$3
KEY=$4
VERSION=$5
URL=${PAGES_URL:-https://tmuxlive.github.io/tmuxlive}
HERE=$(cd "$(dirname "$0")" && pwd)

mkdir -p "$SITE"
touch "$SITE/.nojekyll"
gpg --batch --yes --armor --export "$KEY" >"$SITE/packages.asc"

# ---------------- apt ----------------
apt_root="$SITE/apt"
mkdir -p "$apt_root/pool/main"
cp "$DIST"/*.deb "$apt_root/pool/main/"
for arch in amd64 arm64; do
  dir="$apt_root/dists/stable/main/binary-$arch"
  mkdir -p "$dir"
  (cd "$apt_root" && apt-ftparchive --arch "$arch" packages pool/main) >"$dir/Packages"
  gzip -9kf "$dir/Packages"
done
apt-ftparchive \
  -o APT::FTPArchive::Release::Origin=TmuxLive \
  -o APT::FTPArchive::Release::Label=TmuxLive \
  -o APT::FTPArchive::Release::Suite=stable \
  -o APT::FTPArchive::Release::Codename=stable \
  -o APT::FTPArchive::Release::Architectures="amd64 arm64" \
  -o APT::FTPArchive::Release::Components=main \
  release "$apt_root/dists/stable" >"$apt_root/dists/stable/Release.tmp"
mv "$apt_root/dists/stable/Release.tmp" "$apt_root/dists/stable/Release"
gpg --batch --yes --local-user "$KEY" --clearsign \
  -o "$apt_root/dists/stable/InRelease" "$apt_root/dists/stable/Release"
gpg --batch --yes --local-user "$KEY" --armor --detach-sign \
  -o "$apt_root/dists/stable/Release.gpg" "$apt_root/dists/stable/Release"

# ---------------- rpm ----------------
rpm_root="$SITE/rpm"
mkdir -p "$rpm_root"
cp "$DIST"/*.rpm "$rpm_root/"
createrepo_c --quiet "$rpm_root"
gpg --batch --yes --local-user "$KEY" --armor --detach-sign "$rpm_root/repodata/repomd.xml"
cat >"$SITE/tmuxlive.repo" <<EOF
[tmuxlive]
name=TmuxLive
baseurl=$URL/rpm
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=$URL/packages.asc
EOF

# ---------------- flatpak ----------------
cp -r "$FLATPAK_REPO" "$SITE/flatpak"
cat >"$SITE/tmuxlive.flatpakrepo" <<EOF
[Flatpak Repo]
Title=TmuxLive
Url=$URL/flatpak/
Homepage=https://github.com/TmuxLive/tmuxlive
Comment=TmuxLive app: manage remote tmux sessions
GPGKey=$(gpg --batch --export "$KEY" | base64 -w0)
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
EOF

# ---------------- installer and page ----------------
pubkey=$(tr -d '[:space:]' <"$HERE/../keys/release-signing.pub")
sed "s|@RELEASE_PUBKEY@|$pubkey|" "$HERE/install.sh" >"$SITE/install.sh"
sed -e "s|@VERSION@|$VERSION|g" -e "s|@URL@|$URL|g" "$HERE/site/index.html" >"$SITE/index.html"

echo "site montado em $SITE"
