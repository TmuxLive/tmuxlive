# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

The client is a graphical desktop app (egui) with the same look on Linux, macOS
and Windows; it does not follow each system's visual conventions. The only web
surface is the installation page.

## Users

A dev or sysadmin who works alone and maintains their own VPSes (personal
projects, freelance work, small SaaS). They want to get back to those machines'
tmux sessions from their own computer, without setting up and maintaining SSH
for each one, and without fear of losing what is running.

Teams, shared accounts and per-person permissions are not the audience today.

## Product Purpose

Manage the tmux sessions of several VPSes from your computer: see servers,
sessions, windows and panes, open a live session, create, split, rename and
kill, all without SSH.

Success: open the app and be inside a session on any server within seconds,
certain that closing the window or losing the connection brings nothing down.

## Positioning

The four confirmed differentiators against ssh + tmux or SSH clients:

- **No exposed SSH:** the server speaks HTTPS with a token and listens only on
  loopback; outside access goes through Cloudflare Tunnel, a TLS reverse proxy
  or an SSH tunnel. No port has to be open on the VPS.
- **Sessions never die:** closing a tab only detaches; `exit` in the last shell
  restarts the shell instead of destroying the session (exit guard).
- **Several servers:** the sessions of N servers are visible and usable at the
  same time, in the same window.
- **Trivial install:** one command or one package per platform, with signed
  auto-update.

## Operating Context

- **On the VPS (Linux):** `tmuxlive-server`, running as the same user that owns
  the tmux sessions, as a systemd user service. Listens on `127.0.0.1:7681`.
  Installed with `install.sh … server`, apt, dnf or the AUR.
- **Exposure:** Cloudflare Tunnel (`cloudflared`, optionally with Cloudflare
  Access and a service token), an HTTPS reverse proxy (nginx) or an SSH tunnel.
  The server token lives in `~/.config/tmuxlive/token`.
- **On the user's machine:** the `tmuxlive` app (Linux with glibc 2.35+, macOS,
  Windows). Servers are saved in `client.toml` (name, URL, token and the Access
  service token, if any), with mode 600.
- **Distribution channels:** GitHub Releases (`SHA256SUMS` signed with
  Ed25519), apt/dnf/Flatpak repositories on GitHub Pages, the AUR, Homebrew and
  a per-user MSI on Windows. The installation page lives on the same Pages site
  as the repositories. Every merge to `main` publishes a release.

## Capabilities and Constraints

- **Server API:** tmux sessions, windows and panes (list, create, rename,
  select, split, zoom, kill, send keys, capture) and one WebSocket per session
  for the live terminal, with a ping every 30 s to get through proxies with an
  idle timeout.
- **Security:** whoever has the token has a shell on the VPS. The interface
  warns when the connection does not use HTTPS. Updates are only accepted with
  a valid signature.
- **Decided on 2026-12-03:** the graphical app is the only client. The old
  terminal `tmuxlive` (TUI and CLI subcommands) was removed; the app took the
  `tmuxlive` name in every package, and login, servers and all actions live in
  the window.
- **Decided on 2026-12-03:** the app interface is bilingual (Brazilian
  Portuguese and English): every string lives in the Fluent catalogs
  `crates/client/locales/{pt-BR,en}/main.ftl`, following the system language by
  default, with the choice saved in `client.toml`.
- **Decided on 2026-12-03:** the installation page is bilingual like the app:
  English in the HTML, Portuguese from a catalog in the page, following the
  browser language, with a picker in the status bar ("Auto · en").
- **Decided on 2026-12-03:** everything else is English only: README, design
  docs, code comments, server and auto-update messages, CI and packaging.
- **Stays:** the installation page (`packaging/site/index.html`) and
  `tmuxlive-server` with its command-line options.
- **Auto-update:** the app and the server update themselves when installed
  standalone (`install.sh`, MSI); through package managers, they only notify.

## Brand Commitments

- Name: **TmuxLive** (the server is `tmuxlive-server`; the app shows up as
  "TmuxLive" in menus).
- App ID: `io.github.TmuxLive.tmuxlive`.
- Current icon: `packaging/desktop/tmuxlive.svg` (made together with the
  graphical app; not yet confirmed as final).
- MIT license.

## Evidence on Hand

- README with installation, security, tunnel and API: `README.md`.
- Deploy configuration: `deploy/cloudflared/config.yml`, `deploy/nginx.conf`,
  `packaging/systemd/tmuxlive-server.service`.
- There are no testimonials, customers, usage numbers, benchmarks or published
  screenshots. None of that may be invented.

## Product Principles

1. **The session belongs to the user.** Closing, disconnecting or quitting
   never kills a session; killing takes an explicit, confirmed action.
2. **Secure by default.** Loopback, HTTPS and the token are the normal path;
   the interface never makes an insecure shortcut easier and says when the
   connection is exposed.
3. **Several servers are the normal case.** Every screen is designed for N
   servers, including those that are down.
4. **From zero to terminal without friction.** Installing, adding a server and
   opening a session should take minutes the first time and seconds after that.
5. **Truly bilingual.** Portuguese and English get the same care in the app and
   on the installation page; no hard-coded string in a single language.
