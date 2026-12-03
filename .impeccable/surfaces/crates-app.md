---
version: 1
slug: "crates-app"
primary_target: "crates/app"
related_targets: []
---

# Surface brief: TmuxLive app (`crates/app`)

Mode: Operate. Audience: solo dev/sysadmin with several VPS, working inside tmux sessions for long stretches. Job: get from opening the app to typing inside the right session in seconds, and trust that nothing is lost when a connection drops. Constraints: egui (native, OpenGL), Linux/macOS/Windows with one look, pt-BR and en via Fluent catalogs, keyboard-first users.

Unresolved: none blocking; icon remains unconfirmed (PRODUCT.md).

## Direction contract

THESIS: The connection is the product. Every server and every terminal wears its link state as a drawn line: continuous when secure, open when exposed (no HTTPS), travelling when reconnecting, cut when down. Refuses the category default of a neutral dev-tool shell with traffic-light dots and a red error wall.

OWN-WORLD: Deep slate rail (#14181f) beside a near-black terminal field (#0e1014); cool off-white text (#dfe4ea), muted steel secondary (#9aa4b0). State colours only for state: link green #4cc38a, exposed amber #e3a53c, reconnecting blue #6aa8ff, down red #e5655c. One system sans for UI, monospace only for terminal content. 24 px rows, compact density, drawn line glyphs instead of icon fonts.

STORY: The visitor sees every server and its link at a glance, opens a session with one click, works in the terminal, and when the link breaks sees the line travelling and the words "the session is still on the server" instead of losing the tab.

FIRST VIEWPORT: Left rail ~260 px: header "Servers" with add button; each server row = link glyph + name + session count, sessions indented below; offline servers collapse to one muted line with countdown. Right: tab strip with link glyphs per tab, then the terminal; the terminal's top edge is a full-width 2 px line in the active tab's link colour. Status bar: active link summary left, language, font size, help, version right. Primary action: click a session row.

FORM: pinned by the user, no roll. seed: none (pinned) "Identity through the connection: create a visual language of its own from the connection state (secure, exposed, reconnecting, down), applied to the server, the tab and the terminal."

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
