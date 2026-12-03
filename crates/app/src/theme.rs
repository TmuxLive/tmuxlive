//! TmuxLive's visual identity: the connection is the product.
//!
//! Every server and every terminal shows its link state as a drawn line:
//! solid (secure, HTTPS), open in the middle (exposed, no HTTPS), a moving
//! dash (connecting or reconnecting) and cut (down). The shape changes along
//! with the color, so the state never depends on color alone. The same line,
//! at full width, is the terminal's top edge.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Shadow, Stroke, TextStyle,
    Ui, Vec2,
};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Sidebar rail, bars and dialogs.
pub const RAIL: Color32 = rgb(0x14, 0x18, 0x1f);
/// Terminal field (also color 0 of the terminal's ANSI palette).
pub const FIELD: Color32 = rgb(0x0e, 0x10, 0x14);
/// Raised surfaces: menus, dialogs, fields.
pub const SURFACE: Color32 = rgb(0x1b, 0x20, 0x29);
pub const HOVER: Color32 = rgb(0x24, 0x2b, 0x36);
pub const SELECTED: Color32 = rgb(0x2a, 0x36, 0x47);
pub const BORDER: Color32 = rgb(0x36, 0x3f, 0x4c);
/// Control outline: 3:1 on the rail and the field.
pub const EDGE: Color32 = rgb(0x64, 0x6e, 0x7d);
pub const FOCUS: Color32 = rgb(0x55, 0x66, 0x7c);
/// Scrim behind dialogs and the help.
pub const SCRIM: Color32 = Color32::from_black_alpha(150);

pub const TEXT: Color32 = rgb(0xdf, 0xe4, 0xea);
/// Secondary text: 7:1 on the rail.
pub const MUTED: Color32 = rgb(0x9a, 0xa4, 0xb0);
/// Tertiary text: ≥4.5:1 on the rail and the field.
pub const FAINT: Color32 = rgb(0x80, 0x8a, 0x97);

/// Link states. Used only for state, never for decoration.
pub const LINK: Color32 = rgb(0x4c, 0xc3, 0x8a);
pub const EXPOSED: Color32 = rgb(0xe3, 0xa5, 0x3c);
pub const RECONNECT: Color32 = rgb(0x6a, 0xa8, 0xff);
pub const DOWN: Color32 = rgb(0xe5, 0x65, 0x5c);
/// Fill of destructive buttons (white text at 5:1).
pub const DANGER: Color32 = rgb(0xb8, 0x3f, 0x36);

/// Link state of a server or a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Connected over HTTPS (or on loopback).
    Secure,
    /// Connected without HTTPS: the token travels unencrypted.
    Exposed,
    /// First connection in progress.
    Connecting,
    /// Dropped and trying again.
    Reconnecting,
    /// Down.
    Down,
}

impl Link {
    pub fn color(self) -> Color32 {
        match self {
            Link::Secure => LINK,
            Link::Exposed => EXPOSED,
            Link::Connecting | Link::Reconnecting => RECONNECT,
            Link::Down => DOWN,
        }
    }

    /// Name of the state, for screen readers.
    pub fn label(self) -> String {
        use tmuxlive_client::t;
        match self {
            Link::Secure => t!("link-secure"),
            Link::Exposed => t!("link-exposed"),
            Link::Connecting => t!("link-connecting"),
            Link::Reconnecting => t!("link-reconnecting"),
            Link::Down => t!("link-down"),
        }
    }

    fn animated(self) -> bool {
        matches!(self, Link::Connecting | Link::Reconnecting)
    }
}

/// Applies theme, typography and density to the context.
pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = RAIL;
    v.window_fill = SURFACE;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    v.extreme_bg_color = FIELD;
    v.text_edit_bg_color = Some(FIELD);
    v.faint_bg_color = HOVER;
    v.weak_text_color = Some(FAINT);
    v.hyperlink_color = RECONNECT;
    v.warn_fg_color = EXPOSED;
    v.error_fg_color = DOWN;
    v.selection.bg_fill = SELECTED;
    v.selection.stroke = Stroke::new(1.0, TEXT);

    let w = &mut v.widgets;
    let radius = CornerRadius::same(5);
    w.noninteractive.bg_fill = RAIL;
    w.noninteractive.weak_bg_fill = RAIL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.corner_radius = radius;
    for (state, fill, stroke) in [
        (&mut w.inactive, SURFACE, EDGE),
        (&mut w.hovered, HOVER, FOCUS),
        (&mut w.active, SELECTED, FOCUS),
        (&mut w.open, HOVER, EDGE),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, stroke);
        state.fg_stroke = Stroke::new(1.0, TEXT);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    ctx.set_visuals(v);

    ctx.all_styles_mut(|style| {
        use FontFamily::{Monospace, Proportional};
        style.text_styles = [
            (TextStyle::Small, FontId::new(12.0, Proportional)),
            (TextStyle::Body, FontId::new(14.0, Proportional)),
            (TextStyle::Button, FontId::new(14.0, Proportional)),
            (TextStyle::Heading, FontId::new(17.0, Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, Monospace)),
        ]
        .into();
        let s = &mut style.spacing;
        s.item_spacing = Vec2::new(8.0, 4.0);
        s.button_padding = Vec2::new(10.0, 4.0);
        s.interact_size = Vec2::new(24.0, 24.0);
        s.menu_margin = egui::Margin::same(6);
        s.window_margin = egui::Margin::same(18);
        s.indent = 16.0;
    });
}

/// Link line in a small rectangle (sidebar rows and tabs).
pub fn link_glyph(painter: &Painter, rect: Rect, link: Link, time: f64) {
    let y = rect.center().y;
    let x0 = rect.left() + 1.0;
    let x1 = rect.right() - 1.0;
    if link.animated() {
        // at glyph size: a segment travelling a dim track (not to be confused
        // with an ellipsis or with the exposed open line)
        let c = link.color();
        painter.line_segment(
            [Pos2::new(x0, y), Pos2::new(x1, y)],
            Stroke::new(1.5, c.gamma_multiply(0.35)),
        );
        let seg = 5.0;
        let span = x1 - x0 + seg;
        let t = ((time * 14.0) as f32).rem_euclid(span);
        let (a, b) = ((x0 - seg + t).max(x0), (x0 + t).min(x1));
        if b > a {
            painter.line_segment([Pos2::new(a, y), Pos2::new(b, y)], Stroke::new(2.5, c));
        }
        painter.ctx().request_repaint();
        return;
    }
    link_line(painter, x0, x1, y, 2.5, link, time, 4.0);
}

/// The same line at full width (the terminal's top edge).
pub fn link_edge(painter: &Painter, rect: Rect, link: Link, time: f64) {
    if link == Link::Exposed {
        // at full width: long dashes with regular 16 px gaps (open, without
        // looking like a broken border)
        let (y, stroke) = (rect.top() + 1.0, Stroke::new(2.0, EXPOSED));
        let mut x = rect.left();
        while x < rect.right() {
            let e = (x + 96.0).min(rect.right());
            painter.line_segment([Pos2::new(x, y), Pos2::new(e, y)], stroke);
            x = e + 16.0;
        }
        return;
    }
    link_line(
        painter,
        rect.left(),
        rect.right(),
        rect.top() + 1.0,
        2.0,
        link,
        time,
        14.0,
    );
}

#[allow(clippy::too_many_arguments)]
fn link_line(painter: &Painter, x0: f32, x1: f32, y: f32, width: f32, link: Link, time: f64, dash: f32) {
    let c = link.color();
    let stroke = Stroke::new(width, c);
    let seg = |a: f32, b: f32| painter.line_segment([Pos2::new(a, y), Pos2::new(b, y)], stroke);
    let len = x1 - x0;
    match link {
        Link::Secure => {
            seg(x0, x1);
        }
        Link::Exposed => {
            // open in the middle: the link exists, but unprotected
            let gap = (len * 0.34).max(4.0);
            let mid = x0 + len / 2.0;
            seg(x0, mid - gap / 2.0);
            seg(mid + gap / 2.0, x1);
        }
        Link::Connecting | Link::Reconnecting => {
            // dashes moving in the connection's direction
            let period = dash * 2.0;
            let phase = ((time * 18.0) as f32).rem_euclid(period);
            let mut a = x0 - period + phase;
            while a < x1 {
                let (s, e) = (a.max(x0), (a + dash).min(x1));
                if e > s {
                    seg(s, e);
                }
                a += period;
            }
        }
        Link::Down => {
            // cut: the ends stay, the middle goes, with the cut marked
            let gap = (len * 0.3).max(4.0);
            let mid = x0 + len / 2.0;
            let dim = Stroke::new(width, c.gamma_multiply(0.55));
            painter.line_segment([Pos2::new(x0, y), Pos2::new(mid - gap / 2.0, y)], dim);
            painter.line_segment([Pos2::new(mid + gap / 2.0, y), Pos2::new(x1, y)], dim);
            let h = (width * 1.8).max(3.5);
            painter.line_segment(
                [Pos2::new(mid - 2.0, y + h), Pos2::new(mid + 2.0, y - h)],
                Stroke::new(1.5, c),
            );
        }
    }
    if link.animated() {
        painter.ctx().request_repaint();
    }
}

/// Drawn icons (no icon fonts), in a single stroke.
#[derive(Clone, Copy)]
pub enum Icon {
    Plus,
    More,
    Close,
    Retry,
}

fn draw_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = Stroke::new(1.6, color);
    let r = 5.0;
    match icon {
        Icon::Plus => {
            painter.line_segment([c - Vec2::new(r, 0.0), c + Vec2::new(r, 0.0)], s);
            painter.line_segment([c - Vec2::new(0.0, r), c + Vec2::new(0.0, r)], s);
        }
        Icon::Close => {
            let d = r * 0.8;
            painter.line_segment([c - Vec2::splat(d), c + Vec2::splat(d)], s);
            painter.line_segment([c + Vec2::new(-d, d), c + Vec2::new(d, -d)], s);
        }
        Icon::More => {
            for dx in [-5.0, 0.0, 5.0] {
                painter.circle_filled(c + Vec2::new(dx, 0.0), 1.6, color);
            }
        }
        Icon::Retry => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = std::f32::consts::PI * (0.25 + 1.5 * i as f32 / 20.0);
                    c + Vec2::new(a.cos(), -a.sin()) * r
                })
                .collect();
            let end = *pts.last().unwrap();
            painter.add(egui::Shape::line(pts, s));
            // arrow head
            painter.line_segment([end, end + Vec2::new(3.0, -1.0)], s);
            painter.line_segment([end, end + Vec2::new(0.5, -3.5)], s);
        }
    }
}

/// Icon button with a 24 px target, hover background and tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: String) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() || resp.has_focus() {
            p.rect_filled(rect, CornerRadius::same(5), HOVER);
        }
        if resp.has_focus() {
            p.rect_stroke(
                rect,
                CornerRadius::same(5),
                Stroke::new(1.0, FOCUS),
                egui::StrokeKind::Inside,
            );
        }
        let color = if resp.hovered() { TEXT } else { MUTED };
        draw_icon(p, rect, icon, color);
    }
    // name for screen readers (the icon has no text)
    let name = tooltip.clone();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    resp.on_hover_text(tooltip)
}

/// Destructive action button: filled red, with the action's verb.
pub fn danger_button(ui: &mut Ui, text: String) -> Response {
    ui.add(egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(DANGER))
}

/// Button for a dialog's main action.
pub fn primary_button(ui: &mut Ui, enabled: bool, text: String) -> Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).color(FIELD).strong()).fill(TEXT),
    )
}

/// Space reserved for a link line in a row of text.
pub fn glyph_slot(ui: &mut Ui, link: Link) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(16.0, 18.0), Sense::hover());
    link_glyph(ui.painter(), rect, link, ui.input(|i| i.time));
    // the link state for screen readers too (the line is only a drawing)
    let name = link.label();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &name));
    resp
}
