#!/bin/sh
cat <<'MSG'

tmuxlive-server installed. To enable it, as YOUR user (not root):

  systemctl --user daemon-reload
  systemctl --user enable --now tmuxlive-server
  sudo loginctl enable-linger "$USER"     # optional: keeps running while you are logged out
  cat ~/.config/tmuxlive/token            # token for adding the server in the app

Updates arrive through the package manager; the server restarts itself
after an upgrade (without killing the tmux sessions).
MSG
