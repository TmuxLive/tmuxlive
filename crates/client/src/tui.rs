//! Interface interativa no terminal: árvore de sessões/janelas/painéis à
//! esquerda e, à direita, a prévia do painel selecionado ou o terminal ao
//! vivo da sessão aberta.
//!
//! O acesso à sessão acontece *dentro* da prévia: a TUI continua visível e
//! `Ctrl-q` volta à lista, sem que o usuário precise digitar `exit` (que
//! encerraria o shell remoto).

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::Result;
use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use futures_util::StreamExt;
use ratatui::{
    DefaultTerminal, Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Wrap},
};
use tmuxlive_proto::{Keys, NewSession, NewWindow, Split, TreeSession};
use tokio::{sync::mpsc, time::MissedTickBehavior};
use tui_term::widget::PseudoTerminal;

use crate::{
    api::Client,
    live::{Live, LiveEvent},
};

const TREE_EVERY: Duration = Duration::from_secs(2);
const TREE_EVERY_LIVE: Duration = Duration::from_secs(5);
const PREVIEW_EVERY: Duration = Duration::from_millis(1000);
/// Largura mínima (colunas) da lista de sessões.
const MIN_TREE_WIDTH: u16 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Node {
    Session { s: usize },
    Window { s: usize, w: usize },
    Pane { s: usize, w: usize, p: usize },
}

/// Identidade estável de uma linha, para manter a seleção entre atualizações.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key {
    Session(u32),
    Window(u32),
    Pane(u32),
}

enum Prompt {
    NewSession,
    NewWindow(u32),
    RenameSession(u32),
    RenameWindow(u32),
    SendCommand(u32),
}

enum Mode {
    Normal,
    Input { title: String, buf: String, prompt: Prompt },
    Confirm { msg: String, cmd: Cmd },
    Help,
}

enum Cmd {
    NewSession(String),
    NewWindow(u32, Option<String>),
    RenameSession(u32, String),
    RenameWindow(u32, String),
    KillSession(u32),
    KillWindow(u32),
    KillPane(u32),
    Split(u32, bool),
    Zoom(u32),
    SendCommand(u32, String),
    Attach {
        sid: u32,
        wid: Option<u32>,
        pid: Option<u32>,
    },
    Detach,
    Refresh,
    Quit,
}

/// Áreas da tela: lista de sessões estreita à esquerda, prévia/terminal à direita.
struct Areas {
    top: Rect,
    left: Rect,
    right: Rect,
    bottom: Rect,
}

fn areas(full: Rect) -> Areas {
    let [top, main, bottom] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(3), Constraint::Length(1)]).areas(full);
    // lista de sessões com 15% da largura, mas nunca menos que o legível
    let left_w = (main.width * 15 / 100).max(MIN_TREE_WIDTH).min(main.width);
    let [left, right] = Layout::horizontal([Constraint::Length(left_w), Constraint::Min(0)]).areas(main);
    Areas {
        top,
        left,
        right,
        bottom,
    }
}

/// Área interna (sem bordas) onde o terminal ao vivo é desenhado.
fn live_inner(full: Rect) -> Rect {
    let r = areas(full).right;
    Rect {
        x: r.x + 1,
        y: r.y + 1,
        width: r.width.saturating_sub(2),
        height: r.height.saturating_sub(2),
    }
}

struct App {
    client: Client,
    header: String,
    tree: Vec<TreeSession>,
    rows: Vec<Node>,
    list: ListState,
    preview: String,
    preview_pane: Option<u32>,
    mode: Mode,
    status: Option<(String, bool, Instant)>,
    last_tree: Option<Instant>,
    last_preview: Option<Instant>,
    /// Tamanho total da tela no último desenho.
    screen: Rect,
    live: Option<Live>,
    live_generation: u64,
    live_tx: mpsc::UnboundedSender<LiveEvent>,
    /// Aviso de atualização (preenchido em segundo plano).
    notice: Arc<Mutex<Option<String>>>,
}

impl App {
    fn ok(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), false, Instant::now()));
    }

    fn err(&mut self, msg: impl std::fmt::Display) {
        self.status = Some((format!("{msg:#}"), true, Instant::now()));
    }

    fn selected(&self) -> Option<Node> {
        self.list.selected().and_then(|i| self.rows.get(i).copied())
    }

    fn key_of(&self, n: Node) -> Key {
        match n {
            Node::Session { s } => Key::Session(self.tree[s].session.id),
            Node::Window { s, w } => Key::Window(self.tree[s].window_list[w].window.id),
            Node::Pane { s, w, p } => Key::Pane(self.tree[s].window_list[w].pane_list[p].id),
        }
    }

    fn session_id(&self, n: Node) -> u32 {
        match n {
            Node::Session { s } | Node::Window { s, .. } | Node::Pane { s, .. } => self.tree[s].session.id,
        }
    }

    /// Painel alvo de ações como dividir/zoom/enviar: o próprio painel, ou o
    /// painel ativo da janela/sessão selecionada.
    fn target_pane(&self, n: Node) -> Option<u32> {
        match n {
            Node::Session { s } => self.tree[s].active_pane().map(|p| p.id),
            Node::Window { s, w } => self.tree[s].window_list[w].active_pane().map(|p| p.id),
            Node::Pane { s, w, p } => Some(self.tree[s].window_list[w].pane_list[p].id),
        }
    }

    fn set_tree(&mut self, tree: Vec<TreeSession>) {
        let keep = self.selected().map(|n| self.key_of(n));
        let old_index = self.list.selected().unwrap_or(0);
        self.tree = tree;
        self.rows.clear();
        for (s, ts) in self.tree.iter().enumerate() {
            self.rows.push(Node::Session { s });
            for (w, tw) in ts.window_list.iter().enumerate() {
                self.rows.push(Node::Window { s, w });
                // janela com um só painel: a linha da janela já o representa
                if tw.pane_list.len() > 1 {
                    for p in 0..tw.pane_list.len() {
                        self.rows.push(Node::Pane { s, w, p });
                    }
                }
            }
        }
        let idx = keep
            .and_then(|k| self.rows.iter().position(|n| self.key_of(*n) == k))
            .unwrap_or(old_index.min(self.rows.len().saturating_sub(1)));
        self.list.select(if self.rows.is_empty() { None } else { Some(idx) });
    }

    async fn refresh_tree(&mut self) {
        self.last_tree = Some(Instant::now());
        match self.client.tree().await {
            Ok(t) => self.set_tree(t),
            Err(e) => self.err(e),
        }
    }

    async fn refresh_preview(&mut self) {
        self.last_preview = Some(Instant::now());
        let pane = self.selected().and_then(|n| self.target_pane(n));
        self.preview_pane = pane;
        self.preview = match pane {
            Some(pid) => self
                .client
                .capture(pid, 0, false)
                .await
                .unwrap_or_else(|e| format!("(erro: {e:#})")),
            None => String::new(),
        };
    }

    /// Atualizações periódicas. Com uma sessão aberta, a prévia por captura
    /// não é necessária e a árvore é atualizada com menos frequência.
    async fn periodic(&mut self) {
        let every = if self.live.is_some() {
            TREE_EVERY_LIVE
        } else {
            TREE_EVERY
        };
        if self.last_tree.is_none_or(|t| t.elapsed() >= every) {
            self.refresh_tree().await;
        }
        if self.live.is_none() && self.last_preview.is_none_or(|t| t.elapsed() >= PREVIEW_EVERY) {
            self.refresh_preview().await;
        }
    }

    fn move_sel(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let cur = self.list.selected().unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, self.rows.len() as isize - 1) as usize;
        if Some(next) != self.list.selected() {
            self.list.select(Some(next));
            self.last_preview = None; // força prévia nova
        }
    }

    fn input(&mut self, title: &str, initial: &str, prompt: Prompt) {
        self.mode = Mode::Input {
            title: title.into(),
            buf: initial.into(),
            prompt,
        };
    }

    // ---------- Teclado ----------

    fn on_key(&mut self, k: KeyEvent) -> Option<Cmd> {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);

        // Sessão aberta: tudo vai para o terminal remoto, exceto Ctrl-q.
        if let (Some(live), Mode::Normal) = (&self.live, &self.mode) {
            if ctrl && matches!(k.code, KeyCode::Char('q' | 'Q')) {
                return Some(Cmd::Detach);
            }
            live.send_key(k);
            return None;
        }

        if ctrl && k.code == KeyCode::Char('c') {
            return Some(Cmd::Quit);
        }
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Help => None,
            Mode::Confirm { msg, cmd } => match k.code {
                KeyCode::Char('y' | 'Y' | 's' | 'S') | KeyCode::Enter => Some(cmd),
                KeyCode::Esc | KeyCode::Char(_) => None,
                _ => {
                    self.mode = Mode::Confirm { msg, cmd };
                    None
                }
            },
            Mode::Input { title, mut buf, prompt } => {
                match k.code {
                    KeyCode::Esc => return None,
                    KeyCode::Enter => return self.submit(prompt, buf.trim().to_string()),
                    KeyCode::Backspace => {
                        buf.pop();
                    }
                    KeyCode::Char(c) if !ctrl => buf.push(c),
                    _ => {}
                }
                self.mode = Mode::Input { title, buf, prompt };
                None
            }
            Mode::Normal => self.on_normal_key(k),
        }
    }

    fn on_paste(&mut self, text: &str) {
        match (&self.live, &mut self.mode) {
            (_, Mode::Input { buf, .. }) => buf.push_str(&text.replace(['\r', '\n'], " ")),
            (Some(live), Mode::Normal) => live.paste(text),
            _ => {}
        }
    }

    fn submit(&mut self, prompt: Prompt, text: String) -> Option<Cmd> {
        let opt = (!text.is_empty()).then(|| text.clone());
        match prompt {
            Prompt::NewWindow(sid) => Some(Cmd::NewWindow(sid, opt)),
            _ if text.is_empty() => {
                self.err("texto vazio; nada foi feito");
                None
            }
            Prompt::NewSession => Some(Cmd::NewSession(text)),
            Prompt::RenameSession(sid) => Some(Cmd::RenameSession(sid, text)),
            Prompt::RenameWindow(wid) => Some(Cmd::RenameWindow(wid, text)),
            Prompt::SendCommand(pid) => Some(Cmd::SendCommand(pid, text)),
        }
    }

    fn on_normal_key(&mut self, k: KeyEvent) -> Option<Cmd> {
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => return Some(Cmd::Quit),
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(1),
            KeyCode::PageUp => self.move_sel(-10),
            KeyCode::PageDown => self.move_sel(10),
            KeyCode::Home | KeyCode::Char('g') => self.move_sel(isize::MIN / 2),
            KeyCode::End | KeyCode::Char('G') => self.move_sel(isize::MAX / 2),
            KeyCode::Char('R') | KeyCode::F(5) => return Some(Cmd::Refresh),
            KeyCode::Char('n') => self.input("Nova sessão — nome", "", Prompt::NewSession),
            _ => {}
        }
        let n = self.selected()?;
        let sid = self.session_id(n);
        match k.code {
            KeyCode::Enter | KeyCode::Char('a') => {
                let (wid, pid) = match n {
                    Node::Session { .. } => (None, None),
                    Node::Window { s, w } => (Some(self.tree[s].window_list[w].window.id), None),
                    Node::Pane { s, w, p } => {
                        let tw = &self.tree[s].window_list[w];
                        (Some(tw.window.id), Some(tw.pane_list[p].id))
                    }
                };
                Some(Cmd::Attach { sid, wid, pid })
            }
            KeyCode::Char('w') => {
                self.input("Nova janela — nome (opcional)", "", Prompt::NewWindow(sid));
                None
            }
            KeyCode::Char('r') => {
                match n {
                    Node::Session { s } => {
                        let name = self.tree[s].session.name.clone();
                        self.input("Renomear sessão", &name, Prompt::RenameSession(sid));
                    }
                    Node::Window { s, w } | Node::Pane { s, w, .. } => {
                        let win = &self.tree[s].window_list[w].window;
                        let (id, name) = (win.id, win.name.clone());
                        self.input("Renomear janela", &name, Prompt::RenameWindow(id));
                    }
                }
                None
            }
            KeyCode::Char('x') | KeyCode::Delete => {
                let (msg, cmd) = match n {
                    Node::Session { s } => (
                        format!("Encerrar a sessão \"{}\"?", self.tree[s].session.name),
                        Cmd::KillSession(sid),
                    ),
                    Node::Window { s, w } => {
                        let win = &self.tree[s].window_list[w].window;
                        (format!("Fechar a janela \"{}\"?", win.name), Cmd::KillWindow(win.id))
                    }
                    Node::Pane { s, w, p } => {
                        let pane = &self.tree[s].window_list[w].pane_list[p];
                        (
                            format!("Fechar o painel %{} ({})?", pane.id, pane.current_command),
                            Cmd::KillPane(pane.id),
                        )
                    }
                };
                self.mode = Mode::Confirm {
                    msg: format!("{msg} Os processos serão finalizados. [s/N]"),
                    cmd,
                };
                None
            }
            KeyCode::Char('s') => self.target_pane(n).map(|p| Cmd::Split(p, false)),
            KeyCode::Char('v') => self.target_pane(n).map(|p| Cmd::Split(p, true)),
            KeyCode::Char('z') => self.target_pane(n).map(Cmd::Zoom),
            KeyCode::Char('i') => {
                if let Some(p) = self.target_pane(n) {
                    self.input(
                        &format!("Enviar comando ao painel %{p} (Enter executa)"),
                        "",
                        Prompt::SendCommand(p),
                    );
                }
                None
            }
            _ => None,
        }
    }

    // ---------- Comandos ----------

    /// Executa um comando. Retorna `true` para sair da TUI.
    async fn run_cmd(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Quit => return true,
            Cmd::Attach { sid, wid, pid } => self.open_live(sid, wid, pid).await,
            Cmd::Detach => {
                if let Some(l) = self.live.take() {
                    self.ok(format!("de volta à lista — a sessão \"{}\" continua rodando", l.name));
                }
            }
            other => match self.exec(other).await {
                Ok(msg) if !msg.is_empty() => self.ok(msg),
                Ok(_) => {}
                Err(e) => self.err(e),
            },
        }
        self.refresh_tree().await;
        self.last_preview = None;
        false
    }

    /// Abre a sessão no painel da direita.
    async fn open_live(&mut self, sid: u32, wid: Option<u32>, pid: Option<u32>) {
        let prep = async {
            if let Some(w) = wid {
                self.client.select_window(w).await?;
            }
            if let Some(p) = pid {
                self.client.select_pane(p).await?;
            }
            anyhow::Ok(())
        };
        if let Err(e) = prep.await {
            self.err(e);
            return;
        }
        if self.live.as_ref().is_some_and(|l| l.sid == sid) {
            return; // já aberta; a troca de janela/painel aparece sozinha
        }
        let name = self
            .tree
            .iter()
            .find(|t| t.session.id == sid)
            .map_or_else(|| format!("${sid}"), |t| t.session.name.clone());
        self.live_generation += 1;
        let inner = live_inner(self.screen);
        self.live = Some(Live::open(
            self.client.clone(),
            self.live_generation,
            sid,
            name,
            inner.width,
            inner.height,
            self.live_tx.clone(),
        ));
        self.status = None;
    }

    fn on_live_event(&mut self, ev: LiveEvent) {
        let current = self.live.as_ref().map(|l| l.generation);
        match ev {
            LiveEvent::Connected { generation } if current == Some(generation) => {
                if let Some(l) = &mut self.live {
                    l.connected = true;
                }
            }
            LiveEvent::Closed { generation, error } if current == Some(generation) => {
                let name = self.live.take().map(|l| l.name).unwrap_or_default();
                match error {
                    None => self.ok(format!("sessão \"{name}\" desanexada")),
                    Some(e) => self.err(format!("sessão \"{name}\": {e}")),
                }
                self.last_tree = None;
                self.last_preview = None;
            }
            _ => {}
        }
    }

    fn sync_live_size(&mut self) {
        let inner = live_inner(self.screen);
        if let Some(l) = &mut self.live {
            l.resize(inner.width, inner.height);
        }
    }

    async fn exec(&mut self, cmd: Cmd) -> Result<String> {
        let c = self.client.clone();
        Ok(match cmd {
            Cmd::NewSession(name) => {
                let id = c
                    .new_session(&NewSession {
                        name: name.clone(),
                        ..Default::default()
                    })
                    .await?;
                self.refresh_tree().await;
                if let Some(i) = self.rows.iter().position(|n| self.key_of(*n) == Key::Session(id)) {
                    self.list.select(Some(i));
                }
                format!("sessão \"{name}\" criada — Enter para abrir")
            }
            Cmd::NewWindow(sid, name) => {
                c.new_window(
                    sid,
                    &NewWindow {
                        name,
                        ..Default::default()
                    },
                )
                .await?;
                "janela criada".into()
            }
            Cmd::RenameSession(sid, name) => {
                c.rename_session(sid, &name).await?;
                if let Some(l) = self.live.as_mut().filter(|l| l.sid == sid) {
                    l.name = name;
                }
                "sessão renomeada".into()
            }
            Cmd::RenameWindow(wid, name) => {
                c.rename_window(wid, &name).await?;
                "janela renomeada".into()
            }
            Cmd::KillSession(sid) => {
                c.kill_session(sid).await?;
                "sessão encerrada".into()
            }
            Cmd::KillWindow(wid) => {
                c.kill_window(wid).await?;
                "janela fechada".into()
            }
            Cmd::KillPane(pid) => {
                c.kill_pane(pid).await?;
                "painel fechado".into()
            }
            Cmd::Split(pid, horizontal) => {
                c.split(
                    pid,
                    &Split {
                        horizontal,
                        ..Default::default()
                    },
                )
                .await?;
                "painel dividido".into()
            }
            Cmd::Zoom(pid) => {
                c.zoom_pane(pid).await?;
                "zoom alternado".into()
            }
            Cmd::SendCommand(pid, text) => {
                c.send_keys(
                    pid,
                    &Keys {
                        keys: text,
                        literal: true,
                        enter: true,
                    },
                )
                .await?;
                format!("comando enviado ao painel %{pid}")
            }
            Cmd::Refresh => String::new(),
            Cmd::Attach { .. } | Cmd::Detach | Cmd::Quit => unreachable!("tratado em run_cmd"),
        })
    }
}

pub async fn run(client: Client, url: &str) -> Result<()> {
    let info = client.info().await?;
    let (live_tx, mut live_rx) = mpsc::unbounded_channel();
    let mut app = App {
        client: client.clone(),
        header: format!(" TmuxLive · {url} · {} ", info.tmux),
        tree: Vec::new(),
        rows: Vec::new(),
        list: ListState::default(),
        preview: String::new(),
        preview_pane: None,
        mode: Mode::Normal,
        status: None,
        last_tree: None,
        last_preview: None,
        screen: Rect::default(),
        live: None,
        live_generation: 0,
        live_tx,
        notice: Arc::new(Mutex::new(None)),
    };
    let notice = app.notice.clone();
    tokio::spawn(async move {
        if let Some(msg) = crate::update::background().await
            && let Ok(mut n) = notice.lock()
        {
            *n = Some(msg);
        }
    });
    if !client.is_secure() {
        app.err("aviso: conexão sem HTTPS — o token trafega em texto puro");
    }

    let mut terminal = ratatui::init();
    let _ = crossterm::execute!(std::io::stdout(), crossterm::event::EnableBracketedPaste);
    let result = event_loop(&mut terminal, &mut app, &mut live_rx).await;
    let _ = crossterm::execute!(std::io::stdout(), crossterm::event::DisableBracketedPaste);
    ratatui::restore();
    result
}

async fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    live_rx: &mut mpsc::UnboundedReceiver<LiveEvent>,
) -> Result<()> {
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);

    loop {
        terminal.draw(|f| draw(f, app))?;
        app.sync_live_size();

        tokio::select! {
            ev = events.next() => {
                let Some(ev) = ev else { return Ok(()) };
                match ev? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => {
                        if let Some(cmd) = app.on_key(k)
                            && app.run_cmd(cmd).await
                        {
                            return Ok(());
                        }
                    }
                    Event::Paste(text) => app.on_paste(&text),
                    _ => {}
                }
            }
            Some(ev) = live_rx.recv() => {
                app.on_live_event(ev);
                // agrupa as saídas pendentes num único redesenho
                while let Ok(ev) = live_rx.try_recv() {
                    app.on_live_event(ev);
                }
            }
            _ = tick.tick() => app.periodic().await,
        }
    }
}

// ---------------- Desenho ----------------

fn draw(f: &mut Frame, app: &mut App) {
    app.screen = f.area();
    let a = areas(f.area());

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                app.header.clone(),
                Style::new().fg(Color::Black).bg(Color::Green).bold(),
            ),
            Span::raw(format!("  {} sessão(ões)", app.tree.len())).dim(),
            Span::styled(
                app.notice
                    .lock()
                    .ok()
                    .and_then(|n| n.clone())
                    .map(|n| format!("  {n}"))
                    .unwrap_or_default(),
                Style::new().fg(Color::Yellow),
            ),
        ])),
        a.top,
    );

    draw_tree(f, app, a.left);
    if app.live.is_some() {
        draw_live(f, app, a.right);
    } else {
        draw_preview(f, app, a.right);
    }

    let status = match &app.status {
        Some((msg, is_err, at)) if at.elapsed() < Duration::from_secs(6) => {
            let color = if *is_err { Color::Red } else { Color::Green };
            Line::from(Span::styled(format!(" {msg}"), Style::new().fg(color)))
        }
        _ if app.live.is_some() => Line::from(vec![
            Span::styled(" Ctrl-q ", Style::new().fg(Color::Black).bg(Color::Yellow).bold()),
            Span::raw(" volta à lista (a sessão continua rodando) · não use exit para sair").dim(),
        ]),
        _ => Line::from(
            " Enter abrir · n sessão · w janela · s/v dividir · i comando · r renomear · x fechar · ? ajuda · q sair",
        )
        .dim(),
    };
    f.render_widget(Paragraph::new(status), a.bottom);

    match &app.mode {
        Mode::Normal => {}
        Mode::Help => draw_help(f),
        Mode::Confirm { msg, .. } => {
            let area = popup(f.area(), 60, 5);
            f.render_widget(Clear, area);
            f.render_widget(
                Paragraph::new(msg.as_str()).wrap(Wrap { trim: true }).block(
                    Block::bordered()
                        .title(" Confirmar ")
                        .border_style(Style::new().fg(Color::Red)),
                ),
                area,
            );
        }
        Mode::Input { title, buf, .. } => {
            let area = popup(f.area(), 60, 3);
            f.render_widget(Clear, area);
            f.render_widget(
                Paragraph::new(format!("{buf}█")).block(
                    Block::bordered()
                        .title(format!(" {title} "))
                        .border_style(Style::new().fg(Color::Green)),
                ),
                area,
            );
        }
    }
}

fn draw_tree(f: &mut Frame, app: &mut App, area: Rect) {
    let live_sid = app.live.as_ref().map(|l| l.sid);
    let items: Vec<ListItem> = app
        .rows
        .iter()
        .map(|n| match *n {
            Node::Session { s } => {
                let ss = &app.tree[s].session;
                let mut spans = vec![
                    Span::styled(format!("■ {}", ss.name), Style::new().bold()),
                    Span::raw(format!("  ${} · {} jan.", ss.id, ss.windows)).dim(),
                ];
                if live_sid == Some(ss.id) {
                    spans.push(Span::styled(" ● aberta", Style::new().fg(Color::Yellow).bold()));
                } else if ss.attached > 0 {
                    spans.push(Span::styled(
                        format!(" · {} anexado(s)", ss.attached),
                        Style::new().fg(Color::Green),
                    ));
                }
                ListItem::new(Line::from(spans))
            }
            Node::Window { s, w } => {
                let tw = &app.tree[s].window_list[w];
                let ww = &tw.window;
                let style = if ww.active {
                    Style::new().fg(Color::Green)
                } else {
                    Style::new()
                };
                let detail = match tw.pane_list.as_slice() {
                    [only] => format!("  {}", only.current_path),
                    panes => format!("  {} painéis", panes.len()),
                };
                ListItem::new(Line::from(vec![
                    Span::raw(" "),
                    Span::styled(
                        format!("{}: {}{}", ww.index, ww.name, if ww.active { " *" } else { "" }),
                        style,
                    ),
                    Span::raw(detail).dim(),
                ]))
            }
            Node::Pane { s, w, p } => {
                let pp = &app.tree[s].window_list[w].pane_list[p];
                let style = if pp.active {
                    Style::new()
                } else {
                    Style::new().add_modifier(Modifier::DIM)
                };
                ListItem::new(Line::from(vec![
                    Span::raw("   "),
                    Span::styled(format!("%{} {}", pp.id, pp.current_command), style),
                    Span::raw(format!("  {}  {}×{}", pp.current_path, pp.width, pp.height)).dim(),
                ]))
            }
        })
        .collect();

    let mut block = Block::bordered().title(" Sessões ");
    if app.live.is_some() {
        block = block.border_style(Style::new().dim());
    }
    if items.is_empty() {
        f.render_widget(
            Paragraph::new("\n  Nenhuma sessão.\n  Pressione n para criar uma.")
                .dim()
                .block(block),
            area,
        );
        return;
    }
    let highlight = if app.live.is_some() {
        Style::new().add_modifier(Modifier::BOLD)
    } else {
        Style::new().bg(Color::DarkGray).add_modifier(Modifier::BOLD)
    };
    let list = List::new(items)
        .block(block)
        .highlight_style(highlight)
        .highlight_symbol("▶");
    f.render_stateful_widget(list, area, &mut app.list);
}

fn draw_live(f: &mut Frame, app: &App, area: Rect) {
    let Some(live) = &app.live else { return };
    let state = if live.connected { "AO VIVO" } else { "conectando…" };
    let block = Block::bordered()
        .title(Line::from(vec![
            Span::styled(format!(" ● {state} "), Style::new().fg(Color::Yellow).bold()),
            Span::raw(format!("{} ", live.name)).bold(),
        ]))
        .title_bottom(Line::from(" Ctrl-q volta à lista ").right_aligned().dim())
        .border_style(Style::new().fg(Color::Yellow));
    match live.parser.lock() {
        Ok(parser) => f.render_widget(PseudoTerminal::new(parser.screen()).block(block), area),
        Err(_) => f.render_widget(Paragraph::new("(erro interno no terminal)").block(block), area),
    }
}

fn draw_preview(f: &mut Frame, app: &App, area: Rect) {
    let title = match app.preview_pane {
        Some(p) => format!(" Prévia · painel %{p} · Enter abre aqui "),
        None => " Prévia ".into(),
    };
    let inner_h = area.height.saturating_sub(2) as usize;
    // mostra as últimas linhas não vazias que cabem
    let lines: Vec<&str> = app.preview.lines().collect();
    let end = lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1);
    let start = end.saturating_sub(inner_h);
    let text: Vec<Line> = lines[start..end].iter().map(|l| Line::raw(*l)).collect();
    f.render_widget(Paragraph::new(text).block(Block::bordered().title(title)), area);
}

fn draw_help(f: &mut Frame) {
    let area = popup(f.area(), 66, 21);
    f.render_widget(Clear, area);
    let help = [
        ("↑/↓  j/k", "navegar"),
        ("Enter  a", "abrir a sessão/janela/painel na direita"),
        ("Ctrl-q", "(com a sessão aberta) voltar à lista"),
        ("n", "nova sessão"),
        ("w", "nova janela na sessão selecionada"),
        ("s / v", "dividir painel em cima-embaixo / lado a lado"),
        ("z", "zoom no painel"),
        ("i", "enviar um comando ao painel (sem abrir)"),
        ("r", "renomear sessão ou janela"),
        ("x  Del", "encerrar sessão / janela / painel"),
        ("R  F5", "atualizar agora"),
        ("q  Esc", "sair"),
        ("", ""),
        ("Dica", "sair com Ctrl-q mantém tudo rodando; `exit`"),
        ("", "no último shell só reinicia o shell"),
    ];
    let lines: Vec<Line> = help
        .iter()
        .map(|(k, d)| {
            Line::from(vec![
                Span::styled(format!(" {k:<12}"), Style::new().fg(Color::Green)),
                Span::raw(*d),
            ])
        })
        .collect();
    f.render_widget(
        Paragraph::new(lines).block(Block::bordered().title(" Ajuda — qualquer tecla fecha ")),
        area,
    );
}

fn popup(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width.saturating_sub(2));
    let h = height.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 2,
        width: w,
        height: h,
    }
}
