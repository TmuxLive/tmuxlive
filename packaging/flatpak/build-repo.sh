#!/usr/bin/env bash
# Monta (ou atualiza) o repositório Flatpak do cliente a partir dos binários
# Linux estáticos já compilados. Nada é compilado dentro do Flatpak: o binário
# musl não depende de bibliotecas do runtime.
#
# uso: build-repo.sh <repo-dir> <gpg-key-id> <x86_64-bin> <aarch64-bin>
# requer: flatpak e a chave privada GPG no chaveiro (GNUPGHOME).
# Não é preciso ter o runtime instalado: nada é executado dentro do sandbox,
# então funciona para qualquer arquitetura (o usuário baixa o runtime do
# Flathub ao instalar, via RuntimeRepo do .flatpakrepo).
set -euo pipefail

REPO=$1
KEY=$2
declare -A BINS=([x86_64]=$3 [aarch64]=$4)

APP=io.github.TmuxLive.tmuxlive
BRANCH=stable
RUNTIME=org.freedesktop.Platform
RUNTIME_VERSION=${RUNTIME_VERSION:-25.08}

for arch in x86_64 aarch64; do
  bin=${BINS[$arch]}
  echo "==> $APP ($arch) a partir de $bin"

  build=$(mktemp -d)/build
  # O runtime faz o papel de SDK: não há nada para compilar.
  flatpak build-init --arch="$arch" "$build" "$APP" "$RUNTIME" "$RUNTIME" "$RUNTIME_VERSION"
  install -Dm755 "$bin" "$build/files/bin/tmuxlive"
  flatpak build-finish "$build" --share=network --command=tmuxlive
  flatpak build-export --arch="$arch" --gpg-sign="$KEY" "$REPO" "$build" "$BRANCH"
done

flatpak build-update-repo --generate-static-deltas --prune --gpg-sign="$KEY" --title="TmuxLive" "$REPO"
