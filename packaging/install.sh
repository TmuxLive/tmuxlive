#!/bin/sh
# Instalador independente do TmuxLive (binário que se atualiza sozinho).
#
#   curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- server
#   curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- client
#
# Instala em ~/.local/bin (mude com TMUXLIVE_PREFIX). Para o servidor, também
# instala e ativa o serviço systemd do usuário; para o app (client), no Linux,
# também o atalho no menu de aplicativos. Verifica a assinatura Ed25519
# do manifesto da release e o SHA-256 do pacote antes de instalar.
set -eu

REPO=TmuxLive/tmuxlive
WHAT=${1:-client}
PREFIX=${TMUXLIVE_PREFIX:-$HOME/.local/bin}
# Chave pública de assinatura das releases (preenchida ao publicar este script).
PUBKEY="@RELEASE_PUBKEY@"

say() { printf '%s\n' "$*"; }
die() { printf 'erro: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "o comando '$1' é necessário"; }

case "$WHAT" in client | server) ;; *) die "uso: install.sh [client|server]" ;; esac

os=$(uname -s)
arch=$(uname -m)
case "$os-$arch" in
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-musl ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  *) die "plataforma não suportada: $os $arch" ;;
esac
[ "$WHAT" = server ] && [ "$os" != Linux ] && die "o servidor só roda em Linux"
# no Linux, o servidor é estático (musl) e o app usa a glibc do sistema
if [ "$WHAT" = client ] && [ "$os" = Linux ]; then
  target=$(printf '%s' "$target" | sed 's/-musl$/-gnu/')
fi
need curl
need tar

tag=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" |
  sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)
[ -n "$tag" ] || die "não foi possível descobrir a versão mais recente"
name="tmuxlive-$tag-$target.tar.gz"
base="https://github.com/$REPO/releases/download/$tag"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM
say "baixando $name ..."
curl -fsSL -o "$tmp/$name" "$base/$name"
curl -fsSL -o "$tmp/SHA256SUMS" "$base/SHA256SUMS"
curl -fsSL -o "$tmp/SHA256SUMS.sig" "$base/SHA256SUMS.sig"

# 1) assinatura do manifesto (Ed25519; exige OpenSSL 3+)
case "$PUBKEY" in
  @*) say "aviso: este instalador não tem chave pública; assinatura NÃO verificada" ;;
  *)
    if command -v openssl >/dev/null 2>&1 && openssl version | grep -q '^OpenSSL [3-9]'; then
      # prefixo DER de uma chave pública Ed25519 + os 32 bytes da chave
      printf -- '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEA%s\n-----END PUBLIC KEY-----\n' "$PUBKEY" >"$tmp/pub.pem"
      openssl base64 -d -A -in "$tmp/SHA256SUMS.sig" -out "$tmp/sig.bin"
      openssl pkeyutl -verify -pubin -inkey "$tmp/pub.pem" -rawin -in "$tmp/SHA256SUMS" \
        -sigfile "$tmp/sig.bin" >/dev/null 2>&1 || die "ASSINATURA INVÁLIDA no manifesto da release"
      say "assinatura verificada"
    else
      say "aviso: OpenSSL 3+ não encontrado; assinatura não verificada (só o SHA-256)"
    fi
    ;;
esac

# 2) SHA-256 do pacote contra o manifesto
expected=$(awk -v n="$name" '$2 == n || $2 == "*" n { print $1 }' "$tmp/SHA256SUMS")
[ -n "$expected" ] || die "o manifesto não lista $name"
if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum "$tmp/$name" | awk '{print $1}')
else
  actual=$(shasum -a 256 "$tmp/$name" | awk '{print $1}')
fi
[ "$expected" = "$actual" ] || die "SHA-256 não confere para $name"

tar -xzf "$tmp/$name" -C "$tmp"
dir="$tmp/tmuxlive-$tag-$target"
mkdir -p "$PREFIX"

if [ "$WHAT" = client ]; then
  install -m 755 "$dir/tmuxlive" "$PREFIX/tmuxlive"
  say "TmuxLive $tag instalado em $PREFIX/tmuxlive"
  if [ "$os" = Linux ]; then
    data=${XDG_DATA_HOME:-$HOME/.local/share}
    app=io.github.TmuxLive.tmuxlive
    mkdir -p "$data/applications" "$data/icons/hicolor/scalable/apps" "$data/icons/hicolor/256x256/apps"
    # caminho completo no Exec: ~/.local/bin pode não estar no PATH da sessão gráfica
    sed "s|^Exec=.*|Exec=$PREFIX/tmuxlive|" "$dir/share/applications/$app.desktop" \
      >"$data/applications/$app.desktop"
    cp "$dir/share/icons/hicolor/scalable/apps/$app.svg" "$data/icons/hicolor/scalable/apps/"
    cp "$dir/share/icons/hicolor/256x256/apps/$app.png" "$data/icons/hicolor/256x256/apps/"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" || true
    say "atalho \"TmuxLive\" adicionado ao menu de aplicativos"
  fi
  say "abra o TmuxLive e adicione seu servidor pelo botão +"
  say "o app verifica e instala atualizações assinadas sozinho"
else
  need tmux
  install -m 755 "$dir/tmuxlive-server" "$PREFIX/tmuxlive-server"
  unit_dir="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
  mkdir -p "$unit_dir"
  sed "s|%h/.local/bin/tmuxlive-server|$PREFIX/tmuxlive-server|" \
    "$dir/deploy/tmuxlive-server.service" >"$unit_dir/tmuxlive-server.service"
  say "tmuxlive-server $tag instalado em $PREFIX/tmuxlive-server"
  if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload
    systemctl --user enable --now tmuxlive-server
    sleep 1
    say "serviço ativo. Token de acesso: ${XDG_CONFIG_HOME:-$HOME/.config}/tmuxlive/token"
    say "para rodar mesmo sem você logado: sudo loginctl enable-linger $(id -un)"
  else
    say "systemd não encontrado; inicie com: $PREFIX/tmuxlive-server --token-file ~/.config/tmuxlive/token"
  fi
  say "o servidor verifica e instala atualizações assinadas sozinho (desligue com --no-auto-update)"
fi

case ":$PATH:" in *":$PREFIX:"*) ;; *) say "aviso: $PREFIX não está no seu PATH" ;; esac
