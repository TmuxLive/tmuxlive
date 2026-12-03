---
name: TmuxLive
description: The tmux sessions of several VPSes in one window; the connection is the product.
colors:
  rail: "#14181f"
  field: "#0e1014"
  surface: "#1b2029"
  hover: "#242b36"
  selected: "#2a3647"
  border: "#363f4c"
  edge: "#646e7d"
  focus: "#55667c"
  text: "#dfe4ea"
  muted: "#9aa4b0"
  faint: "#808a97"
  terminal-fg: "#d4d9e0"
  link-secure: "#4cc38a"
  link-exposed: "#e3a53c"
  link-reconnect: "#6aa8ff"
  link-down: "#e5655c"
  danger: "#b83f36"
  scrim: "rgba(0, 0, 0, 0.59)"
typography:
  heading:
    fontFamily: "system sans-serif (fontconfig sans-serif Regular; Helvetica on macOS; Segoe UI on Windows)"
    fontSize: "17px"
    fontWeight: 400
  body:
    fontFamily: "system sans-serif (fontconfig sans-serif Regular; Helvetica on macOS; Segoe UI on Windows)"
    fontSize: "14px"
    fontWeight: 400
  label:
    fontFamily: "system sans-serif (fontconfig sans-serif Regular; Helvetica on macOS; Segoe UI on Windows)"
    fontSize: "12px"
    fontWeight: 400
  mono:
    fontFamily: "Hack (bundled with egui), with system fonts as fallback"
    fontSize: "13px"
    fontWeight: 400
  terminal:
    fontFamily: "Hack (bundled with egui), with system fonts as fallback"
    fontSize: "14px"
    fontWeight: 400
rounded:
  control: "5px"
  menu: "6px"
  window: "8px"
spacing:
  item-y: "4px"
  item-x: "8px"
  menu: "6px"
  indent: "16px"
  window: "18px"
  dialog: "22px"
  card: "24px"
  target: "24px"
components:
  button:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
    height: "24px"
  button-hover:
    backgroundColor: "{colors.hover}"
    textColor: "{colors.text}"
  button-active:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.text}"
  button-primary:
    backgroundColor: "{colors.text}"
    textColor: "{colors.field}"
    rounded: "{rounded.control}"
    padding: "4px 10px"
    height: "24px"
  button-danger:
    backgroundColor: "{colors.danger}"
    textColor: "#ffffff"
    rounded: "{rounded.control}"
    padding: "4px 10px"
    height: "24px"
  icon-button:
    textColor: "{colors.muted}"
    rounded: "{rounded.control}"
    size: "24px"
  icon-button-hover:
    backgroundColor: "{colors.hover}"
    textColor: "{colors.text}"
  input:
    backgroundColor: "{colors.field}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    typography: "{typography.body}"
  tab:
    backgroundColor: "{colors.field}"
    textColor: "{colors.muted}"
    rounded: "{rounded.control}"
    padding: "0 8px"
    height: "26px"
  tab-selected:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.text}"
  dialog:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.window}"
    padding: "22px"
  card:
    backgroundColor: "{colors.rail}"
    textColor: "{colors.text}"
    rounded: "{rounded.window}"
    padding: "24px"
    width: "540px"
  status-bar:
    backgroundColor: "{colors.rail}"
    textColor: "{colors.muted}"
    padding: "2px 10px"
    height: "35px"
---

# Design System: TmuxLive

## Overview

**Creative North Star: "The Link Line"**

TmuxLive is a native app (egui, OpenGL) with the same look on Linux, macOS and Windows, following no system's conventions. The whole identity comes from a single idea: every server, every tab and every terminal shows the connection state as a drawn line. The line's shape changes along with its color (solid, open in the middle, a moving dash, cut), so the state never depends on color alone. The same line, at full width, is the terminal's top edge.

Everything else is deliberately quiet. A dark slate sidebar rail next to a near-black terminal field, cool white and steel-gray text, compact density with 24 px targets, the system sans-serif for the interface and monospace only where there is a terminal or literal data. There is no brand color: green, amber, blue and red exist only for state. Hierarchy comes from tone (text, muted, faint) and size, never from weight.

The refusal confirmed by the direction contract: the neutral dev-tool shell with traffic-light dots and a red error wall. When the link drops, the user sees the line moving and the sentence "The session is still running on the server", not a lost tab.

**Key Characteristics:**
- Link state is drawn (a line), not written with a colored dot.
- Color only for state; cool neutrals for everything else.
- Compact density: 24 px target, 8 × 4 px spacing.
- A single font weight (Regular); hierarchy through tone and size.
- Icons drawn with a 1.6 px stroke, no icon font.
- Flat, with a soft shadow only on windows and menus that float.

## Colors

Cool slate neutrals, from near-black to bluish white, and four saturated state colors that only appear when there is something to say about the connection or an action.

### Primary
The state colors take the role an accent would play in other systems. None of them decorates.

- **Link Green** (link-secure): secure connection (HTTPS or loopback). Solid line; success notice in the status bar. 8:1 on the rail.
- **Exposed Amber** (link-exposed): connected without HTTPS, the token travels unencrypted. Line open in the middle; `warn-http` notice in the server dialog; "Update available" and help notices. 8.2:1 on the rail.
- **Reconnecting Blue** (link-reconnect): connecting or reconnecting. A moving dashed line; state text in the status bar; egui's hyperlink color. 7.3:1 on the rail.
- **Down Red** (link-down): down and error. Cut line; error notice in the status bar; destructive menu items ("Kill session…", "Close window…", "Remove server…") in red text. 5.4:1 on the rail.

### Secondary
- **Destructive Red** (danger): only the fill of the destructive confirmation button, with white text (5.5:1). Darker than Down Red so it can hold white text.

### Neutral
- **Rail Slate** (rail): sidebar rail, status bar, the centered card of empty screens.
- **Terminal Field** (field): background of the terminal and the central area, text field background, unselected tabs, primary button text. Also the emulator's default background color.
- **Surface** (surface): dialogs, menus, reconnect banner, buttons at rest.
- **Hover** (hover): button and icon button background under the pointer or with keyboard focus.
- **Selected** (selected): active tab, pressed button, text selection (including selected cells in the terminal).
- **Border** (border): 1 px outline of dialogs and menus, tree guides and separators. Guides and separators are decorative (indent and spacing also convey the structure), so they stay quiet (≈1.7:1) and outside the 3:1 requirement; everything that identifies a control uses Edge.
- **Edge** (edge): 1 px outline of buttons, fields and cards; 3:1 on the rail and the field, so a control is recognizable without its fill. The active tab uses the outline in muted, which also gives 3:1 against its own selected fill.
- **Focus** (focus): 1 px hover outline on controls; terminal focus ring. Keyboard focus in the rail differs from hover: a 2 px outline in text.
- **Text** (text): primary text, online server names, open sessions, primary button fill.
- **Muted** (muted): secondary text, 7:1 on the rail. Servers that are down, closed sessions, unselected tabs, icons at rest, a row's secondary state.
- **Faint** (faint): tertiary text, ≥ 4.5:1 on rail, field and surface (4.7:1 on surface). "default" and "open" marks, counts, field help, error details.
- **Terminal Text** (terminal-fg): the emulator's default foreground color.

### Terminal ANSI palette
The 16 xterm indexes belong to the app and talk to the states: red 1 = Down Red, green 2 = Link Green. Values: `#1e2229 #e5655c #4cc38a #e3c04c #4f8fe8 #c678dd #3fb8c9 #d4d9e0` (0–7) and `#6c7682 #ff7b72 #6edba3 #f2d36b #79adff #d995ec #63d2e0 #ffffff` (8–15). Indexes 16–255 follow xterm's standard cube and gray ramp. Bold on 0–7 brightens to 8–15; `dim` multiplies the foreground by 0.6.

### Named Rules
**The Color-Only-For-State Rule.** Green, amber, blue and red only appear to say something: link state, an action's success or error, a destructive action or a notice that needs attention. None of these hues decorates, brands or highlights navigation. The primary action is white (text on field), not colored.

**The Calm-When-Secure Rule.** When the link is secure, the state text in the status bar stays muted; only states that need attention get colored text. The green line is still there.

## Typography

**Body Font:** the system's Regular sans-serif (fontconfig `sans-serif:style=Regular` on Linux, Helvetica on macOS, Segoe UI on Windows), with egui's Ubuntu Light as fallback.
**Label/Mono Font:** Hack (bundled with egui), followed by system fonts that cover ✓, Powerline separators, Nerd Fonts icons, braille and CJK.

**Character:** the system's own font makes the interface feel like a tool, with no typographic voice; monospace marks what is literal (terminal, commands, shortcuts).

### Hierarchy
- **Heading** (Regular, 17 px): dialog, help and empty-screen titles. There is no larger size.
- **Body** (Regular, 14 px): all interface text, button labels, names in the rail, tabs, status bar.
- **Label** (Regular, 12 px): marks and metadata ("default", "open", counts), the state of a server that is down, field help, error details, panes.
- **Mono** (Regular, 13 px): literal data outside the terminal: the token command, code lines on the welcome card, shortcuts in Help.
- **Terminal** (Regular, 14 px by default, adjustable from 9 to 28 px with A− / A+ and saved in the configuration).

### Named Rules
**The One-Weight Rule.** Everything is Regular. Hierarchy comes from tone (text, muted, faint) and size (17/14/12), not bold. `strong()` in the code does not change the weight; with an explicit color, it changes nothing.

**The Monospace-Means-Literal Rule.** Monospace only in the terminal and in text the user copies or types verbatim. Labels, titles and states use the sans-serif.

## Layout

A window with three fixed regions, designed for N servers:

- **Sidebar rail** on the left: 270 px by default, resizable, 200 px minimum; inner margin 10 px horizontal and 4 px vertical. A "Servers" header with an add button; each server is a collapsible row (16 × 18 px link line, name, "default" mark, count when collapsed, + and ⋯ buttons on the right) with its sessions indented below and the windows and panes inside them. A server that is down shows a 12 px line with the countdown and the retry button. The filter only appears from a handful of servers on. 6 px between servers.
- **Central area** in terminal field with a 4 px margin: tab strip, 4 px, terminal. With no tabs, a centered card (540 px max width, 14% of the height above it) with the welcome, a configuration error or the list to open a session.
- **Status bar** at the bottom: 35 px high, 2 × 10 px margin. The active link summary is always on the left (line, server · session, state text), followed by the current notice after a separator; on the right Help, language, separator, A− size A+, update available and the "Click the terminal to type" hint.

Rhythm: 8 px horizontal and 4 px vertical spacing between items; 16 px indent per level; vertical breathing room of 4, 6, 8, 10, 12, 14 and 16 px inside dialogs and cards. The terminal draws its cells 6 px from the left and 8 px from the top. The server dialog is 460 px wide; Help, 600 px. Dialogs and Help sit on a ~60% black scrim, and what is behind them neither reacts nor shows tooltips.

**Site (`packaging/site`)**: the installation and documentation page uses the app's tokens and anatomy, so visitors recognize the window: a section rail on the left (264 px, fixed), a strip with one tab and the 2 px connection edge, content on field with an 820 px reading column, and a 36 px status bar at the bottom, with the language picker ("Auto · en", English, Português) as in the app. Below 860 px the rail becomes a horizontal band at the top and the tab strip goes away. On the site the line only appears where it describes state (legend, app thumbnail, bar), never as navigation decoration.

### Named Rules
**The 24-Pixel Rule.** Every clickable target is at least 24 × 24 px (egui's interaction size and the icon buttons' size).

## Elevation & Depth

Flat by default. Depth comes from tone: field (darkest) under the rail, surface above both, hover and selected above surface, each step a little lighter and bluer. Shadows exist only on what floats over the window.

### Shadow Vocabulary
- **Window** (`0 8px 24px rgba(0,0,0,0.43)`, alpha 110/255): dialogs, Help, reconnect banner.
- **Popup** (`0 4px 12px rgba(0,0,0,0.35)`, alpha 90/255): ⋯ menus, context menus, tooltips, language picker.

### Named Rules
**The Tonal-Stack Rule.** Fixed surfaces (rail, bar, central area, tabs, cards) have no shadow; they separate by tone and, when needed, by a 1 px border. Shadows are only for what floats.

## Shapes

Subtly rounded corners in three steps: 5 px on controls (buttons, fields, tabs, icon buttons, focus), 6 px on menus, 8 px on dialogs, windows and cards. Borders are always 1 px. The terminal and its cells are square (radius 0), and so is the terminal's focus ring.

The link line is the signature shape: a horizontal line 2.5 px thick at glyph size and 2 px at full width, with no decorative rounded caps.

## Components

### The Link Line (signature)
The same drawing at three scales: a 14–16 px glyph in the rail, tabs, status bar, quick switcher and HTTP warning; and a full-width 2 px top edge on the terminal, in the active tab's link color. It has a tooltip with the state text.

| State | Color | Shape |
|---|---|---|
| Secure (HTTPS or loopback) | link-secure | Solid. |
| Exposed (no HTTPS) | link-exposed | Open in the middle: on the glyph, two strokes with a gap of 34% of the length (4 px minimum); on the terminal edge, 96 px dashes with regular 16 px gaps, plus the "No HTTPS" label in the tab strip. |
| Connecting | link-reconnect | Moving: on the glyph, a 5 px segment travelling along a muted track (35%); on the edge, 14 px dashes moving at 18 px/s. |
| Reconnecting | link-reconnect | Same as Connecting; the text next to it says which. |
| Down | link-down | Cut: the ends at 55% intensity, a 30% gap in the middle, and a 1.5 px diagonal stroke in full color marks the cut. |

Connecting and Reconnecting share shape and color; what tells them apart is the text ("Connecting…", "Reconnecting…") and the context (the banner over the last frame).

### Buttons
- **Shape:** control corners (5 px), 1 px outline, 4 × 10 px padding, 24 px minimum height, no growth on hover.
- **Default:** surface with border; hover goes to hover with a focus outline; pressed goes to selected with a focus outline.
- **Primary:** filled with text (cool white) with a field (near-black) label. One per dialog or card ("Test and save", "Add server", "Try again"). Disabled is dimmed by egui.
- **Destructive:** filled with Destructive Red, white text and the action's verb ("Kill session", "Remove server"). Only in the confirmation; in the menu, the same action is Down Red text.
- **Small:** A− / A+ have a 32 × 24 px minimum target; "Copy" is a small button. The version only appears in Help, next to "Check for updates".

### Icon Buttons
- 24 × 24 px target, no background at rest; hover background (5 px) on hover and keyboard focus; focus adds a 1 px outline in the focus color.
- Icon muted at rest, text on hover.
- Four icons drawn with a 1.6 px stroke, 5 px radius: plus (+), more actions (three 1.6 px dots), close (×) and retry (a 270° arc with an arrowhead). Always with a tooltip.

### Tabs
- A pill with 5 px corners, 0 × 8 px padding, 26 px high: link glyph, label (server · session when there is more than one server) and close button.
- Unselected: field background, muted text. Selected: selected background, primary text.
- A click activates it and gives focus back to the terminal; a middle click closes it. The close tooltip reminds that the session keeps running on the server.

### Inputs / Fields
- **Style:** field background, 5 px corners, 1 px border outline at rest, 14 px text; label above, 12 px faint help below.
- **Focus:** selection outline (1 px in text).
- **Warning:** an http URL outside loopback shows, right below, the Exposed glyph and the `warn-http` text in 12 px amber. A test error shows in Down Red with a collapsible "Details" in faint.

### Navigation (sidebar rail)
- egui collapsible rows. Online server: name in text; down: muted name with the cut line and the retry line.
- Open session in text with the faint "open" mark; closed in muted; active with the selection background.
- Window "index · name" (active in text, others muted); panes at 12 px, indented, only when there is more than one.
- Every row has a ⋯ menu and the same menu on right click; destructive actions in Down Red. On a session that already has a tab, the first action is "Go to tab".
- Pane: "Pane N · command". Directory and size are in the tooltip; in the rail, they changed on every resize and pushed the ⋯ around.
- The rail does not widen with its content: long texts wrap (the cause of a server being down) or are short by design.
- Server down: the likely cause in plain language, in full. The error's technical message only appears on a click on the cause, labeled "Technical message".
- On the "Open a session" card, a server that is down follows the rail's pattern (name and state in secondary; red only on the line), and a server that is still connecting shows "Connecting…".
- A mouse click in the rail gives the keyboard back to the active tab's terminal; Ctrl+Shift+E moves the keyboard to the rail.

### Terminal
- Near-black field, top edge with the full-width link line.
- Focused: 1 px ring in the focus color, starting 3 px below the top so it does not cover the line; solid block cursor (foreground at 55%). Unfocused: outlined cursor only (foreground at 60%).
- Selection paints the cells in selected.
- Down or reconnecting: the last frame stays dimmed (field veil at 72%) and takes no input; over it, a surface banner across the terminal's full width, pinned to the top (decision: more visible, covers the first lines and does not move the frame), with the sentence "Connection lost. The session is still running on the server.", the countdown, the reason in faint and the "Reconnect now" button.

### Dialogs
- Surface, 1 px border, 8 px corners, 22 px inner margin (18 px in egui's standard dialogs), window shadow. 17 px title, fields, primary action on the left and "Cancel" next to it. The destructive confirmation rule: the order is deliberately reversed, "Cancel" first and the red destructive button after it, and Enter cancels, so an Enter coming from the terminal never kills anything.

### Cards (empty screens)
- Rail with a 1 px border, 8 px corners, 24 px padding, 540 px max width, centered. Welcome: title, introduction in muted, numbered steps and code lines (monospace on field, with "Copy").

### Status Bar
- Rail, 35 px. The active link's state is the first element: glyph, "server · session" in text, the state in muted when secure or in the state's color when it needs attention. Notices come after that summary: success in green for a few seconds, error in red until dismissed (× button).

## Do's and Don'ts

### Do:
- **Do** show link state with the drawn line, in the state's shape and color, everywhere a server or terminal is represented.
- **Do** keep the state text next to the line or in its tooltip ("Secure connection", "No HTTPS: the token travels unencrypted", "Reconnecting…", "Down").
- **Do** use green, amber, blue and red only for state, success, error, destructive actions or notices.
- **Do** make a dialog's primary action white (text on field) and the destructive one red with the action's verb.
- **Do** keep 24 × 24 px targets, 5/6/8 px corners and 1 px borders.
- **Do** build hierarchy with tone (text, muted, faint) and size (17/14/12 px), in Regular.
- **Do** draw new icons with a 1.6 px stroke in the same 24 px frame.
- **Do** say, on every connection loss, that the session is still on the server.

### Don't:
- **Don't** use a colored dot (traffic light) for link state, or color without the matching shape.
- **Don't** use a state color as an accent, brand mark or navigation highlight.
- **Don't** replace the session with a red error wall when the link drops; the last frame stays visible and dimmed.
- **Don't** use an icon font or emoji as interface icons.
- **Don't** use monospace for labels, titles or states.
- **Don't** put shadows on fixed surfaces (rail, bar, tabs, cards).
- **Don't** use bold for hierarchy.
