//! Identidade visual do TmuxLive: a conexão é o produto.
//!
//! Cada servidor e cada terminal mostra o estado do link como um traço
//! desenhado: contínuo (seguro, HTTPS), aberto no meio (exposto, sem HTTPS),
//! tracejado em movimento (conectando ou reconectando) e cortado (caído). A
//! forma muda junto com a cor, então o estado não depende só da cor. O mesmo
//! traço, na largura toda, é a borda superior do terminal.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Shadow, Stroke, TextStyle,
    Ui, Vec2,
};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Trilho lateral, barras e diálogos.
pub const RAIL: Color32 = rgb(0x14, 0x18, 0x1f);
/// Campo do terminal (também a cor 0 da paleta ANSI do terminal).
pub const FIELD: Color32 = rgb(0x0e, 0x10, 0x14);
/// Superfícies elevadas: menus, diálogos, campos.
pub const SURFACE: Color32 = rgb(0x1b, 0x20, 0x29);
pub const HOVER: Color32 = rgb(0x24, 0x2b, 0x36);
pub const SELECTED: Color32 = rgb(0x2a, 0x36, 0x47);
pub const BORDER: Color32 = rgb(0x36, 0x3f, 0x4c);
/// Contorno de controles e da aba ativa: 3:1 sobre o trilho e o campo.
pub const EDGE: Color32 = rgb(0x64, 0x6e, 0x7d);
pub const FOCUS: Color32 = rgb(0x55, 0x66, 0x7c);
/// Véu atrás de diálogos e da ajuda.
pub const SCRIM: Color32 = Color32::from_black_alpha(150);

pub const TEXT: Color32 = rgb(0xdf, 0xe4, 0xea);
/// Texto secundário: 7:1 sobre o trilho.
pub const MUTED: Color32 = rgb(0x9a, 0xa4, 0xb0);
/// Texto terciário: ≥4.5:1 sobre o trilho e o campo.
pub const FAINT: Color32 = rgb(0x80, 0x8a, 0x97);

/// Estados do link. Usados só para estado, nunca para decorar.
pub const LINK: Color32 = rgb(0x4c, 0xc3, 0x8a);
pub const EXPOSED: Color32 = rgb(0xe3, 0xa5, 0x3c);
pub const RECONNECT: Color32 = rgb(0x6a, 0xa8, 0xff);
pub const DOWN: Color32 = rgb(0xe5, 0x65, 0x5c);
/// Preenchimento de botões destrutivos (texto branco a 5:1).
pub const DANGER: Color32 = rgb(0xb8, 0x3f, 0x36);

/// Estado do link de um servidor ou de um terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Conectado por HTTPS (ou em loopback).
    Secure,
    /// Conectado sem HTTPS: o token trafega aberto.
    Exposed,
    /// Primeira conexão em andamento.
    Connecting,
    /// Caiu e está tentando de novo.
    Reconnecting,
    /// Fora do ar.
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

    /// Nome do estado, para leitores de tela.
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

/// Aplica tema, tipografia e densidade ao contexto.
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

/// Traço de link num retângulo pequeno (linhas da barra lateral e abas).
pub fn link_glyph(painter: &Painter, rect: Rect, link: Link, time: f64) {
    let y = rect.center().y;
    let x0 = rect.left() + 1.0;
    let x1 = rect.right() - 1.0;
    if link.animated() {
        // no tamanho de glifo: um segmento que percorre um trilho apagado (não
        // confunde com reticências nem com o traço aberto do exposto)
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

/// O mesmo traço na largura toda (borda superior do terminal).
pub fn link_edge(painter: &Painter, rect: Rect, link: Link, time: f64) {
    if link == Link::Exposed {
        // na largura toda: traços longos com vãos regulares de 16 px (aberto,
        // sem parecer uma borda quebrada)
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
            // aberto no meio: o link existe, mas sem proteção
            let gap = (len * 0.34).max(4.0);
            let mid = x0 + len / 2.0;
            seg(x0, mid - gap / 2.0);
            seg(mid + gap / 2.0, x1);
        }
        Link::Connecting | Link::Reconnecting => {
            // tracejado que anda no sentido da conexão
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
            // cortado: as pontas ficam, o meio some, com o corte marcado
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

/// Ícones desenhados (sem fontes de ícones), num traço só.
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
            // ponta da seta
            painter.line_segment([end, end + Vec2::new(3.0, -1.0)], s);
            painter.line_segment([end, end + Vec2::new(0.5, -3.5)], s);
        }
    }
}

/// Botão de ícone com alvo de 24 px, fundo no hover e dica.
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
    // nome para leitores de tela (o ícone não tem texto)
    let name = tooltip.clone();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    resp.on_hover_text(tooltip)
}

/// Botão de ação destrutiva: preenchido em vermelho, com o verbo da ação.
pub fn danger_button(ui: &mut Ui, text: String) -> Response {
    ui.add(egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(DANGER))
}

/// Botão da ação principal de um diálogo.
pub fn primary_button(ui: &mut Ui, enabled: bool, text: String) -> Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).color(FIELD).strong()).fill(TEXT),
    )
}

/// Espaço reservado para um traço de link numa linha de texto.
pub fn glyph_slot(ui: &mut Ui, link: Link) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(16.0, 18.0), Sense::hover());
    link_glyph(ui.painter(), rect, link, ui.input(|i| i.time));
    // o estado do link também para leitores de tela (o traço é só desenho)
    let name = link.label();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &name));
    resp
}
