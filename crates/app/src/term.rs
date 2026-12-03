//! Remote terminal drawn with egui: the `vt100` emulator screen becomes
//! background rectangles and monospace text, and egui's keyboard input is
//! converted into xterm sequences.
//!
//! It also handles selection and copy, paste, the mouse wheel and the
//! connection line on the top edge.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use eframe::egui::{
    self, Color32, FontId, Key, Modifiers, Pos2, Rect, Sense, Stroke, Vec2,
    text::{LayoutJob, TextFormat},
};
use tmuxlive_client::live::Live;
#[cfg(test)]
use tmuxlive_client::live::encode_key;

use crate::theme::{self, Link};

/// xterm palette for the first 16 indices (colors 16–255 are computed).
const ANSI: [(u8, u8, u8); 16] = [
    (0x1e, 0x22, 0x29),
    (0xe5, 0x65, 0x5c),
    (0x4c, 0xc3, 0x8a),
    (0xe3, 0xc0, 0x4c),
    (0x4f, 0x8f, 0xe8),
    (0xc6, 0x78, 0xdd),
    (0x3f, 0xb8, 0xc9),
    (0xd4, 0xd9, 0xe0),
    (0x6c, 0x76, 0x82),
    (0xff, 0x7b, 0x72),
    (0x6e, 0xdb, 0xa3),
    (0xf2, 0xd3, 0x6b),
    (0x79, 0xad, 0xff),
    (0xd9, 0x95, 0xec),
    (0x63, 0xd2, 0xe0),
    (0xff, 0xff, 0xff),
];

pub const BG: Color32 = theme::FIELD;
const FG: Color32 = Color32::from_rgb(0xd4, 0xd9, 0xe0);

fn idx_color(i: u8) -> Color32 {
    match i {
        0..=15 => {
            let (r, g, b) = ANSI[i as usize];
            Color32::from_rgb(r, g, b)
        }
        16..=231 => {
            let i = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
        }
        _ => {
            let v = 8 + (i - 232) * 10;
            Color32::from_rgb(v, v, v)
        }
    }
}

fn color(c: vt100::Color, default: Color32) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) => idx_color(i),
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

/// Effective foreground and background of a cell (bold brightens, inverse swaps).
fn cell_colors(cell: &vt100::Cell) -> (Color32, Color32) {
    let mut fg = match cell.fgcolor() {
        vt100::Color::Idx(i @ 0..=7) if cell.bold() => idx_color(i + 8),
        c => color(c, FG),
    };
    let mut bg = color(cell.bgcolor(), BG);
    if cell.inverse() {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.dim() {
        fg = fg.gamma_multiply(0.6);
    }
    (fg, bg)
}

/// Size of a cell with the given font.
pub fn cell_size(ctx: &egui::Context, font: &FontId) -> Vec2 {
    ctx.fonts_mut(|f| Vec2::new(f.glyph_width(font, 'M'), f.row_height(font)))
}

/// Text selection in cells (row, column), from where the drag started to where it is.
#[derive(Default)]
pub struct Selection {
    anchor: Option<(u16, u16)>,
    head: Option<(u16, u16)>,
}

impl Selection {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Start and end in reading order.
    fn range(&self) -> Option<((u16, u16), (u16, u16))> {
        let (a, h) = (self.anchor?, self.head?);
        Some(if a <= h { (a, h) } else { (h, a) })
    }

    fn contains(&self, row: u16, col: u16) -> bool {
        self.range().is_some_and(|(s, e)| (row, col) >= s && (row, col) <= e)
    }
}

/// What the terminal asks of the app after a frame.
#[derive(Default)]
pub struct Out {
    pub focused: bool,
    /// Lines to scroll through tmux copy-mode (> 0 goes back in history).
    pub scroll: i32,
    /// Text copied to the clipboard in this frame.
    pub copied: bool,
}

/// Draws the terminal in the available space. With `interactive` false
/// (connection down), shows the last frame dimmed and takes no input.
pub fn show(
    ui: &mut egui::Ui,
    live: &mut Live,
    sel: &mut Selection,
    font: &FontId,
    focus_now: bool,
    link: Link,
    interactive: bool,
) -> Out {
    let mut out = Out::default();
    let cell = cell_size(ui.ctx(), font);
    let size = ui.available_size();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BG);
    theme::link_edge(&painter, rect, link, ui.input(|i| i.time));

    let origin = rect.min + Vec2::new(6.0, 8.0);
    let cols = ((rect.width() - 12.0) / cell.x).floor().max(10.0) as u16;
    let rows = ((rect.height() - 14.0) / cell.y).floor().max(3.0) as u16;
    if interactive {
        live.resize(cols, rows);
    }

    let at = |p: Pos2| -> (u16, u16) {
        let v = p - origin;
        let r = (v.y / cell.y).floor().clamp(0.0, rows.saturating_sub(1) as f32) as u16;
        let c = (v.x / cell.x).floor().clamp(0.0, cols.saturating_sub(1) as f32) as u16;
        (r, c)
    };

    if interactive && (response.clicked() || response.drag_started() || focus_now) {
        response.request_focus();
    }
    let focused = interactive && response.has_focus();
    out.focused = focused;

    // mouse selection
    if interactive {
        if response.drag_started()
            && let Some(p) = response.interact_pointer_pos()
        {
            sel.anchor = Some(at(p));
            sel.head = sel.anchor;
        } else if response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            sel.head = Some(at(p));
        } else if response.double_clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            select_word(live, sel, at(p));
        } else if response.clicked() {
            sel.clear();
            // with tmux mouse on, the click picks the pane in tmux itself
            if let Some(p) = response.interact_pointer_pos() {
                let wants_mouse = live
                    .parser
                    .lock()
                    .map(|p| p.screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None)
                    .unwrap_or(false);
                if wants_mouse {
                    let (r, c) = at(p);
                    live.send(format!("\x1b[<0;{};{}M\x1b[<0;{};{}m", c + 1, r + 1, c + 1, r + 1).into_bytes());
                }
            }
        }
    }

    if focused {
        // Tab, arrows and Esc stay with the terminal, not egui's navigation
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            )
        });
        out.copied = handle_input(ui, live, sel);
    }

    // mouse wheel: to the program if it asked for the mouse; otherwise tmux history
    if interactive && response.hovered() {
        let (delta, pointer) = ui.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos()));
        let lines = (delta / cell.y).round() as i32;
        if lines != 0 {
            let wants_mouse = live
                .parser
                .lock()
                .map(|p| p.screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None)
                .unwrap_or(false);
            if wants_mouse {
                let (r, c) = pointer.map(at).unwrap_or((0, 0));
                let button = if lines > 0 { 64 } else { 65 };
                for _ in 0..lines.unsigned_abs().min(10) {
                    live.send(format!("\x1b[<{button};{};{}M", c + 1, r + 1).into_bytes());
                }
            } else {
                out.scroll = lines;
            }
        }
    }

    let Ok(parser) = live.parser.lock() else {
        return out;
    };
    let screen = parser.screen();
    let (srows, scols) = screen.size();

    for r in 0..srows {
        let y = origin.y + r as f32 * cell.y;
        let mut job = LayoutJob::default();
        let mut c = 0;
        while c < scols {
            let Some(cell_v) = screen.cell(r, c) else { break };
            if cell_v.is_wide_continuation() {
                c += 1;
                continue;
            }
            let (fg, mut bg) = cell_colors(cell_v);
            let width = if cell_v.is_wide() { 2 } else { 1 };
            if sel.contains(r, c) {
                bg = theme::SELECTED;
            }
            if bg != BG {
                let x = origin.x + c as f32 * cell.x;
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell.x * width as f32, cell.y)),
                    0.0,
                    bg,
                );
            }
            let text = if cell_v.has_contents() { cell_v.contents() } else { " " };
            let mut fmt = TextFormat::simple(font.clone(), fg);
            if cell_v.underline() {
                fmt.underline = Stroke::new(1.0, fg);
            }
            if cell_v.italic() {
                fmt.italics = true;
            }
            job.append(text, 0.0, fmt.clone());
            if width == 2 {
                job.append(" ", 0.0, fmt);
            }
            c += width;
        }
        job.wrap.max_width = f32::INFINITY;
        let galley = painter.layout_job(job);
        painter.galley(Pos2::new(origin.x, y), galley, FG);
    }

    if interactive && !screen.hide_cursor() {
        let (cr, cc) = screen.cursor_position();
        let p = origin + Vec2::new(cc as f32 * cell.x, cr as f32 * cell.y);
        let r = Rect::from_min_size(p, cell);
        if focused {
            painter.rect_filled(r, 0.0, FG.gamma_multiply(0.55));
        } else {
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, FG.gamma_multiply(0.6)),
                egui::StrokeKind::Inside,
            );
        }
    }
    if !interactive {
        painter.rect_filled(rect, 0.0, BG.gamma_multiply(0.72));
    } else if focused {
        let ring = rect.shrink2(Vec2::new(0.5, 0.0)).with_min_y(rect.top() + 3.0);
        painter.rect_stroke(ring, 0.0, Stroke::new(1.0, theme::FOCUS), egui::StrokeKind::Inside);
    }
    out
}

/// Double click: selects the word (run of non-spaces) under the pointer.
fn select_word(live: &Live, sel: &mut Selection, (r, c): (u16, u16)) {
    let Ok(parser) = live.parser.lock() else { return };
    let screen = parser.screen();
    let (_, cols) = screen.size();
    let blank = |col: u16| screen.cell(r, col).is_none_or(|x| x.contents().trim().is_empty());
    if blank(c) {
        return;
    }
    let mut s = c;
    while s > 0 && !blank(s - 1) {
        s -= 1;
    }
    let mut e = c;
    while e + 1 < cols && !blank(e + 1) {
        e += 1;
    }
    sel.anchor = Some((r, s));
    sel.head = Some((r, e));
}

fn copy_selection(ui: &egui::Ui, live: &Live, sel: &Selection) -> bool {
    let Some(((r0, c0), (r1, c1))) = sel.range() else {
        return false;
    };
    let Ok(parser) = live.parser.lock() else { return false };
    let text = parser.screen().contents_between(r0, c0, r1, c1 + 1);
    let text = text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
    ui.ctx().copy_text(text);
    true
}

fn paste_from_clipboard(live: &Live) {
    if let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        live.paste(&text);
    }
}

/// Handles the keyboard while the terminal has focus. Returns `true` if it copied something.
fn handle_input(ui: &egui::Ui, live: &Live, sel: &mut Selection) -> bool {
    let (events, mods) = ui.input(|i| (i.events.clone(), i.modifiers));
    let mac = cfg!(target_os = "macos");
    // Alt+key becomes ESC+key (meta), except on macOS, where Option types symbols
    let meta = mods.alt && !mods.ctrl && !mac;
    let mut copied = false;
    // egui may deliver the same paste as a Paste event and as the V key: paste once
    let mut pasted = false;
    for ev in events {
        match ev {
            egui::Event::Text(t) if !meta => {
                sel.clear();
                live.send(t.into_bytes());
            }
            // Ctrl+V (Cmd+V on macOS) pastes, as in Windows Terminal and VS Code
            egui::Event::Paste(t) => {
                if !pasted {
                    sel.clear();
                    live.paste(&t);
                    pasted = true;
                }
            }
            // Ctrl+C copies when there is a selection (and clears it, so the next
            // Ctrl+C interrupts); without a selection it is the ^C signal
            egui::Event::Copy => {
                if sel.range().is_some() {
                    copied |= copy_selection(ui, live, sel);
                    sel.clear();
                } else if !mac {
                    live.send(vec![0x03]);
                }
            }
            egui::Event::Cut if !mac => live.send(vec![0x18]),
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let cs = modifiers.ctrl && modifiers.shift && !modifiers.alt;
                if cs && key == Key::C {
                    copied |= copy_selection(ui, live, sel);
                } else if (cs && key == Key::V) || (modifiers.shift_only() && key == Key::Insert) {
                    if !pasted {
                        sel.clear();
                        paste_from_clipboard(live);
                        pasted = true;
                    }
                } else if let Some(k) = to_crossterm(key, modifiers, mac) {
                    sel.clear();
                    live.send_key(k);
                }
            }
            _ => {}
        }
    }
    copied
}

/// Converts keys that do not arrive as text (arrows, F1…, Ctrl/Alt+letter).
fn to_crossterm(key: Key, m: Modifiers, mac: bool) -> Option<KeyEvent> {
    let mut mods = KeyModifiers::NONE;
    if m.shift {
        mods |= KeyModifiers::SHIFT;
    }
    if m.ctrl {
        mods |= KeyModifiers::CONTROL;
    }
    if m.alt && !mac {
        mods |= KeyModifiers::ALT;
    }
    let ctrl = m.ctrl;
    let meta = m.alt && !m.ctrl && !mac;
    // AltGr on Windows arrives as Ctrl+Alt and produces text: not a shortcut
    let altgr = m.ctrl && m.alt && cfg!(windows);
    let code = match key {
        Key::ArrowUp => KeyCode::Up,
        Key::ArrowDown => KeyCode::Down,
        Key::ArrowLeft => KeyCode::Left,
        Key::ArrowRight => KeyCode::Right,
        Key::Home => KeyCode::Home,
        Key::End => KeyCode::End,
        Key::PageUp => KeyCode::PageUp,
        Key::PageDown => KeyCode::PageDown,
        Key::Insert => KeyCode::Insert,
        Key::Delete => KeyCode::Delete,
        Key::Backspace => KeyCode::Backspace,
        Key::Enter => KeyCode::Enter,
        Key::Escape => KeyCode::Esc,
        Key::Tab if m.shift => KeyCode::BackTab,
        Key::Tab => KeyCode::Tab,
        Key::F1 => KeyCode::F(1),
        Key::F2 => KeyCode::F(2),
        Key::F3 => KeyCode::F(3),
        Key::F4 => KeyCode::F(4),
        Key::F5 => KeyCode::F(5),
        Key::F6 => KeyCode::F(6),
        Key::F7 => KeyCode::F(7),
        Key::F8 => KeyCode::F(8),
        Key::F9 => KeyCode::F(9),
        Key::F10 => KeyCode::F(10),
        Key::F11 => KeyCode::F(11),
        Key::F12 => KeyCode::F(12),
        // keys that normally become text: only as Ctrl/Alt shortcuts
        _ if altgr || !(ctrl || meta) => return None,
        Key::Space => KeyCode::Char(' '),
        Key::OpenBracket => KeyCode::Char('['),
        Key::CloseBracket => KeyCode::Char(']'),
        Key::Backslash => KeyCode::Char('\\'),
        Key::Slash => KeyCode::Char('/'),
        Key::Minus if ctrl => KeyCode::Char('_'),
        k => {
            let name = k.name();
            let mut chars = name.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                return None;
            };
            if !c.is_ascii_alphanumeric() {
                return None;
            }
            let c = if meta && m.shift {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            };
            KeyCode::Char(c)
        }
    };
    // Shift is already folded into the capital letter of Alt+Shift+letter
    if matches!(code, KeyCode::Char(_)) {
        mods.remove(KeyModifiers::SHIFT);
    }
    Some(KeyEvent::new(code, mods))
}

/// Bytes of a key (for tests).
#[cfg(test)]
fn bytes(key: Key, m: Modifiers) -> Option<Vec<u8>> {
    to_crossterm(key, m, false).and_then(|k| encode_key(k, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(bytes(Key::ArrowUp, Modifiers::NONE).unwrap(), b"\x1b[A");
        assert_eq!(bytes(Key::B, Modifiers::CTRL).unwrap(), [2]);
        assert_eq!(bytes(Key::Space, Modifiers::CTRL).unwrap(), [0]);
        assert_eq!(bytes(Key::X, Modifiers::ALT).unwrap(), b"\x1bx");
        assert_eq!(bytes(Key::X, Modifiers::ALT | Modifiers::SHIFT).unwrap(), b"\x1bX");
        assert_eq!(bytes(Key::Tab, Modifiers::SHIFT).unwrap(), b"\x1b[Z");
        assert_eq!(bytes(Key::Enter, Modifiers::NONE).unwrap(), b"\r");
        assert_eq!(bytes(Key::F5, Modifiers::NONE).unwrap(), b"\x1b[15~");
        // letters without modifiers arrive as Event::Text
        assert!(bytes(Key::A, Modifiers::NONE).is_none());
        assert!(bytes(Key::A, Modifiers::SHIFT).is_none());
    }

    #[test]
    fn colors() {
        assert_eq!(idx_color(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(idx_color(231), Color32::from_rgb(255, 255, 255));
        assert_eq!(idx_color(232), Color32::from_rgb(8, 8, 8));
    }
}
