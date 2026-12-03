#!/bin/sh
cat <<'MSG'

tmuxlive-server instalado. Para ativar, como o SEU usuário (não root):

  systemctl --user daemon-reload
  systemctl --user enable --now tmuxlive-server
  sudo loginctl enable-linger "$USER"     # opcional: roda sem você logado
  cat ~/.config/tmuxlive/token            # token para adicionar o servidor no app

Atualizações chegam pelo gerenciador de pacotes; o servidor se reinicia
sozinho após o upgrade (sem derrubar as sessões tmux).
MSG
