# TmuxLive

The **tmux** sessions of your VPSes in one window, without SSH.
A Rust monorepo with two programs:

| Crate | Binary | Where it runs |
|---|---|---|
| `crates/server` | `tmuxlive-server` | on the VPS, next to tmux |
| `crates/app` | `tmuxlive` | on your machine (Linux, macOS, Windows) |
| `crates/client` | — | the app's library: API, saved servers, live terminal |
| `crates/proto` | — | shared types (API and terminal protocol) |

The app shows several servers at once, with their sessions, windows and panes,
and opens sessions in live terminal tabs.

## Installation

Full instructions at **https://tmuxlive.github.io/tmuxlive/**.

| Where | App `tmuxlive` | Server `tmuxlive-server` | Updates |
|---|---|---|---|
| Debian/Ubuntu | `apt install tmuxlive` | `apt install tmuxlive-server` | `apt upgrade` |
| Fedora/RHEL/openSUSE | `dnf install tmuxlive` | `dnf install tmuxlive-server` | `dnf upgrade` |
| Arch | `yay -S tmuxlive-bin` | `yay -S tmuxlive-server-bin` | `yay -Syu` |
| Flatpak | `flatpak install tmuxlive io.github.TmuxLive.tmuxlive` | — | `flatpak update` |
| macOS | `brew install tmuxlive/tap/tmuxlive` | — | `brew upgrade` |
| Windows | `.msi` from the [release](https://github.com/TmuxLive/tmuxlive/releases/latest) | — | automatic |
| Any Linux | `install.sh … client` | `install.sh … server` | automatic |

```sh
# server on a VPS, in one command (self-updating binary + systemd service):
curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- server
# app on any Linux, without root (binary + application menu entry):
curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- client
```

On Linux, the app needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12,
Fedora 36 onward) and OpenGL with Wayland or X11.

### Auto-update

- **Standalone install** (`install.sh`, MSI on Windows): the program updates
  itself. The app checks once a day on launch (the new version takes effect
  when it is reopened); clicking the version, in the corner of the status bar,
  checks right away. The
  server checks every 6 h and restarts once no terminals are open, without
  killing the tmux sessions.
- **Through a package manager** (apt, dnf, AUR, Flatpak, Homebrew): the
  manager updates it; the program only tells you a new version exists. The
  server restarts itself after an `apt upgrade`/`dnf upgrade`.
- Server, right now: `tmuxlive-server update`.
- To turn it off: `auto_update = false` in `client.toml`,
  `TMUXLIVE_NO_AUTO_UPDATE=1` (accepts `1`/`true`/`yes`/`on`) or
  `tmuxlive-server --no-auto-update`.
- **Security:** only newer versions whose `SHA256SUMS` has a valid Ed25519
  signature (public key embedded in the binary, `keys/release-signing.pub`) and
  whose package matches the manifest are accepted.

**Coming from v0.4 or earlier:** `tmuxlive` used to be a terminal client (TUI
and CLI) and has been replaced by the app. Through package managers, the
regular update brings the app. If you installed with `install.sh`, run it once
more (`… | sh -s -- client`). The old single-server `client.toml` is not
converted: add your servers again with the **+** button.

### Publishing a version (maintainers)

1. Once: `bash scripts/setup-release-secrets.sh` (generates the keys, creates
   the secrets, the Homebrew tap and AUR access, and enables Pages), then
   commit `keys/release-signing.pub` and `keys/packages.asc`.
2. Merge into `main`: every merge becomes a release. The `Automatic release`
   workflow bumps the patch (0.5.0 → 0.5.1), commits "Version X" to `main`,
   creates the tag and publishes everything. For a minor or major version,
   bump `version` in `Cargo.toml` in the PR itself; since it has no tag yet,
   CI uses that version instead of bumping the patch. A `v*` tag pushed by
   hand also publishes.

The `Release` workflow builds the server for Linux (x86_64/ARM, static) and
the app for Linux (glibc), macOS and Windows, produces deb/rpm/Arch/MSI/Flatpak
packages, and publishes the release with the signed `SHA256SUMS`, the
repositories on Pages, the Homebrew formula and the AUR packages.

## Building

Requires Rust ≥ 1.88 (and, on Linux, cmake and a C compiler for TLS).

```sh
cargo build --release
# binaries in target/release/tmuxlive-server and target/release/tmuxlive
```

## Server (on the VPS)

```sh
install -Dm755 target/release/tmuxlive-server ~/.local/bin/
tmuxlive-server --token-file ~/.config/tmuxlive/token   # generates the token on the first run
cat ~/.config/tmuxlive/token
```

Run it as the **same user** that owns the tmux sessions. To run it as a
service, see `deploy/tmuxlive-server.service`.

| Option | Variable | Default |
|---|---|---|
| `--bind` | `TMUXLIVE_BIND` | `127.0.0.1:7681` |
| `--token` | `TMUXLIVE_TOKEN` | generated on start and shown in the log |
| `--token-file` | `TMUXLIVE_TOKEN_FILE` | — |
| `--socket` | `TMUXLIVE_SOCKET` | tmux's default socket |
| `--tmux-bin` | `TMUXLIVE_TMUX_BIN` | `tmux` |
| `--no-exit-guard` | `TMUXLIVE_NO_EXIT_GUARD` | guard on |
| `--no-auto-update` | `TMUXLIVE_NO_AUTO_UPDATE` | auto-update on |
| `--update-interval-hours` | `TMUXLIVE_UPDATE_INTERVAL_HOURS` | `6` |

### `exit` guard

By default, the server keeps `exit` (or `Ctrl-d`) in a session's **last shell**
from destroying the session: the shell restarts in the same pane. In extra
panes and windows, `exit` still closes just that pane. To end a session on
purpose, use **Kill session…** from the right-click menu in the app.

This is done with `remain-on-exit on` and a `pane-died` hook on the tmux server
(they apply to all of its sessions). Use `--no-exit-guard` to turn it off.

**Security:** whoever has the token has a shell on the VPS. The server only
listens on `127.0.0.1`. To reach it from outside, use one of these:

- **SSH tunnel** (simplest, nothing exposed):
  `ssh -N -L 7681:127.0.0.1:7681 user@vps` and use `http://127.0.0.1:7681` in the app
- **HTTPS reverse proxy**: see `deploy/nginx.conf` and use `https://...` in the app
- **Cloudflare Tunnel** (HTTPS without opening ports on the VPS): see below

### Cloudflare Tunnel

`cloudflared` runs on the VPS and opens an outbound connection to Cloudflare,
which publishes `https://tmux.yourdomain.com` and forwards the requests
(including the terminal WebSocket) to `tmuxlive-server` on `127.0.0.1:7681`.
No port is opened in the firewall and the token only travels inside TLS.
Requires a domain on Cloudflare.

**From the dashboard** (Zero Trust → Networks → Tunnels → *Create a tunnel*,
Cloudflared type): install the connector with the command the dashboard shows
(`sudo cloudflared service install <token>`) and, under *Public Hostname*, point
`tmux.yourdomain.com` to the `HTTP` service → `127.0.0.1:7681`.

**From the command line**: follow the comments in `deploy/cloudflared/config.yml`.

Then, in the app, add the server with the URL `https://tmux.yourdomain.com`.

Keep the server on `127.0.0.1` (the default) and close port 7681 in the
firewall: access then only goes through the tunnel. The server pings the
WebSocket every 30 s, so idle terminals are not dropped by Cloudflare's idle
timeout (~100 s).

**Cloudflare Access (optional, recommended):** so that only holders of a
credential reach the server, create a *Service Token* under Zero Trust →
Access and a *Self-hosted* application for `tmux.yourdomain.com` with a
**Service Auth** policy that includes that token. In the app, when adding or
editing the server, fill in **Cloudflare Access** with the Client ID and the
Client Secret: the app sends the `CF-Access-Client-Id`/`CF-Access-Client-Secret`
headers on every request.

## App (on your machine)

Open **TmuxLive** from the application menu (or run `tmuxlive`). With no saved
servers, the app shows the three steps (install the server, expose it over
HTTPS, get the token) and the **Add server** button, which tests the connection
before saving (or saves anyway, if the server is down right now).

- **The connection line:** every server, every tab and the terminal's edge show
  the link state as a drawn line: solid (secure), open in the middle (no HTTPS:
  the token travels unencrypted), a moving dash (connecting or reconnecting)
  and cut (down).
- **Opening:** click a session, window or pane; the arrow only expands. Each
  session opens in a tab; closing the tab does not end the session.
- **Dropped connection:** the tab stays, with the last frame, and reconnects on
  its own (after 1, 2, 4, 8 and then every 15 s) or with **Reconnect now**.
- **Actions:** the **⋯** button or a right click on servers, sessions, windows
  and panes. Killing something asks for confirmation with its name and server,
  and Enter cancels.
- **Terminal:** drag to select, double-click selects a word, Ctrl+C copies the
  selection (with nothing selected it interrupts the program) and Ctrl+V pastes;
  Ctrl+Shift+C/V and Shift+Insert also work. The mouse wheel scrolls the
  pane's history (tmux copy-mode; needs tmuxlive-server 0.5+).

| Shortcut | Action |
|---|---|
| Ctrl+Shift+P | go to any session, on any server |
| Ctrl+Shift+T | new session on the current server |
| Ctrl+Shift+W | close the tab (the session keeps running) |
| Ctrl+PgUp / Ctrl+PgDn | previous / next tab |
| Ctrl+Shift+= / − / 0 | larger, smaller, default font |
| F1 | help (all shortcuts) |

On macOS, use Cmd instead of Ctrl in the Shift shortcuts.

The interface is in English and Portuguese: it follows the system language or
the choice in the status bar's picker. Servers, language and font size are kept
in `client.toml`, in the system configuration directory (`~/.config/tmuxlive`
on Linux, `~/Library/Application Support/tmuxlive` on macOS,
`%APPDATA%\tmuxlive` on Windows), with mode 600 and a copy of the previous
version in `client.toml.bak`. If the file cannot be read, the app writes
nothing until it is fixed. On a first install the server list is empty.

Symbols, CJK and Nerd Fonts icons use the fonts installed on the system.

### tmux status bar colors

tmux's default green status bar clashes with the app. A quiet theme, in the
VPS's `~/.tmux.conf`:

```
set -g status-style "bg=#14181f,fg=#9aa4b0"
set -g window-status-current-style "fg=#dfe4ea,bold"
set -g pane-active-border-style "fg=#55667c"
set -g pane-border-style "fg=#363f4c"
```

## HTTP API

The app uses this API, and it can also be called directly (e.g. with `curl`).
Send `Authorization: Bearer <token>` on every call.

```
GET    /api/info                         tmux and server versions
GET    /api/tree                         sessions with windows and panes
GET    /api/sessions
POST   /api/sessions                     {name, cwd?, command?}  → {id}
PATCH  /api/sessions/{sid}               {name}
DELETE /api/sessions/{sid}
GET    /api/sessions/{sid}/windows
POST   /api/sessions/{sid}/windows       {name?, cwd?, command?} → {id}
PATCH  /api/windows/{wid}                {name}
POST   /api/windows/{wid}/select
DELETE /api/windows/{wid}
GET    /api/windows/{wid}/panes
POST   /api/panes/{pid}/split            {horizontal?, cwd?, command?} → {id}
POST   /api/panes/{pid}/select
POST   /api/panes/{pid}/zoom
DELETE /api/panes/{pid}
POST   /api/panes/{pid}/keys             {keys, literal?=true, enter?=false}
POST   /api/panes/{pid}/scroll           {lines}  > 0 goes back in history (copy-mode)
GET    /api/panes/{pid}/capture          ?lines=0&escapes=false  → text
GET    /ws/attach/{sid}                  ?cols=&rows=  terminal WebSocket
```

On the WebSocket, binary messages carry keyboard bytes and bring back the
terminal output. Text messages `{"type":"resize","cols":N,"rows":N}` set the size.

## AI (opt-in, in the app)

AI features are off by default and run in the desktop app, never in
`tmuxlive-server`. The foundation lives in `crates/ai` (`tmuxlive-ai`):
a provider trait with a deterministic offline stub as the default,
secret redaction before any text reaches a provider, and an explicit
approval model — sending keys or killing a session, window or pane
always requires confirmation. See `docs/ai/OVERVIEW.md`.

## License

TmuxLive is open source under the [MIT license](LICENSE): you can use, copy,
modify and distribute it, including commercially, as long as the copyright and
license notice go along.
