//! Main window: servers and their sessions in the sidebar rail, terminals
//! open in tabs in the central area, link state in the status bar.
//!
//! Every network call runs on the tokio runtime; results come back through a
//! channel (`Msg`) and are applied at the start of each frame.

use std::{
    collections::HashSet,
    future::Future,
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Result;
use eframe::egui::{self, FontId, Key, Modifiers, RichText};
use tmuxlive_ai::{
    AiConfig, Alert, AnthropicProvider, ApiAction, CopilotService, DiagnosisKind, DiagnosisService,
    OpenAiCompatibleProvider, PromptContext, ProviderKind, Risk, SearchIndex, SearchResult, SessionSnapshot,
    SessionSummary, SuggestedCommand, WatchRule, Watchdog, delete_api_key, get_api_key, has_api_key, intent_to_actions,
    parse_intent, provider_for, set_api_key, summarize_capture,
};
use tmuxlive_client::{
    api::Client,
    config::{self, Config, Server},
    errors::{self, Explained},
    i18n::{self, Lang},
    live::{Live, LiveEvent},
    t,
};
use tmuxlive_proto::{Keys, NewSession, NewWindow, Split, TreeSession};

use crate::{
    ai_panel::AiPanel,
    term::{self, Selection},
    theme::{self, FAINT, Icon, Link, MUTED, TEXT},
};

/// Actions collected while drawing and applied afterwards (drawing only reads state).
type Todo = Vec<Box<dyn FnOnce(&mut DesktopApp)>>;

const REFRESH_ONLINE: Duration = Duration::from_secs(3);
const REFRESH_OFFLINE: Duration = Duration::from_secs(15);
const NOTICE_OK: Duration = Duration::from_secs(5);
/// Wait between attempts to reconnect a terminal, in seconds.
const BACKOFF: [u64; 5] = [1, 2, 4, 8, 15];
const FONT_DEFAULT: f32 = 14.0;
/// From this many servers on, the sidebar rail gets a filter.
const FILTER_FROM: usize = 6;
/// Panes captured per indexing run, at most: bounds the background work.
const SEARCH_MAX_PANES: usize = 100;
/// Pane capture lines indexed per pane.
const SEARCH_CAPTURE_LINES: u32 = 100;
/// Search results shown in the dialog.
const SEARCH_LIMIT: usize = 10;

const INSTALL_CMD: &str = "curl -fsSL https://tmuxlive.github.io/tmuxlive/install.sh | sh -s -- server";
const TOKEN_CMD: &str = "cat ~/.config/tmuxlive/token";
const DOCS_URL: &str = "https://github.com/TmuxLive/tmuxlive#readme";
/// Watchdog: seconds between sweeps of the open tabs' active panes.
const WATCHDOG_INTERVAL: Duration = Duration::from_secs(60);
/// Watchdog: do not re-alert the same error within this long.
const WATCHDOG_DEDUPE_SECS: u64 = 3_600;
/// Watchdog: capture lines per pane in a sweep.
const WATCHDOG_CAPTURE_LINES: u32 = 100;
/// Watchdog: panes observed per sweep (one per open tab).
const WATCHDOG_MAX_PANES: usize = 20;

enum Conn {
    Connecting,
    Online,
    Offline(Explained),
}

struct ServerView {
    server: Server,
    client: Option<Client>,
    /// HTTPS or loopback: the token does not travel unencrypted.
    secure: bool,
    conn: Conn,
    tree: Vec<TreeSession>,
    last: Option<Instant>,
    loading: bool,
    /// Changes when the server is edited, to discard stale responses.
    generation: u64,
}

impl ServerView {
    fn link(&self) -> Link {
        match self.conn {
            Conn::Connecting => Link::Connecting,
            Conn::Offline(_) => Link::Down,
            Conn::Online if self.secure => Link::Secure,
            Conn::Online => Link::Exposed,
        }
    }

    /// Seconds until the next automatic attempt for a server that is down.
    fn retry_in(&self) -> u64 {
        let elapsed = self.last.map_or(REFRESH_OFFLINE, |t| t.elapsed());
        REFRESH_OFFLINE.saturating_sub(elapsed).as_secs() + 1
    }

    fn online(&self) -> bool {
        matches!(self.conn, Conn::Online)
    }
}

enum TabState {
    Connecting,
    Live,
    Reconnecting { attempt: u32, at: Instant, reason: String },
}

struct Tab {
    id: u64,
    server: String,
    sid: u32,
    name: String,
    live: Live,
    /// Identifies the current connection in terminal events.
    conn_gen: u64,
    /// New connection trying to replace the one that dropped (the old one stays on screen).
    pending: Option<(u64, Live)>,
    state: TabState,
    sel: Selection,
}

enum Msg {
    Info {
        server: String,
        generation: u64,
        result: Result<(), Explained>,
    },
    Tree {
        server: String,
        generation: u64,
        result: Result<Vec<TreeSession>, Explained>,
    },
    /// End of an action (create, rename, kill...). `open` opens the created session.
    Done {
        server: String,
        result: Result<String, Explained>,
        open: Option<u32>,
    },
    /// Server dialog test.
    Tested {
        result: Result<Server, Explained>,
    },
    /// Update check (`manual`: requested by the user).
    Update {
        manual: bool,
        result: Result<Option<String>, Explained>,
    },
    /// Copilot answer for the active pane.
    CopilotExplain {
        result: Result<String, String>,
    },
    /// Copilot suggestion for the active pane.
    CopilotSuggest {
        result: Result<SuggestedCommand, String>,
    },
    /// Diagnosis of the active pane (local pattern detectors, plus
    /// provider prose in `explanation` when a remote provider is set).
    Diagnosed {
        result: Result<SessionSummary, String>,
        explanation: Option<Result<String, String>>,
    },
    /// Model list fetched from a provider's API (`GET /models`) for the
    /// AI settings dialog.
    ModelsFetched {
        result: Result<Vec<String>, String>,
    },
    /// Watchdog sweep finished: the watchdog (with its updated events)
    /// comes back with the alerts raised by this sweep.
    WatchdogChecked {
        watchdog: Watchdog,
        alerts: Vec<Alert>,
        /// Panes captured / captures that failed.
        captured: usize,
        failed: usize,
    },
    /// Semantic search index finished building (background captures).
    SearchIndexed {
        result: Result<SearchIndex, String>,
    },
    Live(LiveEvent),
}

/// What a copilot request returned, before it becomes a `Msg`.
enum CopilotOutcome {
    Explain(String),
    Suggest(SuggestedCommand),
}

#[derive(Clone)]
enum Action {
    NewSession,
    NewWindow(u32),
    RenameSession(u32),
    RenameWindow(u32),
    SendCommand(u32),
    KillSession(u32),
    KillWindow(u32),
    KillPane(u32),
    RemoveServer,
}

/// Provider choice in the AI settings dialog (the vendor; the endpoint
/// lives in the dialog's `endpoint` field, the key in the keyring).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProviderChoice {
    Local,
    Ollama,
    OpenAi,
    Anthropic,
}

impl ProviderChoice {
    fn from_kind(kind: &ProviderKind) -> Self {
        match kind {
            ProviderKind::LocalStub => Self::Local,
            ProviderKind::Ollama { .. } => Self::Ollama,
            ProviderKind::OpenAI { .. } | ProviderKind::External { .. } => Self::OpenAi,
            ProviderKind::Anthropic { .. } => Self::Anthropic,
        }
    }

    fn to_kind(self, endpoint: String) -> ProviderKind {
        match self {
            Self::Local => ProviderKind::LocalStub,
            Self::Ollama => ProviderKind::Ollama { endpoint },
            Self::OpenAi => ProviderKind::OpenAI { endpoint },
            Self::Anthropic => ProviderKind::Anthropic { endpoint },
        }
    }

    /// Default endpoint URL for this vendor (empty for local).
    fn default_endpoint(&self) -> &'static str {
        match self {
            Self::Local => "",
            Self::Ollama => "http://localhost:11434/v1",
            Self::OpenAi => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com/v1",
        }
    }

    /// Keyring/env key id for this vendor, if it takes a key.
    fn key_id(&self) -> Option<&'static str> {
        match self {
            Self::Local => None,
            Self::Ollama => Some("ollama"),
            Self::OpenAi => Some("openai"),
            Self::Anthropic => Some("anthropic"),
        }
    }
}

enum Dialog {
    Server {
        /// Original name when editing an existing server.
        editing: Option<String>,
        form: Server,
        busy: bool,
        error: Option<Explained>,
        reveal: bool,
        focus: bool,
        /// Explicit confirmation to save a server without HTTPS.
        ack_http: bool,
        /// Saved URL (when editing): a confirmation already given holds while it does not change.
        orig_url: String,
    },
    Input {
        server: String,
        title: String,
        label: String,
        button: String,
        value: String,
        action: Action,
        focus: bool,
        /// Validation error, shown in the dialog itself.
        error: Option<String>,
    },
    Confirm {
        server: String,
        title: String,
        body: String,
        button: String,
        action: Action,
    },
    Palette {
        query: String,
        selected: usize,
    },
    /// Semantic search over pane captures: `results` are cached for the
    /// query in `searched` and recomputed when the query changes.
    Search {
        query: String,
        searched: String,
        selected: usize,
        results: Vec<SearchResult>,
    },
    /// Natural-language command bar: plain words parsed into API
    /// actions, shown for confirmation before anything runs.
    NlCommand {
        input: String,
        focus: bool,
    },
    /// AI settings: a working copy of `Config::ai`, saved on Save.
    /// The API key is typed here but saved to the system keyring, never
    /// to the config file; `models` holds the last fetched model list.
    AiSettings {
        enabled: bool,
        choice: ProviderChoice,
        endpoint: String,
        api_key: String,
        api_key_saved: bool,
        model: String,
        models: Vec<String>,
        models_fetching: bool,
        models_error: Option<String>,
        models_fetched_once: bool,
        redact: bool,
        max_capture: String,
    },
    /// Watchdog alerts list (the alerts live in the app, not in the dialog).
    Watchdog,
}

struct Notice {
    text: String,
    detail: Option<String>,
    error: bool,
    at: Instant,
    /// Closed tab that can be reopened from the notice itself.
    reopen: Option<(String, u32)>,
}

/// One watchdog alert shown in the alerts dialog. The watchdog itself
/// groups occurrences; this is the row the user sees, newest first.
#[derive(Clone)]
struct WatchAlert {
    rule: String,
    server: String,
    session: String,
    /// The (redacted) matching line.
    line: String,
    occurrences: u32,
    /// Unix seconds of the first / last occurrence.
    first_seen: u64,
    last_seen: u64,
}

pub struct DesktopApp {
    rt: tokio::runtime::Handle,
    ctx: egui::Context,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    live_tx: tokio::sync::mpsc::UnboundedSender<LiveEvent>,
    cfg: Config,
    /// `client.toml` could not be read: nothing is written until that is fixed.
    config_error: Option<Explained>,
    servers: Vec<ServerView>,
    tabs: Vec<Tab>,
    active: Option<u64>,
    next_id: u64,
    dialog: Option<Dialog>,
    notice: Option<Notice>,
    font: FontId,
    focus_terminal: bool,
    terminal_focused: bool,
    update_notice: Option<String>,
    checking_update: bool,
    help_open: bool,
    filter: String,
    warned_old_server: HashSet<String>,
    /// Request to move keyboard focus to the rail (Ctrl+Shift+E).
    focus_rail: bool,
    /// Copilot panel state (rendered next to the active terminal tab).
    ai_panel: AiPanel,
    /// Whether the copilot panel is shown.
    ai_panel_open: bool,
    /// Last copilot error, shown in the panel.
    ai_error: Option<String>,
    /// Last diagnosis of the active pane, shown in the diagnosis panel.
    diagnosis: Option<SessionSummary>,
    /// Provider prose for the last diagnosis, when a remote provider is
    /// configured (`None` for local-only diagnosis).
    diagnosis_explanation: Option<Result<String, String>>,
    /// Whether the diagnosis panel is shown.
    diagnosis_open: bool,
    /// A diagnosis is running (capture in flight).
    diagnosis_busy: bool,
    /// Last diagnosis error, shown in the panel.
    diagnosis_error: Option<String>,
    /// Watchdog: background error monitoring. `None` while AI is off
    /// or before the first sweep.
    watchdog: Option<Watchdog>,
    /// Alerts the watchdog raised, newest first.
    watchdog_alerts: Vec<WatchAlert>,
    /// Whether a watchdog sweep is running.
    watchdog_busy: bool,
    /// When the next sweep may run.
    watchdog_next: Instant,
    /// Alerts raised since the dialog was last opened (status bar badge).
    watchdog_unseen: usize,
    /// Last sweep could not capture any pane.
    watchdog_error: Option<String>,
    /// In-memory semantic search index (pane captures), rebuilt on demand.
    search_index: Option<SearchIndex>,
    /// A background indexing run is in progress.
    search_indexing: bool,
    /// Last indexing failure, shown in the search dialog.
    search_error: Option<String>,
}

impl DesktopApp {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: tokio::runtime::Handle) -> Self {
        let ctx = cc.egui_ctx.clone();
        theme::apply(&ctx);
        crate::fonts::install(&ctx);
        let (tx, rx) = mpsc::channel();

        // terminal events → interface channel, waking the window
        let (live_tx, mut live_rx) = tokio::sync::mpsc::unbounded_channel::<LiveEvent>();
        {
            let (tx, ctx) = (tx.clone(), ctx.clone());
            rt.spawn(async move {
                while let Some(ev) = live_rx.recv().await {
                    if !matches!(ev, LiveEvent::Output) && tx.send(Msg::Live(ev)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }

        let (cfg, config_error) = match config::load() {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(errors::explain(&e))),
        };
        let font = FontId::monospace(cfg.font_size.unwrap_or(FONT_DEFAULT).clamp(9.0, 28.0));
        let mut app = Self {
            rt,
            ctx,
            tx,
            rx,
            live_tx,
            servers: Vec::new(),
            cfg,
            config_error,
            tabs: Vec::new(),
            active: None,
            next_id: 1,
            dialog: None,
            notice: None,
            font,
            focus_terminal: false,
            terminal_focused: false,
            update_notice: None,
            checking_update: false,
            help_open: false,
            filter: String::new(),
            warned_old_server: HashSet::new(),
            focus_rail: false,
            ai_panel: AiPanel::new(),
            ai_panel_open: false,
            ai_error: None,
            diagnosis: None,
            diagnosis_explanation: None,
            diagnosis_open: false,
            diagnosis_busy: false,
            diagnosis_error: None,
            watchdog: None,
            watchdog_alerts: Vec::new(),
            watchdog_busy: false,
            watchdog_next: Instant::now() + Duration::from_secs(15),
            watchdog_unseen: 0,
            watchdog_error: None,
            search_index: None,
            search_indexing: false,
            search_error: None,
        };
        let list = app.cfg.servers.clone();
        for s in list {
            app.add_view(s);
        }
        // automatic check (at most once a day)
        app.spawn(async {
            Msg::Update {
                manual: false,
                result: Ok(tmuxlive_client::update::background().await),
            }
        });
        app
    }

    // ---------- Utilities ----------

    fn ok(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice {
            text: text.into(),
            detail: None,
            error: false,
            at: Instant::now(),
            reopen: None,
        });
    }

    fn fail(&mut self, text: impl Into<String>, detail: Option<String>) {
        self.notice = Some(Notice {
            text: text.into(),
            detail,
            error: true,
            at: Instant::now(),
            reopen: None,
        });
    }

    fn fail_explained(&mut self, prefix: &str, e: &Explained) {
        let text = if prefix.is_empty() {
            e.summary.clone()
        } else {
            format!("{prefix} · {}", e.summary)
        };
        self.fail(text, (e.detail != e.summary).then(|| e.detail.clone()));
    }

    fn spawn<F>(&self, fut: F)
    where
        F: Future<Output = Msg> + Send + 'static,
    {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            let _ = tx.send(fut.await);
            ctx.request_repaint();
        });
    }

    fn view(&self, name: &str) -> Option<&ServerView> {
        self.servers.iter().find(|v| v.server.name == name)
    }

    fn view_mut(&mut self, name: &str) -> Option<&mut ServerView> {
        self.servers.iter_mut().find(|v| v.server.name == name)
    }

    fn client(&self, name: &str) -> Option<Client> {
        self.view(name).and_then(|v| v.client.clone())
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tabs.iter().find(|t| Some(t.id) == self.active)
    }

    /// "Current" server: the active tab's, else the default, else the first online one.
    fn current_server(&self) -> Option<String> {
        self.active_tab()
            .map(|t| t.server.clone())
            .or_else(|| {
                self.cfg
                    .default
                    .clone()
                    .filter(|d| self.view(d).is_some_and(ServerView::online))
            })
            .or_else(|| self.servers.iter().find(|v| v.online()).map(|v| v.server.name.clone()))
    }

    fn save_config(&mut self) -> bool {
        if self.config_error.is_some() {
            self.fail(t!("config-locked"), None);
            return false;
        }
        match config::save(&self.cfg) {
            Ok(_) => true,
            Err(e) => {
                self.fail(t!("toast-save-config-failed", error = format!("{e:#}")), None);
                false
            }
        }
    }

    fn reload_config(&mut self) {
        match config::load() {
            Ok(cfg) => {
                self.cfg = cfg;
                self.config_error = None;
                self.servers.clear();
                self.tabs.clear();
                self.active = None;
                let list = self.cfg.servers.clone();
                for s in list {
                    self.add_view(s);
                }
            }
            Err(e) => self.config_error = Some(errors::explain(&e)),
        }
    }

    // ---------- Servers ----------

    fn add_view(&mut self, server: Server) {
        let mut v = ServerView {
            client: None,
            secure: false,
            conn: Conn::Connecting,
            tree: Vec::new(),
            last: None,
            loading: false,
            generation: self.next_id,
            server,
        };
        self.next_id += 1;
        match v.server.client() {
            Ok(c) => {
                v.secure = c.is_secure();
                v.client = Some(c);
            }
            Err(e) => v.conn = Conn::Offline(errors::explain(&e)),
        }
        self.servers.push(v);
        let name = self.servers.last().unwrap().server.name.clone();
        self.connect(&name);
    }

    /// Tests the connection and, if it works, fetches the server's tree.
    fn connect(&mut self, name: &str) {
        let Some(v) = self.view_mut(name) else { return };
        let Some(client) = v.client.clone() else { return };
        v.loading = true;
        v.last = Some(Instant::now());
        let (server, generation) = (name.to_string(), v.generation);
        self.spawn(async move {
            let result = client.info().await.map(drop).map_err(|e| errors::explain(&e));
            Msg::Info {
                server,
                generation,
                result,
            }
        });
    }

    fn refresh(&mut self, name: &str) {
        let Some(v) = self.view_mut(name) else { return };
        if !v.online() {
            return self.connect(name);
        }
        let Some(client) = v.client.clone() else { return };
        v.loading = true;
        v.last = Some(Instant::now());
        let (server, generation) = (name.to_string(), v.generation);
        self.spawn(async move {
            Msg::Tree {
                server,
                generation,
                result: client.tree().await.map_err(|e| errors::explain(&e)),
            }
        });
    }

    fn periodic(&mut self) {
        let due: Vec<String> = self
            .servers
            .iter()
            .filter(|v| v.client.is_some() && !v.loading)
            .filter(|v| {
                let every = if v.online() { REFRESH_ONLINE } else { REFRESH_OFFLINE };
                v.last.is_none_or(|t| t.elapsed() >= every)
            })
            .map(|v| v.server.name.clone())
            .collect();
        for name in due {
            self.refresh(&name);
        }

        // dropped terminals: retry when it is time
        let now = Instant::now();
        let ready: Vec<u64> = self
            .tabs
            .iter()
            .filter(|t| t.pending.is_none() && matches!(t.state, TabState::Reconnecting { at, .. } if at <= now))
            .map(|t| t.id)
            .collect();
        for id in ready {
            self.reconnect(id);
        }

        // watchdog: observe the active pane of every open tab, at most once a minute
        if self.cfg.ai.enabled && !self.watchdog_busy && self.watchdog_next <= Instant::now() {
            self.watchdog_sweep();
        }
    }

    // ---------- Messages ----------

    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Info {
                    server,
                    generation,
                    result,
                } => {
                    let Some(v) = self.view_mut(&server).filter(|v| v.generation == generation) else {
                        continue;
                    };
                    v.loading = false;
                    match result {
                        Ok(()) => {
                            v.conn = Conn::Online;
                            v.last = None; // fetch the tree now
                            let ids: Vec<u64> = self.tabs.iter().filter(|t| t.server == server).map(|t| t.id).collect();
                            for id in ids {
                                self.reconnect_now(id);
                            }
                        }
                        Err(e) => {
                            // the tree stays (dimmed): the sessions are still there
                            v.conn = Conn::Offline(e);
                        }
                    }
                }
                Msg::Tree {
                    server,
                    generation,
                    result,
                } => {
                    let Some(v) = self.view_mut(&server).filter(|v| v.generation == generation) else {
                        continue;
                    };
                    v.loading = false;
                    match result {
                        Ok(tree) => {
                            v.tree = tree;
                            // tab names follow the tree (new or renamed session)
                            let names: Vec<(u32, String)> =
                                v.tree.iter().map(|s| (s.session.id, s.session.name.clone())).collect();
                            for tab in self.tabs.iter_mut().filter(|t| t.server == server) {
                                if let Some((_, n)) = names.iter().find(|(id, _)| *id == tab.sid) {
                                    tab.name.clone_from(n);
                                }
                            }
                        }
                        Err(e) => {
                            // the tree stays (dimmed): the sessions are still there
                            v.conn = Conn::Offline(e);
                        }
                    }
                }
                Msg::Done { server, result, open } => {
                    match result {
                        Ok(m) if !m.is_empty() => self.ok(format!("{server} · {m}")),
                        Ok(_) => {}
                        Err(e) => {
                            let old = matches!(e.kind, errors::Kind::Problem(errors::Problem::OldServer));
                            // the old-server notice shows once per server (the wheel triggers many)
                            if !old || self.warned_old_server.insert(server.clone()) {
                                self.fail_explained(&server, &e);
                            }
                        }
                    }
                    if let Some(sid) = open {
                        self.open(&server, sid, None, None);
                    }
                    if let Some(v) = self.view_mut(&server) {
                        v.last = None;
                    }
                }
                Msg::Tested { result } => self.on_tested(result),
                Msg::Update { manual, result } => {
                    self.checking_update = false;
                    match result {
                        Ok(Some(m)) if manual => self.ok(m),
                        Ok(Some(m)) => self.update_notice = Some(m),
                        Ok(None) => {}
                        Err(e) => self.fail_explained(&t!("update-check-label"), &e),
                    }
                }
                Msg::CopilotExplain { result } => {
                    self.ai_panel.busy = false;
                    match result {
                        Ok(answer) => {
                            self.ai_panel.set_answer(answer, None);
                            self.ai_error = None;
                        }
                        Err(e) => self.ai_error = Some(e),
                    }
                }
                Msg::CopilotSuggest { result } => {
                    self.ai_panel.busy = false;
                    match result {
                        Ok(suggested) => {
                            self.ai_panel
                                .set_answer(suggested.explanation.clone(), Some(suggested.approval.clone()));
                            self.ai_error = None;
                        }
                        Err(e) => self.ai_error = Some(e),
                    }
                }
                Msg::Diagnosed { result, explanation } => {
                    self.diagnosis_busy = false;
                    self.diagnosis_explanation = explanation;
                    match result {
                        Ok(summary) => {
                            self.diagnosis = Some(summary);
                            self.diagnosis_error = None;
                        }
                        Err(e) => self.diagnosis_error = Some(e),
                    }
                }
                Msg::ModelsFetched { result } => {
                    if let Some(Dialog::AiSettings {
                        models,
                        models_fetching,
                        models_error,
                        ..
                    }) = &mut self.dialog
                    {
                        *models_fetching = false;
                        match result {
                            Ok(list) => {
                                *models = list;
                                *models_error = None;
                            }
                            Err(e) => *models_error = Some(e),
                        }
                    }
                }
                Msg::WatchdogChecked {
                    watchdog,
                    alerts,
                    captured,
                    failed,
                } => {
                    self.watchdog_busy = false;
                    self.watchdog_next = Instant::now() + WATCHDOG_INTERVAL;
                    // AI was switched off while the sweep ran: drop the result.
                    if self.cfg.ai.enabled {
                        self.watchdog = Some(watchdog);
                        self.watchdog_error = (captured == 0 && failed > 0).then(|| t!("watchdog-capture-failed"));
                        let now = now_secs();
                        for alert in alerts {
                            if let Some(existing) = self.watchdog_alerts.iter_mut().find(|a| {
                                a.rule == alert.rule_name
                                    && a.server == alert.server
                                    && a.session == alert.session
                                    && a.line == alert.first_line
                            }) {
                                // same finding again (after the dedupe window):
                                // update the row in place, no new badge
                                existing.occurrences = alert.occurrences;
                                existing.last_seen = now;
                            } else {
                                self.watchdog_alerts.push(WatchAlert {
                                    rule: alert.rule_name,
                                    server: alert.server,
                                    session: alert.session,
                                    line: alert.first_line,
                                    occurrences: alert.occurrences,
                                    first_seen: alert.since_secs,
                                    last_seen: now,
                                });
                                self.watchdog_unseen += 1;
                            }
                        }
                        self.watchdog_alerts
                            .sort_by(|a, b| b.last_seen.cmp(&a.last_seen).then(b.first_seen.cmp(&a.first_seen)));
                    }
                }
                Msg::SearchIndexed { result } => {
                    self.search_indexing = false;
                    match result {
                        Ok(index) => {
                            self.search_index = Some(index);
                            self.search_error = None;
                        }
                        Err(e) => self.search_error = Some(e),
                    }
                    // The index changed: recompute the dialog's results on the next frame.
                    if let Some(Dialog::Search { searched, .. }) = &mut self.dialog {
                        searched.clear();
                    }
                }
                Msg::Live(ev) => self.on_live(ev),
            }
        }
    }

    fn on_live(&mut self, ev: LiveEvent) {
        match ev {
            LiveEvent::Connected { generation } => {
                let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|t| t.conn_gen == generation || t.pending.as_ref().is_some_and(|(g, _)| *g == generation))
                else {
                    return;
                };
                let reconnected = if let Some((g, live)) = tab.pending.take_if(|(g, _)| *g == generation) {
                    tab.live = live; // the new connection replaces the one that dropped
                    tab.conn_gen = g;
                    tab.sel.clear();
                    true
                } else {
                    false
                };
                tab.state = TabState::Live;
                let label = format!("{} · {}", tab.server, tab.name);
                let active = self.active == Some(tab.id);
                if reconnected {
                    if active {
                        self.focus_terminal = true;
                    }
                    self.ok(t!("tab-reconnected", label = label));
                }
            }
            LiveEvent::Closed { generation, error } => {
                let Some(i) = self.tabs.iter().position(|t| {
                    t.conn_gen == generation || t.pending.as_ref().is_some_and(|(g, _)| *g == generation)
                }) else {
                    return;
                };
                let current = self.tabs[i].conn_gen == generation;
                match error {
                    // detach or killed session: the tab closes
                    None if current => {
                        let tab = self.tabs.remove(i);
                        // ask the server whether the session still exists: killed or just detached
                        if let Some(c) = self.client(&tab.server) {
                            let (name, sid) = (tab.name.clone(), tab.sid);
                            self.quick(&tab.server, async move {
                                let alive = c.tree().await?.iter().any(|s| s.session.id == sid);
                                Ok(if alive {
                                    t!("tab-ended-detached", session = &name)
                                } else {
                                    t!("tab-ended-killed", session = &name)
                                })
                            });
                        }
                        self.fix_active(i);
                        if let Some(v) = self.view_mut(&tab.server) {
                            v.last = None;
                        }
                    }
                    other => {
                        // connection dropped: the tab stays, with the last frame, and retries
                        let tab = &mut self.tabs[i];
                        tab.pending = None;
                        let attempt = match tab.state {
                            TabState::Reconnecting { attempt, .. } => attempt + 1,
                            _ => 0,
                        };
                        let wait = BACKOFF[(attempt as usize).min(BACKOFF.len() - 1)];
                        tab.state = TabState::Reconnecting {
                            attempt,
                            at: Instant::now() + Duration::from_secs(wait),
                            // the likely cause, not the technical chain
                            reason: other
                                .map(|r| errors::explain(&anyhow::anyhow!(r)).summary)
                                .unwrap_or_default(),
                        };
                    }
                }
            }
            LiveEvent::Output => {}
        }
    }

    // ---------- Terminals ----------

    /// Opens (or shows) the session's tab, first switching to the window/pane.
    fn open(&mut self, server: &str, sid: u32, wid: Option<u32>, pid: Option<u32>) {
        let Some(client) = self.client(server) else { return };
        if wid.is_some() || pid.is_some() {
            let c = client.clone();
            let srv = server.to_string();
            self.spawn(async move {
                let r: Result<()> = async {
                    if let Some(w) = wid {
                        c.select_window(w).await?;
                    }
                    if let Some(p) = pid {
                        c.select_pane(p).await?;
                    }
                    Ok(())
                }
                .await;
                Msg::Done {
                    server: srv,
                    result: r.map(|_| String::new()).map_err(|e| errors::explain(&e)),
                    open: None,
                }
            });
        }
        self.focus_terminal = true;
        if let Some(t) = self.tabs.iter().find(|t| t.server == server && t.sid == sid) {
            self.active = Some(t.id);
            return;
        }
        let name = self
            .view(server)
            .and_then(|v| v.tree.iter().find(|t| t.session.id == sid))
            .map_or_else(|| format!("${sid}"), |t| t.session.name.clone());
        let id = self.next_id;
        self.next_id += 1;
        let live = Live::open(client, id, sid, name.clone(), 120, 32, self.live_tx.clone());
        self.tabs.push(Tab {
            id,
            server: server.to_string(),
            sid,
            name,
            live,
            conn_gen: id,
            pending: None,
            state: TabState::Connecting,
            sel: Selection::default(),
        });
        self.active = Some(id);
    }

    fn reconnect(&mut self, id: u64) {
        if let Some(server) = self.tabs.iter().find(|t| t.id == id).map(|t| t.server.clone())
            && self.view(&server).is_some_and(|v| !v.online() && !v.loading)
        {
            self.connect(&server);
        }
        let conn_gen = self.next_id;
        self.next_id += 1;
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        let Some(client) = self.client(&tab.server) else { return };
        let live = Live::open(
            client,
            conn_gen,
            tab.sid,
            tab.name.clone(),
            120,
            32,
            self.live_tx.clone(),
        );
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.pending = Some((conn_gen, live));
        }
    }

    fn reconnect_now(&mut self, id: u64) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
            && let TabState::Reconnecting { at, .. } = &mut tab.state
        {
            *at = Instant::now();
        }
    }

    fn close_tab(&mut self, id: u64) {
        if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
            let tab = self.tabs.remove(i); // dropping the Live closes the connection; the session goes on
            self.ok(t!("tab-closed", session = &tab.name, server = &tab.server));
            if let Some(n) = &mut self.notice {
                n.reopen = Some((tab.server.clone(), tab.sid));
            }
            self.fix_active(i);
            self.focus_terminal = true;
        }
    }

    fn fix_active(&mut self, removed_index: usize) {
        if self.active.is_some_and(|a| self.tabs.iter().any(|t| t.id == a)) {
            return;
        }
        self.active = self
            .tabs
            .get(removed_index.min(self.tabs.len().saturating_sub(1)))
            .map(|t| t.id);
    }

    fn cycle_tab(&mut self, step: isize) {
        if self.tabs.is_empty() {
            return;
        }
        let i = self.tabs.iter().position(|t| Some(t.id) == self.active).unwrap_or(0) as isize;
        let n = self.tabs.len() as isize;
        self.active = Some(self.tabs[((i + step).rem_euclid(n)) as usize].id);
        self.focus_terminal = true;
    }

    /// Mouse wheel on a terminal without mouse mode: the active pane's history, through tmux.
    fn scroll(&mut self, server: &str, sid: u32, lines: i32) {
        let Some(c) = self.client(server) else { return };
        let Some(pid) = self
            .view(server)
            .and_then(|v| v.tree.iter().find(|t| t.session.id == sid))
            .and_then(|t| t.active_pane())
            .map(|p| p.id)
        else {
            return;
        };
        self.quick(server, async move {
            c.scroll(pid, lines).await?;
            Ok(String::new())
        });
    }

    fn set_font(&mut self, size: f32) {
        self.font.size = size.clamp(9.0, 28.0);
        self.cfg.font_size = (self.font.size != FONT_DEFAULT).then_some(self.font.size);
        if self.config_error.is_none() {
            let _ = config::save(&self.cfg);
        }
        self.focus_terminal = true;
    }

    // ---------- Actions ----------

    fn run_action(&mut self, server: &str, action: Action, text: String) {
        if let Action::RemoveServer = action {
            return self.remove_server(server);
        }
        let Some(c) = self.client(server) else { return };
        let text = if text.is_empty() && matches!(action, Action::NewSession) {
            self.next_session_name(server)
        } else {
            text
        };
        let opt = (!text.is_empty()).then(|| text.clone());
        let server_s = server.to_string();
        if text.is_empty()
            && matches!(
                action,
                Action::RenameSession(_) | Action::RenameWindow(_) | Action::SendCommand(_)
            )
        {
            return self.fail(t!("toast-empty-text"), None);
        }
        self.spawn(async move {
            let mut open = None;
            let r: Result<String> = async {
                Ok(match action {
                    Action::NewSession => {
                        let id = c
                            .new_session(&NewSession {
                                name: text.clone(),
                                ..Default::default()
                            })
                            .await?;
                        open = Some(id);
                        t!("action-session-created", name = &text)
                    }
                    Action::NewWindow(sid) => {
                        c.new_window(
                            sid,
                            &NewWindow {
                                name: opt,
                                ..Default::default()
                            },
                        )
                        .await?;
                        t!("action-window-created")
                    }
                    Action::RenameSession(sid) => {
                        c.rename_session(sid, &text).await?;
                        t!("action-session-renamed")
                    }
                    Action::RenameWindow(wid) => {
                        c.rename_window(wid, &text).await?;
                        t!("action-window-renamed")
                    }
                    Action::SendCommand(pid) => {
                        c.send_keys(
                            pid,
                            &Keys {
                                keys: text,
                                literal: true,
                                enter: true,
                            },
                        )
                        .await?;
                        t!("action-command-sent")
                    }
                    Action::KillSession(sid) => {
                        c.kill_session(sid).await?;
                        t!("action-session-killed")
                    }
                    Action::KillWindow(wid) => {
                        c.kill_window(wid).await?;
                        t!("action-window-closed")
                    }
                    Action::KillPane(pid) => {
                        c.kill_pane(pid).await?;
                        t!("action-pane-closed")
                    }
                    Action::RemoveServer => unreachable!(),
                })
            }
            .await;
            Msg::Done {
                server: server_s,
                result: r.map_err(|e| errors::explain(&e)),
                open,
            }
        });
    }

    // ---------- Copilot ----------

    /// Ask the copilot about the active pane: explain the capture, or
    /// suggest one command for the goal in the panel. The capture runs
    /// on the tokio runtime and the (synchronous) provider call runs in
    /// `spawn_blocking`, so the egui thread never blocks; the answer
    /// comes back as a `Msg`. Nothing is sent to the pane here.
    fn ask_copilot(&mut self, suggest: bool) {
        if !self.cfg.ai.enabled {
            return;
        }
        let Some((server, _sid, pid, pane_command)) = self.active_pane_target() else {
            return;
        };
        let Some(client) = self.client(&server) else {
            return;
        };
        let question = self.ai_panel.question.clone();
        if suggest && question.trim().is_empty() {
            self.ai_error = Some(t!("copilot-need-goal"));
            return;
        }
        let session = self.active_tab().map(|t| t.name.clone()).unwrap_or_default();
        let config = self.cfg.ai.clone();
        // Remote providers need an API key (except Ollama); a missing key
        // is reported in the panel instead of calling anything.
        let provider = match provider_for(&config) {
            Ok(provider) => provider,
            Err(e) => {
                self.ai_error = Some(format!("{e}"));
                return;
            }
        };
        self.ai_panel.ask(&question);
        self.ai_error = None;
        self.spawn(async move {
            let context = PromptContext {
                server: Some(server),
                session: Some(session),
                pane_command: Some(pane_command),
            };
            let result = match client.capture(pid, 200, false).await {
                Ok(capture) => {
                    let svc = CopilotService::new(config, provider);
                    match tokio::task::spawn_blocking(move || {
                        if suggest {
                            svc.suggest_command(&context, &capture, &question)
                                .map(CopilotOutcome::Suggest)
                        } else {
                            svc.explain_capture(&context, &capture).map(CopilotOutcome::Explain)
                        }
                    })
                    .await
                    {
                        Ok(Ok(CopilotOutcome::Explain(answer))) => Ok(Msg::CopilotExplain { result: Ok(answer) }),
                        Ok(Ok(CopilotOutcome::Suggest(suggested))) => Ok(Msg::CopilotSuggest { result: Ok(suggested) }),
                        Ok(Err(e)) => Err(format!("{e}")),
                        Err(e) => Err(format!("{e}")),
                    }
                }
                Err(e) => Err(format!("{e:#}")),
            };
            match result {
                Ok(msg) => msg,
                Err(e) => {
                    if suggest {
                        Msg::CopilotSuggest { result: Err(e) }
                    } else {
                        Msg::CopilotExplain { result: Err(e) }
                    }
                }
            }
        });
    }

    /// Fetch the model list for the provider chosen in the AI settings
    /// dialog (`GET /models`). The HTTP call runs in `spawn_blocking`,
    /// so the egui thread never blocks; the list comes back as
    /// `Msg::ModelsFetched`. A typed (not yet saved) key wins over the
    /// saved one, so the list can be fetched before saving.
    fn fetch_ai_models(&mut self, kind: ProviderKind, typed_key: String) {
        use tmuxlive_ai::AiProvider;
        if let Some(Dialog::AiSettings {
            models_fetching,
            models_error,
            ..
        }) = &mut self.dialog
        {
            *models_fetching = true;
            *models_error = None;
        } else {
            return;
        }
        let key = if typed_key.trim().is_empty() {
            kind.key_id().and_then(get_api_key)
        } else {
            Some(typed_key.trim().to_string())
        };
        self.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                let provider: Box<dyn AiProvider> = match &kind {
                    ProviderKind::LocalStub => {
                        return Err("model listing is not supported by local-stub".to_string());
                    }
                    ProviderKind::Ollama { endpoint } => {
                        Box::new(OpenAiCompatibleProvider::new("ollama", endpoint, key, None))
                    }
                    ProviderKind::OpenAI { endpoint } | ProviderKind::External { endpoint } => {
                        let Some(key) = key else {
                            return Err("API key missing. Add it in AI settings.".to_string());
                        };
                        Box::new(OpenAiCompatibleProvider::new("openai", endpoint, Some(key), None))
                    }
                    ProviderKind::Anthropic { endpoint } => {
                        let Some(key) = key else {
                            return Err("API key missing. Add it in AI settings.".to_string());
                        };
                        Box::new(AnthropicProvider::new(endpoint, key, None))
                    }
                };
                provider.list_models().map_err(|e| format!("{e}"))
            })
            .await;
            match result {
                Ok(Ok(list)) => Msg::ModelsFetched { result: Ok(list) },
                Ok(Err(e)) => Msg::ModelsFetched { result: Err(e) },
                Err(e) => Msg::ModelsFetched {
                    result: Err(format!("{e}")),
                },
            }
        });
    }

    /// The copilot panel, rendered in the right rail next to the terminal.
    fn draw_ai_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(t!("copilot-title"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::icon_button(ui, Icon::Close, t!("tab-close-tooltip")).clicked() {
                    self.ai_panel_open = false;
                }
            });
        });
        ui.add_space(6.0);
        ui.label(RichText::new(t!("copilot-question-hint")).small().color(MUTED));
        ui.add(
            egui::TextEdit::singleline(&mut self.ai_panel.question)
                .hint_text(t!("copilot-question-hint"))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let busy = self.ai_panel.busy;
            if theme::primary_button(ui, !busy, t!("copilot-explain")).clicked() {
                self.ask_copilot(false);
            }
            if ui
                .add_enabled(!busy, egui::Button::new(t!("copilot-suggest")))
                .clicked()
            {
                self.ask_copilot(true);
            }
            if busy {
                ui.spinner();
                ui.label(RichText::new(t!("copilot-busy")).small().color(FAINT));
            }
        });
        if let Some(e) = &self.ai_error {
            ui.add_space(6.0);
            ui.label(RichText::new(e).small().color(theme::DOWN));
        }
        if let Some(answer) = self.ai_panel.answer.clone() {
            ui.add_space(8.0);
            ui.separator();
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                ui.label(RichText::new(answer).color(TEXT));
            });
        }
        if let Some(proposed) = self.ai_panel.proposed.clone() {
            ui.add_space(8.0);
            ui.separator();
            ui.label(RichText::new(t!("copilot-proposed")).strong());
            if let Some(command) = &proposed.command {
                code_line(ui, command);
            }
            let (risk_text, risk_color) = match proposed.risk {
                Risk::Safe => (t!("copilot-risk-safe"), theme::LINK),
                Risk::NeedsConfirmation => (t!("copilot-risk-needs-confirmation"), theme::EXPOSED),
                Risk::Destructive => (t!("copilot-risk-destructive"), theme::DOWN),
            };
            ui.label(RichText::new(risk_text).small().color(risk_color));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::primary_button(ui, true, t!("copilot-approve-send")).clicked()
                    && self.ai_panel.approve_proposed()
                    && let Some(command) = self.ai_panel.approved_command().map(str::to_string)
                    && let Some((server, _sid, pid, _cmd)) = self.active_pane_target()
                {
                    self.run_action(&server, Action::SendCommand(pid), command);
                    self.ai_panel.proposed = None;
                }
                if ui.button(t!("copilot-dismiss")).clicked() {
                    self.ai_panel.proposed = None;
                }
            });
        }
    }

    // ---------- Diagnosis ----------

    /// Diagnose the active pane: capture it on the tokio runtime, then run
    /// the local pattern detectors (`summarize_capture`) in `spawn_blocking`,
    /// so the egui thread never blocks. When a remote provider is
    /// configured, the same step also asks it for prose
    /// (`DiagnosisService::explain`); the local summary is shown even if
    /// the provider call fails. The result comes back as a `Msg`.
    fn diagnose_active_pane(&mut self) {
        if !self.cfg.ai.enabled {
            return;
        }
        let Some((server, _sid, pid, pane_command)) = self.active_pane_target() else {
            return;
        };
        let Some(client) = self.client(&server) else {
            return;
        };
        let session = self.active_tab().map(|t| t.name.clone()).unwrap_or_default();
        let config = self.cfg.ai.clone();
        self.diagnosis_busy = true;
        self.diagnosis_error = None;
        self.diagnosis_explanation = None;
        self.spawn(async move {
            let context = PromptContext {
                server: Some(server),
                session: Some(session),
                pane_command: Some(pane_command),
            };
            match client.capture(pid, 200, false).await {
                Ok(capture) => {
                    let explain = config.provider.is_remote();
                    match tokio::task::spawn_blocking(move || {
                        let summary = summarize_capture(&context, &capture);
                        let explanation = if explain {
                            match provider_for(&config) {
                                Ok(provider) => {
                                    let svc = DiagnosisService::new(config, provider);
                                    Some(svc.explain(&context, &capture).map_err(|e| format!("{e}")))
                                }
                                Err(e) => Some(Err(format!("{e}"))),
                            }
                        } else {
                            None
                        };
                        (summary, explanation)
                    })
                    .await
                    {
                        Ok((summary, explanation)) => Msg::Diagnosed {
                            result: Ok(summary),
                            explanation,
                        },
                        Err(e) => Msg::Diagnosed {
                            result: Err(format!("{e}")),
                            explanation: None,
                        },
                    }
                }
                Err(e) => Msg::Diagnosed {
                    result: Err(format!("{e:#}")),
                    explanation: None,
                },
            }
        });
    }

    /// The diagnosis panel, rendered in the right rail next to the terminal.
    fn draw_diagnosis_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(t!("diagnosis-title"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::icon_button(ui, Icon::Close, t!("tab-close-tooltip")).clicked() {
                    self.diagnosis_open = false;
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let busy = self.diagnosis_busy;
            if theme::primary_button(ui, !busy, t!("diagnosis-run")).clicked() {
                self.diagnose_active_pane();
            }
            if busy {
                ui.spinner();
                ui.label(RichText::new(t!("diagnosis-busy")).small().color(FAINT));
            }
        });
        if let Some(e) = &self.diagnosis_error {
            ui.add_space(6.0);
            ui.label(RichText::new(e).small().color(theme::DOWN));
        }
        let Some(summary) = self.diagnosis.clone() else {
            return;
        };
        ui.add_space(8.0);
        ui.separator();
        if let (Some(server), Some(session)) = (&summary.server, &summary.session) {
            ui.label(RichText::new(format!("{server} · {session}")).small().color(MUTED));
        }
        ui.add_space(6.0);
        if summary.findings.is_empty() {
            ui.label(RichText::new(t!("diagnosis-none")).color(TEXT));
        } else {
            ui.label(RichText::new(t!("diagnosis-findings", count = summary.error_count())).strong());
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for finding in &summary.findings {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(diagnosis_kind_title(finding.kind))
                            .strong()
                            .color(theme::EXPOSED),
                    );
                    ui.label(RichText::new(&finding.line).small().monospace().color(TEXT));
                }
            });
        }
        if let Some(next) = &summary.suggested_next_step {
            ui.add_space(8.0);
            ui.separator();
            ui.label(RichText::new(t!("diagnosis-next-step")).strong());
            ui.label(RichText::new(next).small().color(TEXT));
        }
        if let Some(explanation) = &self.diagnosis_explanation {
            ui.add_space(8.0);
            ui.separator();
            ui.label(RichText::new(t!("diagnosis-explanation")).strong());
            match explanation {
                Ok(prose) => ui.label(RichText::new(prose).small().color(TEXT)),
                Err(e) => ui.label(RichText::new(e).small().color(theme::DOWN)),
            };
        }
    }

    // ---------- Watchdog ----------

    /// Default rules: common failure patterns, local pattern matching
    /// only. There is no rule editor UI: this is the fixed set the
    /// watchdog watches for.
    fn default_watchdog() -> Watchdog {
        let mut watchdog = Watchdog::new(WATCHDOG_DEDUPE_SECS);
        for (name, pattern) in [
            ("out-of-memory", "out of memory"),
            ("disk-full", "no space left on device"),
            ("connection-refused", "connection refused"),
            ("segmentation-fault", "segmentation fault"),
            ("python-traceback", "Traceback (most recent call last)"),
            ("service-failed", "Failed to start"),
            ("rust-panic", "panicked at"),
        ] {
            watchdog.add_rule(WatchRule::new(name, pattern));
        }
        watchdog
    }

    /// Observe the active pane of every open tab: capture on the tokio
    /// runtime, observe and alert in `spawn_blocking`, so the egui
    /// thread never blocks. At most one sweep runs at a time; the
    /// watchdog (with its events) travels with the task and comes back
    /// in the `Msg`. Nothing is sent to any pane.
    fn watchdog_sweep(&mut self) {
        if !self.cfg.ai.enabled || self.watchdog_busy {
            return;
        }
        let mut targets: Vec<(String, String, u32)> = Vec::new();
        for tab in &self.tabs {
            let Some(pane) = self
                .view(&tab.server)
                .and_then(|v| v.tree.iter().find(|s| s.session.id == tab.sid))
                .and_then(TreeSession::active_pane)
            else {
                continue;
            };
            if pane.dead {
                continue;
            }
            targets.push((tab.server.clone(), tab.name.clone(), pane.id));
            if targets.len() >= WATCHDOG_MAX_PANES {
                break;
            }
        }
        if targets.is_empty() {
            self.watchdog_next = Instant::now() + WATCHDOG_INTERVAL;
            return;
        }
        self.watchdog_sweep_spawn(targets);
    }
    // ---------- Semantic search ----------

    /// Opens the search dialog and (re)builds its index in the background.
    fn open_search(&mut self) {
        if !self.cfg.ai.enabled {
            return;
        }
        self.dialog = Some(Dialog::Search {
            query: String::new(),
            searched: String::new(),
            selected: 0,
            results: Vec::new(),
        });
        self.start_search_indexing();
    }

    /// Captures every pane of every online server (dead panes skipped, at
    /// most `SEARCH_MAX_PANES`) and indexes the captures in memory with
    /// the local keyword embedder. Captures run on the tokio runtime and
    /// the index builds in `spawn_blocking`, so the egui thread never
    /// blocks; the finished index comes back as a `Msg`. Snapshots are
    /// redacted at construction, no provider is called, and nothing is
    /// written to disk. A pane that cannot be captured is skipped.
    fn start_search_indexing(&mut self) {
        if !self.cfg.ai.enabled || self.search_indexing {
            return;
        }
        let mut targets: Vec<(String, String, u32, String)> = Vec::new();
        'outer: for v in &self.servers {
            if !v.online() {
                continue;
            }
            for s in &v.tree {
                for w in &s.window_list {
                    for p in &w.pane_list {
                        if p.dead {
                            continue;
                        }
                        targets.push((
                            v.server.name.clone(),
                            s.session.name.clone(),
                            p.id,
                            p.current_command.clone(),
                        ));
                        if targets.len() >= SEARCH_MAX_PANES {
                            break 'outer;
                        }
                    }
                }
            }
        }
        let clients: Vec<(String, Client)> = self
            .servers
            .iter()
            .filter(|v| v.online())
            .filter_map(|v| v.client.clone().map(|c| (v.server.name.clone(), c)))
            .collect();
        self.start_search_indexing_spawn(targets, clients);
    }

    fn watchdog_sweep_spawn(&mut self, targets: Vec<(String, String, u32)>) {
        let clients: Vec<(String, Client)> = self
            .servers
            .iter()
            .filter(|v| v.online())
            .filter_map(|v| v.client.clone().map(|c| (v.server.name.clone(), c)))
            .collect();
        let watchdog = self.watchdog.take().unwrap_or_else(Self::default_watchdog);
        self.watchdog_busy = true;
        self.watchdog_error = None;
        self.spawn(async move {
            let mut observed: Vec<(String, String, String)> = Vec::new();
            let mut failed = 0;
            for (server, session, pid) in targets {
                let Some((_, client)) = clients.iter().find(|(n, _)| *n == server) else {
                    failed += 1;
                    continue;
                };
                match client.capture(pid, WATCHDOG_CAPTURE_LINES, false).await {
                    Ok(text) => observed.push((server, session, text)),
                    Err(_) => failed += 1,
                }
            }
            let captured = observed.len();
            // `observe`/`alerts` are synchronous scans; run them off the
            // egui thread. A failed join (a panic inside) loses the
            // events, so a fresh watchdog is returned instead of none.
            let built = tokio::task::spawn_blocking(move || {
                let mut watchdog = watchdog;
                for (server, session, text) in &observed {
                    watchdog.observe(server, session, text);
                }
                let alerts = watchdog.alerts();
                (watchdog, alerts)
            })
            .await;
            match built {
                Ok((watchdog, alerts)) => Msg::WatchdogChecked {
                    watchdog,
                    alerts,
                    captured,
                    failed,
                },
                Err(_) => Msg::WatchdogChecked {
                    watchdog: Self::default_watchdog(),
                    alerts: Vec::new(),
                    captured,
                    failed,
                },
            }
        });
    }

    fn start_search_indexing_spawn(
        &mut self,
        targets: Vec<(String, String, u32, String)>,
        clients: Vec<(String, Client)>,
    ) {
        self.search_indexing = true;
        self.search_error = None;
        self.spawn(async move {
            let total = targets.len();
            let mut snapshots = Vec::new();
            for (server, session, pid, command) in targets {
                let Some((_, client)) = clients.iter().find(|(n, _)| *n == server) else {
                    continue;
                };
                if let Ok(text) = client.capture(pid, SEARCH_CAPTURE_LINES, false).await {
                    snapshots.push(SessionSnapshot::new(server, session, pid, command, text));
                }
            }
            if snapshots.is_empty() && total > 0 {
                return Msg::SearchIndexed {
                    result: Err(format!("could not capture any of {total} panes")),
                };
            }
            let built = tokio::task::spawn_blocking(move || {
                let mut index = SearchIndex::with_keyword_embedder();
                for snap in snapshots {
                    index.index_snapshot(snap);
                }
                index
            })
            .await;
            Msg::SearchIndexed {
                result: built.map_err(|e| format!("{e}")),
            }
        });
    }

    /// Session and window of a pane, for jumping to a search result.
    fn pane_location(&self, server: &str, pid: u32) -> Option<(u32, u32)> {
        let v = self.view(server)?;
        for s in &v.tree {
            for w in &s.window_list {
                if w.pane_list.iter().any(|p| p.id == pid) {
                    return Some((s.session.id, w.window.id));
                }
            }
        }
        None
    }

    // ---------- Natural-language commands ----------

    /// What the command bar parsed from the user's words, ready to show
    /// and, only after explicit confirmation, to run. Parsing is local
    /// and deterministic (`parse_intent`); no provider call is made.
    fn nl_plan(&self, input: &str) -> NlPlan {
        let (actions, approval) = intent_to_actions(&parse_intent(input));
        if actions.is_empty() {
            return NlPlan {
                actions,
                lines: Vec::new(),
                risk: approval.risk,
                can_run: false,
                problem: None,
            };
        }
        let mut problem = None;
        let mut can_run = true;
        // the server must be one of the configured ones
        if let Some(server) = &approval.server
            && self.view(server).is_none()
        {
            problem = Some(t!("nl-server-unknown", server = server));
            can_run = false;
        }
        // kill/rename/open resolve the session by name: it must exist
        if can_run {
            for action in &actions {
                let (server, session) = match action {
                    ApiAction::KillSession { server, session }
                    | ApiAction::RenameSession { server, session, .. }
                    | ApiAction::OpenSession { server, session } => (server, session),
                    _ => continue,
                };
                if self.session_id(server, session).is_none() {
                    problem = Some(t!("nl-session-not-found", session = session, server = server));
                    can_run = false;
                    break;
                }
            }
        }
        let lines = actions.iter().map(nl_action_line).collect();
        NlPlan {
            actions,
            lines,
            risk: approval.risk,
            can_run,
            problem,
        }
    }

    /// Session id for a name on a server, from the last fetched tree.
    fn session_id(&self, server: &str, session: &str) -> Option<u32> {
        self.view(server)?
            .tree
            .iter()
            .find(|s| s.session.name == session)
            .map(|s| s.session.id)
    }

    /// Run the confirmed plan through the existing action paths: the
    /// client calls behind `run_action`, plus opening a tab and
    /// refreshing the tree. Nothing here runs without confirmation.
    fn run_nl_actions(&mut self, actions: Vec<ApiAction>) {
        for action in actions {
            match action {
                ApiAction::CreateSession { server, body } => {
                    let Some(c) = self.client(&server) else { continue };
                    let srv = server.clone();
                    self.spawn(async move {
                        let r: Result<(String, Option<u32>)> = async {
                            let id = c.new_session(&body).await?;
                            Ok((t!("action-session-created", name = &body.name), Some(id)))
                        }
                        .await;
                        match r {
                            Ok((m, open)) => Msg::Done {
                                server: srv,
                                result: Ok(m),
                                open,
                            },
                            Err(e) => Msg::Done {
                                server: srv,
                                result: Err(errors::explain(&e)),
                                open: None,
                            },
                        }
                    });
                }
                ApiAction::ListSessions { server } => {
                    // the tree refresh is the listing: the sidebar shows it
                    self.refresh(&server);
                    self.ok(t!("nl-listed", server = &server));
                }
                ApiAction::RenameSession { server, session, body } => {
                    let Some(sid) = self.session_id(&server, &session) else {
                        self.fail(t!("nl-session-not-found", session = &session, server = &server), None);
                        continue;
                    };
                    let Some(c) = self.client(&server) else { continue };
                    let name = body.name.clone();
                    self.quick(&server, async move {
                        c.rename_session(sid, &name).await?;
                        Ok(t!("action-session-renamed"))
                    });
                }
                ApiAction::KillSession { server, session } => {
                    let Some(sid) = self.session_id(&server, &session) else {
                        self.fail(t!("nl-session-not-found", session = &session, server = &server), None);
                        continue;
                    };
                    let Some(c) = self.client(&server) else { continue };
                    self.quick(&server, async move {
                        c.kill_session(sid).await?;
                        Ok(t!("action-session-killed"))
                    });
                }
                ApiAction::OpenSession { server, session } => {
                    let Some(sid) = self.session_id(&server, &session) else {
                        self.fail(t!("nl-session-not-found", session = &session, server = &server), None);
                        continue;
                    };
                    self.open(&server, sid, None, None);
                }
                ApiAction::SendKeys { pane_id, keys } => {
                    // not produced by `intent_to_actions` today; run it
                    // through the same client call as SendCommand if it is
                    let Some((server, _, _pid, _)) = self.active_pane_target().filter(|(_, _, p, _)| *p == pane_id)
                    else {
                        continue;
                    };
                    let Some(c) = self.client(&server) else { continue };
                    self.quick(&server, async move {
                        c.send_keys(pane_id, &keys).await?;
                        Ok(t!("action-command-sent"))
                    });
                }
            }
        }
    }

    fn quick(&mut self, server: &str, f: impl Future<Output = Result<String>> + Send + 'static) {
        let server = server.to_string();
        self.spawn(async move {
            Msg::Done {
                server,
                result: f.await.map_err(|e| errors::explain(&e)),
                open: None,
            }
        });
    }

    fn split(&mut self, server: &str, pid: u32, horizontal: bool) {
        let Some(c) = self.client(server) else { return };
        self.quick(server, async move {
            c.split(
                pid,
                &Split {
                    horizontal,
                    ..Default::default()
                },
            )
            .await?;
            Ok(t!("action-pane-split"))
        });
    }

    fn zoom(&mut self, server: &str, pid: u32) {
        let Some(c) = self.client(server) else { return };
        self.quick(server, async move {
            c.zoom_pane(pid).await?;
            Ok(t!("action-zoom-toggled"))
        });
    }

    fn remove_server(&mut self, name: &str) {
        if self.config_error.is_some() || self.cfg.remove(name).is_err() {
            return;
        }
        if !self.save_config() {
            return;
        }
        self.servers.retain(|v| v.server.name != name);
        let ids: Vec<u64> = self.tabs.iter().filter(|t| t.server == name).map(|t| t.id).collect();
        for id in ids {
            self.close_tab(id);
        }
        self.ok(t!("server-removed", name = name));
    }

    fn set_default(&mut self, name: &str) {
        if self.cfg.set_default(name).is_ok() && self.save_config() {
            self.ok(t!("server-now-default", name = name));
        }
    }

    fn ask_new_session(&mut self, server: &str) {
        let suggested = self.next_session_name(server);
        self.ask(
            server,
            t!("prompt-new-session", server = server),
            t!("field-session-name", name = &suggested),
            t!("button-create-session"),
            "",
            Action::NewSession,
        );
    }

    /// The name tmux would give: the smallest number that is not yet a session name.
    fn next_session_name(&self, server: &str) -> String {
        let taken: HashSet<String> = self
            .view(server)
            .map(|v| v.tree.iter().map(|s| s.session.name.clone()).collect())
            .unwrap_or_default();
        (0..).map(|n: u32| n.to_string()).find(|n| !taken.contains(n)).unwrap()
    }

    fn ask(&mut self, server: &str, title: String, label: String, button: String, value: &str, action: Action) {
        self.dialog = Some(Dialog::Input {
            server: server.into(),
            title,
            label,
            button,
            value: value.into(),
            action,
            focus: true,
            error: None,
        });
    }

    fn confirm(&mut self, server: &str, title: String, body: String, button: String, action: Action) {
        self.dialog = Some(Dialog::Confirm {
            server: server.into(),
            title,
            body,
            button,
            action,
        });
    }

    fn edit_server(&mut self, name: &str) {
        if let Some(v) = self.view(name) {
            self.dialog = Some(Dialog::Server {
                editing: Some(name.into()),
                form: v.server.clone(),
                busy: false,
                error: None,
                reveal: false,
                focus: true,
                ack_http: is_exposed(&v.server.url),
                orig_url: v.server.url.clone(),
            });
        }
    }

    // ---------- Server dialog ----------

    fn normalized_form(form: &Server) -> Server {
        let mut s = form.clone();
        s.url = s.url.trim().trim_end_matches('/').to_string();
        s.token = s.token.trim().to_string();
        for f in [&mut s.cf_access_client_id, &mut s.cf_access_client_secret] {
            *f = f.take().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        }
        if s.name.trim().is_empty() {
            s.name = config::name_from_url(&s.url);
        }
        s
    }

    fn test_server(&mut self) {
        let Some(Dialog::Server { form, busy, error, .. }) = &mut self.dialog else {
            return;
        };
        let mut s = Self::normalized_form(form);
        *busy = true;
        *error = None;
        self.spawn(async move {
            let result = async {
                s.name = config::validate_name(&s.name)?;
                if s.cf_access_client_id.is_some() != s.cf_access_client_secret.is_some() {
                    anyhow::bail!(t!("cf-access-incomplete"));
                }
                s.client()?.info().await?;
                Ok(s)
            }
            .await
            .map_err(|e: anyhow::Error| errors::explain(&e));
            Msg::Tested { result }
        });
    }

    fn on_tested(&mut self, result: Result<Server, Explained>) {
        let Some(Dialog::Server { busy, error, .. }) = &mut self.dialog else {
            return;
        };
        *busy = false;
        match result {
            Ok(s) => self.save_server(s),
            Err(e) => *error = Some(e),
        }
    }

    /// Saves the dialog's server (tested, or down by the user's choice).
    fn save_server(&mut self, server: Server) {
        let locked = self.config_error.is_some();
        let Some(Dialog::Server { editing, error, .. }) = &mut self.dialog else {
            return;
        };
        let editing = editing.clone();
        let server = match config::validate_name(&server.name) {
            Ok(name) => Server { name, ..server },
            Err(e) => {
                *error = Some(errors::explain(&e));
                return;
            }
        };
        let clash = self.cfg.find(&server.name).is_some() && editing.as_deref() != Some(server.name.as_str());
        if clash {
            *error = Some(errors::explain(&anyhow::anyhow!(t!(
                "server-name-taken",
                name = &server.name
            ))));
            return;
        }
        if locked {
            *error = Some(errors::explain(&anyhow::anyhow!(t!("config-locked"))));
            return;
        }
        if let Some(old) = &editing {
            if old != &server.name {
                let _ = self.cfg.rename(old, &server.name);
                for t in self.tabs.iter_mut().filter(|t| &t.server == old) {
                    t.server = server.name.clone();
                }
            }
            self.servers
                .retain(|v| &v.server.name != old && v.server.name != server.name);
        }
        let name = server.name.clone();
        self.cfg.upsert(server.clone());
        if !self.save_config() {
            return;
        }
        self.add_view(server);
        self.dialog = None;
        self.ok(if editing.is_some() {
            t!("server-updated", name = &name)
        } else {
            t!("server-added", name = &name)
        });
    }

    // ---------- Shortcuts ----------

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        let cs = Modifiers::COMMAND | Modifiers::SHIFT;
        let hit = |k: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Key::P, cs) {
            self.dialog = Some(Dialog::Palette {
                query: String::new(),
                selected: 0,
            });
        }
        if hit(Key::F, cs) && self.cfg.ai.enabled {
            self.open_search();
        }
        // natural-language command bar: only with AI enabled, and only
        // the local parser runs (nothing executes without confirmation)
        if hit(Key::L, cs) && self.cfg.ai.enabled {
            self.dialog = Some(Dialog::NlCommand {
                input: String::new(),
                focus: true,
            });
        }
        if hit(Key::T, cs)
            && let Some(s) = self.current_server()
        {
            self.ask_new_session(&s);
        }
        if hit(Key::W, cs)
            && let Some(id) = self.active
        {
            self.close_tab(id);
        }
        if hit(Key::PageDown, Modifiers::CTRL) {
            self.cycle_tab(1);
        }
        if hit(Key::PageUp, Modifiers::CTRL) {
            self.cycle_tab(-1);
        }
        if hit(Key::Plus, cs) || hit(Key::Equals, cs) {
            self.set_font(self.font.size + 1.0);
        }
        if hit(Key::Minus, cs) {
            self.set_font(self.font.size - 1.0);
        }
        if hit(Key::Num0, cs) {
            self.set_font(FONT_DEFAULT);
        }
        if hit(Key::F1, Modifiers::NONE) {
            self.help_open = !self.help_open;
        }
        if hit(Key::E, cs) {
            self.focus_rail = true;
        }
        // actions on the current tab's active pane
        if let Some((server, sid, pid, cmd)) = self.active_pane_target() {
            if hit(Key::D, cs) {
                self.split(&server, pid, true);
            }
            if hit(Key::S, cs) {
                self.split(&server, pid, false);
            }
            if hit(Key::Z, cs) {
                self.zoom(&server, pid);
            }
            if hit(Key::N, cs) {
                self.ask(
                    &server,
                    t!("prompt-new-window"),
                    t!("field-name-optional"),
                    t!("button-create-window"),
                    "",
                    Action::NewWindow(sid),
                );
            }
            if hit(Key::R, cs) {
                let name = self.active_tab().map(|t| t.name.clone()).unwrap_or_default();
                self.ask(
                    &server,
                    t!("prompt-rename-session"),
                    t!("field-name"),
                    t!("button-rename"),
                    &name,
                    Action::RenameSession(sid),
                );
            }
            if hit(Key::K, cs) {
                self.ask(
                    &server,
                    t!("prompt-send-command", command = &cmd),
                    t!("field-command"),
                    t!("button-send"),
                    "",
                    Action::SendCommand(pid),
                );
            }
        }
    }

    /// Server, session and active pane of the current tab (target of the pane shortcuts).
    fn active_pane_target(&self) -> Option<(String, u32, u32, String)> {
        let tab = self.active_tab()?;
        let s = self.view(&tab.server)?.tree.iter().find(|s| s.session.id == tab.sid)?;
        let p = s.active_pane()?;
        Some((tab.server.clone(), tab.sid, p.id, p.current_command.clone()))
    }

    // ---------- Sidebar rail ----------

    fn draw_sidebar(&mut self, ui: &mut egui::Ui) {
        if self.dialog.is_some() || self.help_open {
            ui.disable();
        }
        let mut todo: Todo = Vec::new();
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("sidebar-title")).strong().color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let add = theme::icon_button(ui, Icon::Plus, t!("server-add-tooltip"));
                if add.clicked() {
                    todo.push(Box::new(|a| a.dialog = Some(new_server_dialog())));
                }
            });
        });
        if self.servers.len() >= FILTER_FROM {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text(t!("sidebar-filter"))
                    .desired_width(f32::INFINITY),
            );
        }
        ui.add_space(4.0);

        let active = self.active_tab().map(|t| (t.server.clone(), t.sid));
        let open_tabs: HashSet<(String, u32)> = self.tabs.iter().map(|t| (t.server.clone(), t.sid)).collect();
        let filter = self.filter.trim().to_lowercase();

        ui.ctx()
            .data_mut(|d| d.insert_temp(rail_ids_key(), Vec::<egui::Id>::new()));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if self.servers.is_empty() && self.config_error.is_none() {
                ui.label(RichText::new(t!("sidebar-empty")).color(MUTED));
            }
            for v in &self.servers {
                let name_matches = filter.is_empty() || v.server.name.to_lowercase().contains(&filter);
                let sessions: Vec<&TreeSession> = v
                    .tree
                    .iter()
                    .filter(|s| name_matches || s.session.name.to_lowercase().contains(&filter))
                    .collect();
                if !name_matches && sessions.is_empty() {
                    continue;
                }
                self.server_row(ui, v, &sessions, &active, &open_tabs, &mut todo);
                ui.add_space(6.0);
            }
        });
        // Ctrl+Shift+E: focus goes to the rail's first row; ↑↓ move, Enter opens
        if std::mem::take(&mut self.focus_rail) {
            let first = ui
                .ctx()
                .data(|d| d.get_temp::<Vec<egui::Id>>(rail_ids_key()))
                .and_then(|v| v.first().copied());
            if let Some(id) = first {
                ui.ctx().memory_mut(|m| m.request_focus(id));
            }
        }
        for f in todo {
            f(self);
        }
    }

    /// Seconds until the server's next attempt: a single clock, the nearest
    /// between the server's and those of its reconnecting tabs.
    fn server_retry_in(&self, v: &ServerView) -> u64 {
        let now = Instant::now();
        self.tabs
            .iter()
            .filter(|t| t.server == v.server.name)
            .filter_map(|t| match t.state {
                TabState::Reconnecting { at, .. } => Some(at.saturating_duration_since(now).as_secs() + 1),
                _ => None,
            })
            .fold(v.retry_in(), u64::min)
    }

    fn server_row(
        &self,
        ui: &mut egui::Ui,
        v: &ServerView,
        sessions: &[&TreeSession],
        active: &Option<(String, u32)>,
        open_tabs: &HashSet<(String, u32)>,
        todo: &mut Todo,
    ) {
        let name = v.server.name.clone();
        // with a reconnecting tab, the server shows the same state as the tab
        let reconnecting = !v.online()
            && self
                .tabs
                .iter()
                .any(|t| t.server == name && matches!(t.state, TabState::Reconnecting { .. }));
        let link = if reconnecting { Link::Reconnecting } else { v.link() };
        let id = ui.make_persistent_id(("srv", &name));
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
        let is_default = self.cfg.default.as_deref() == Some(name.as_str());
        let collapsed_count = (!state.is_open() && v.online()).then_some(v.tree.len());
        let has_tabs = !self.tabs.is_empty();
        let (toggle, _, _) = state
            .show_header(ui, |ui| {
                theme::glyph_slot(ui, link).on_hover_text(link_text(link));
                let label = if v.online() {
                    RichText::new(&name).strong().color(TEXT)
                } else {
                    RichText::new(&name).color(MUTED)
                };
                let r = ui
                    .add(egui::Label::new(label).truncate().sense(egui::Sense::click()))
                    .on_hover_text(server_tooltip(v));
                rail_item(ui, &r);
                r.context_menu(|ui| self.server_menu(ui, &name, v.online(), todo));
                if is_default {
                    ui.label(RichText::new(t!("server-default-mark")).small().color(FAINT))
                        .on_hover_text(t!("default-tooltip"));
                }
                if let Some(n) = collapsed_count {
                    ui.label(RichText::new(n.to_string()).small().color(FAINT));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let more = theme::icon_button(ui, Icon::More, t!("menu-more"));
                    egui::Popup::menu(&more).show(|ui| self.server_menu(ui, &name, v.online(), todo));
                    if v.online() {
                        let n = name.clone();
                        if theme::icon_button(ui, Icon::Plus, t!("button-new-session-tooltip", server = &name))
                            .clicked()
                        {
                            todo.push(Box::new(move |a| a.ask_new_session(&n)));
                        }
                    }
                });
            })
            .body(|ui| {
                match &v.conn {
                    Conn::Offline(e) if reconnecting => {
                        // only the countdown line; the cause is in the tab's banner and the tooltip
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t!("server-reconnecting-retry", secs = self.server_retry_in(v)))
                                    .small()
                                    .color(MUTED),
                            )
                            .on_hover_text(&e.summary);
                            let n = name.clone();
                            if theme::icon_button(ui, Icon::Retry, t!("server-retry")).clicked() {
                                todo.push(Box::new(move |a| a.connect(&n)));
                            }
                        });
                    }
                    Conn::Offline(e) => {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t!("server-down-retry", secs = self.server_retry_in(v)))
                                    .small()
                                    .color(MUTED),
                            );
                            let n = name.clone();
                            if theme::icon_button(ui, Icon::Retry, t!("server-retry")).clicked() {
                                todo.push(Box::new(move |a| a.connect(&n)));
                            }
                        });
                        // the likely cause, in full; the technical message only on a click
                        let key = ui.scope_id().with("err-detail");
                        let shown = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
                        let r = ui
                            .add(
                                egui::Label::new(RichText::new(&e.summary).small().color(FAINT))
                                    .wrap()
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(t!("error-detail-toggle"));
                        if r.clicked() {
                            ui.data_mut(|d| d.insert_temp(key, !shown));
                        }
                        if shown && e.detail != e.summary {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(t!("error-technical", detail = &e.detail))
                                        .small()
                                        .color(FAINT),
                                )
                                .wrap(),
                            );
                        }
                        if needs_edit(e) {
                            let n = name.clone();
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(t!("menu-edit")).small())
                                        .min_size(egui::vec2(0.0, 24.0)),
                                )
                                .clicked()
                            {
                                todo.push(Box::new(move |a| a.edit_server(&n)));
                            }
                        }
                    }
                    Conn::Connecting => {
                        ui.label(RichText::new(t!("server-connecting")).small().color(MUTED));
                    }
                    Conn::Online if v.tree.is_empty() && !v.loading => {
                        ui.label(RichText::new(t!("server-no-sessions")).small().color(MUTED));
                    }
                    Conn::Online => {}
                }
                if !sessions.is_empty() && !matches!(v.conn, Conn::Connecting) {
                    // down: the last known tree, dimmed
                    if !v.online() {
                        ui.set_opacity(0.55);
                    }
                    for s in sessions {
                        let key = (name.clone(), s.session.id);
                        self.session_row(
                            ui,
                            &name,
                            s,
                            active.as_ref() == Some(&key),
                            open_tabs.contains(&key),
                            v.online(),
                            todo,
                        );
                    }
                }
            });
        if toggle.clicked() && has_tabs {
            todo.push(Box::new(|a| a.focus_terminal = true));
        }
    }

    fn server_menu(&self, ui: &mut egui::Ui, name: &str, online: bool, todo: &mut Todo) {
        if online {
            let n = name.to_string();
            if ui.button(t!("menu-new-session")).clicked() {
                todo.push(Box::new(move |a| a.ask_new_session(&n)));
            }
        }
        let n = name.to_string();
        if ui.button(t!("menu-refresh")).clicked() {
            todo.push(Box::new(move |a| a.connect(&n)));
        }
        let n = name.to_string();
        if ui.button(t!("menu-edit")).clicked() {
            todo.push(Box::new(move |a| a.edit_server(&n)));
        }
        if self.cfg.default.as_deref() != Some(name) {
            let n = name.to_string();
            if ui
                .button(t!("menu-make-default"))
                .on_hover_text(t!("default-tooltip"))
                .clicked()
            {
                todo.push(Box::new(move |a| a.set_default(&n)));
            }
        }
        ui.separator();
        let n = name.to_string();
        if ui.button(RichText::new(t!("menu-remove")).color(theme::DOWN)).clicked() {
            todo.push(Box::new(move |a| {
                a.confirm(
                    &n,
                    t!("confirm-remove-server-title"),
                    t!("confirm-remove-server", name = &n),
                    t!("button-remove-server"),
                    Action::RemoveServer,
                )
            }));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn session_row(
        &self,
        ui: &mut egui::Ui,
        server: &str,
        s: &TreeSession,
        active: bool,
        open: bool,
        online: bool,
        todo: &mut Todo,
    ) {
        let sid = s.session.id;
        let id = ui.make_persistent_id(("sess", server, sid));
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
        let panes: usize = s.window_list.iter().map(|w| w.pane_list.len()).sum();
        let mut tip = t!("session-tooltip", windows = s.session.windows, panes = panes);
        if !online {
            tip = format!("{tip}\n{}", t!("session-offline-tooltip"));
        }
        let has_tabs = !self.tabs.is_empty();
        let (toggle, _, _) = state
            .show_header(ui, |ui| {
                let label = if open {
                    RichText::new(&s.session.name).strong().color(TEXT)
                } else {
                    RichText::new(&s.session.name).color(MUTED)
                };
                let r = ui.selectable_label(active, label).on_hover_text(&tip);
                rail_item(ui, &r);
                let srv = server.to_string();
                if r.clicked() {
                    todo.push(Box::new(move |a| a.open(&srv, sid, None, None)));
                }
                r.context_menu(|ui| self.session_menu(ui, server, s, todo));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let more = theme::icon_button(ui, Icon::More, t!("menu-more"));
                    egui::Popup::menu(&more).show(|ui| self.session_menu(ui, server, s, todo));
                    if open {
                        ui.label(RichText::new(t!("session-open-mark")).small().color(FAINT));
                    }
                });
            })
            .body(|ui| {
                for w in &s.window_list {
                    let wid = w.window.id;
                    let active_pane = w.active_pane().map(|p| (p.id, p.current_command.clone()));
                    ui.horizontal(|ui| {
                        let label = format!("{} · {}", w.window.index, w.window.name);
                        // the active-window highlight only makes sense in the active tab's session
                        let text = RichText::new(label).color(if w.window.active && active { TEXT } else { MUTED });
                        let tip = w.pane_list.first().map(|p| p.current_path.clone()).unwrap_or_default();
                        let r = ui.selectable_label(false, text).on_hover_text(tip);
                        rail_item(ui, &r);
                        let srv = server.to_string();
                        if r.clicked() {
                            todo.push(Box::new(move |a| a.open(&srv, sid, Some(wid), None)));
                        }
                        r.context_menu(|ui| {
                            self.window_menu(ui, server, sid, wid, &w.window.name, active_pane.clone(), todo)
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let more = theme::icon_button(ui, Icon::More, t!("menu-more"));
                            egui::Popup::menu(&more).show(|ui| {
                                self.window_menu(ui, server, sid, wid, &w.window.name, active_pane.clone(), todo)
                            });
                        });
                    });
                    if w.pane_list.len() > 1 {
                        for p in &w.pane_list {
                            let pid = p.id;
                            ui.indent(("pane", pid), |ui| {
                                ui.horizontal(|ui| {
                                    let label = t!("pane-label", index = p.index + 1, command = &p.current_command);
                                    let text = RichText::new(label).small().color(if p.active && active {
                                        TEXT
                                    } else {
                                        FAINT
                                    });
                                    let r = ui
                                        .selectable_label(false, text)
                                        .on_hover_text(format!("{}  ·  {}×{}", p.current_path, p.width, p.height));
                                    rail_item(ui, &r);
                                    let srv = server.to_string();
                                    if r.clicked() {
                                        todo.push(Box::new(move |a| a.open(&srv, sid, Some(wid), Some(pid))));
                                    }
                                    r.context_menu(|ui| self.pane_menu(ui, server, sid, pid, &p.current_command, todo));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let more = theme::icon_button(ui, Icon::More, t!("menu-more"));
                                        egui::Popup::menu(&more)
                                            .show(|ui| self.pane_menu(ui, server, sid, pid, &p.current_command, todo));
                                    });
                                });
                            });
                        }
                    }
                }
            });
        if toggle.clicked() && has_tabs {
            todo.push(Box::new(|a| a.focus_terminal = true));
        }
    }

    fn session_menu(&self, ui: &mut egui::Ui, server: &str, s: &TreeSession, todo: &mut Todo) {
        let hints = self
            .active_tab()
            .is_some_and(|t| t.server == server && t.sid == s.session.id);
        let sid = s.session.id;
        let name = s.session.name.clone();
        let srv = server.to_string();
        let has_tab = self.tabs.iter().any(|t| t.server == server && t.sid == sid);
        if ui
            .button(if has_tab { t!("menu-go-tab") } else { t!("menu-open") })
            .clicked()
        {
            todo.push(Box::new(move |a| a.open(&srv, sid, None, None)));
        }
        let srv = server.to_string();
        if ui
            .add(egui::Button::new(t!("menu-new-window")).shortcut_text(hint(hints, "N")))
            .clicked()
        {
            todo.push(Box::new(move |a| {
                a.ask(
                    &srv,
                    t!("prompt-new-window"),
                    t!("field-name-optional"),
                    t!("button-create-window"),
                    "",
                    Action::NewWindow(sid),
                )
            }));
        }
        if let Some(p) = s.active_pane() {
            let (pid, cmd) = (p.id, p.current_command.clone());
            ui.menu_button(t!("menu-active-pane", command = &cmd), |ui| {
                self.pane_actions(ui, server, pid, &cmd, todo)
            });
        }
        let (srv, n) = (server.to_string(), name.clone());
        if ui
            .add(egui::Button::new(t!("menu-rename")).shortcut_text(hint(hints, "R")))
            .clicked()
        {
            todo.push(Box::new(move |a| {
                a.ask(
                    &srv,
                    t!("prompt-rename-session"),
                    t!("field-name"),
                    t!("button-rename"),
                    &n,
                    Action::RenameSession(sid),
                )
            }));
        }
        ui.separator();
        let panes: usize = s.window_list.iter().map(|w| w.pane_list.len()).sum();
        let commands = session_commands(s);
        let (srv, n) = (server.to_string(), name);
        if ui
            .button(RichText::new(t!("menu-kill-session")).color(theme::DOWN))
            .clicked()
        {
            todo.push(Box::new(move |a| {
                a.confirm(
                    &srv,
                    t!("confirm-kill-session-title"),
                    t!(
                        "confirm-kill-session",
                        name = &n,
                        server = &srv,
                        panes = panes,
                        commands = &commands
                    ),
                    t!("button-kill-session"),
                    Action::KillSession(sid),
                )
            }));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn window_menu(
        &self,
        ui: &mut egui::Ui,
        server: &str,
        sid: u32,
        wid: u32,
        name: &str,
        active_pane: Option<(u32, String)>,
        todo: &mut Todo,
    ) {
        let srv = server.to_string();
        if ui.button(t!("menu-open")).clicked() {
            todo.push(Box::new(move |a| a.open(&srv, sid, Some(wid), None)));
        }
        if let Some((pid, cmd)) = active_pane {
            ui.menu_button(t!("menu-active-pane", command = &cmd), |ui| {
                self.pane_actions(ui, server, pid, &cmd, todo)
            });
        }
        let (srv, n) = (server.to_string(), name.to_string());
        if ui.button(t!("menu-rename")).clicked() {
            todo.push(Box::new(move |a| {
                a.ask(
                    &srv,
                    t!("prompt-rename-window"),
                    t!("field-name"),
                    t!("button-rename"),
                    &n,
                    Action::RenameWindow(wid),
                )
            }));
        }
        ui.separator();
        let (srv, n) = (server.to_string(), name.to_string());
        if ui
            .button(RichText::new(t!("menu-close-window")).color(theme::DOWN))
            .clicked()
        {
            todo.push(Box::new(move |a| {
                a.confirm(
                    &srv,
                    t!("confirm-close-window-title"),
                    t!("confirm-close-window", name = &n, server = &srv),
                    t!("button-close-window"),
                    Action::KillWindow(wid),
                )
            }));
        }
    }

    fn pane_menu(&self, ui: &mut egui::Ui, server: &str, sid: u32, pid: u32, cmd: &str, todo: &mut Todo) {
        let srv = server.to_string();
        if ui.button(t!("menu-open")).clicked() {
            todo.push(Box::new(move |a| a.open(&srv, sid, None, Some(pid))));
        }
        self.pane_actions(ui, server, pid, cmd, todo);
        ui.separator();
        let (srv, c) = (server.to_string(), cmd.to_string());
        if ui
            .button(RichText::new(t!("menu-close-pane")).color(theme::DOWN))
            .clicked()
        {
            todo.push(Box::new(move |a| {
                a.confirm(
                    &srv,
                    t!("confirm-close-pane-title"),
                    t!("confirm-close-pane", command = &c, server = &srv),
                    t!("button-close-pane"),
                    Action::KillPane(pid),
                )
            }));
        }
    }

    /// Actions on a pane (itself or the window's/session's active one), with the
    /// shortcuts that act on the current tab's active pane.
    fn pane_actions(&self, ui: &mut egui::Ui, server: &str, pid: u32, cmd: &str, todo: &mut Todo) {
        let hints = self.active_pane_target().is_some_and(|t| t.2 == pid);
        let srv = server.to_string();
        if ui
            .add(egui::Button::new(t!("menu-split-vertical")).shortcut_text(hint(hints, "S")))
            .clicked()
        {
            todo.push(Box::new(move |a| a.split(&srv, pid, false)));
        }
        let srv = server.to_string();
        if ui
            .add(egui::Button::new(t!("menu-split-horizontal")).shortcut_text(hint(hints, "D")))
            .clicked()
        {
            todo.push(Box::new(move |a| a.split(&srv, pid, true)));
        }
        let srv = server.to_string();
        if ui
            .add(egui::Button::new(t!("menu-zoom")).shortcut_text(hint(hints, "Z")))
            .clicked()
        {
            todo.push(Box::new(move |a| a.zoom(&srv, pid)));
        }
        let (srv, c) = (server.to_string(), cmd.to_string());
        if ui
            .add(egui::Button::new(t!("menu-send-command")).shortcut_text(hint(hints, "K")))
            .clicked()
        {
            todo.push(Box::new(move |a| {
                a.ask(
                    &srv,
                    t!("prompt-send-command", command = &c),
                    t!("field-command"),
                    t!("button-send"),
                    "",
                    Action::SendCommand(pid),
                )
            }));
        }
    }

    // ---------- Central area ----------

    fn draw_tabs(&mut self, ui: &mut egui::Ui) {
        let mut activate = None;
        let mut close = None;
        let time = ui.input(|i| i.time);
        egui::ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                for t in &self.tabs {
                    let link = self.tab_link(t);
                    let sel = self.active == Some(t.id);
                    let label = if self.servers.len() > 1 {
                        format!("{} · {}", t.server, t.name)
                    } else {
                        t.name.clone()
                    };
                    // active tab: fill and outline (the outline gives 3:1 against the strip and its own fill)
                    let stroke = if sel {
                        egui::Stroke::new(1.0, theme::MUTED)
                    } else {
                        egui::Stroke::NONE
                    };
                    egui::Frame::new()
                        .fill(if sel { theme::SELECTED } else { theme::FIELD })
                        .stroke(stroke)
                        .corner_radius(egui::CornerRadius::same(5))
                        .inner_margin(egui::Margin::symmetric(8, 0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 26.0), egui::Sense::hover());
                                theme::link_glyph(ui.painter(), r, link, time);
                                let text = RichText::new(label).color(if sel { TEXT } else { MUTED });
                                let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                                if r.clicked() {
                                    activate = Some(t.id);
                                }
                                if r.middle_clicked() {
                                    close = Some(t.id);
                                }
                                r.on_hover_text(link_text(link));
                                if theme::icon_button(ui, Icon::Close, t!("tab-close-tooltip")).clicked() {
                                    close = Some(t.id);
                                }
                            })
                        });
                }
                // no HTTPS: the label goes with the terminal's open edge
                if let Some(t) = self.active_tab()
                    && self.tab_link(t) == Link::Exposed
                {
                    ui.add_space(8.0);
                    ui.label(RichText::new(t!("link-exposed")).small().color(theme::EXPOSED));
                }
            });
        });
        if let Some(id) = activate {
            self.active = Some(id);
            self.focus_terminal = true;
        }
        if let Some(id) = close {
            self.close_tab(id);
        }
    }

    fn tab_link(&self, t: &Tab) -> Link {
        match t.state {
            TabState::Connecting => Link::Connecting,
            TabState::Reconnecting { .. } => Link::Reconnecting,
            TabState::Live => match self.view(&t.server) {
                Some(v) if v.secure => Link::Secure,
                Some(_) => Link::Exposed,
                None => Link::Down,
            },
        }
    }

    fn draw_central(&mut self, ui: &mut egui::Ui) {
        if let Some(e) = self.config_error.clone() {
            return self.draw_config_error(ui, &e);
        }
        if self.servers.is_empty() {
            return self.draw_welcome(ui);
        }
        if self.tabs.is_empty() {
            return self.draw_open_list(ui);
        }
        self.draw_tabs(ui);
        ui.add_space(4.0);

        let Some(i) = self.tabs.iter().position(|t| Some(t.id) == self.active) else {
            return;
        };

        // drop banner: pinned to the top of the terminal, over the dimmed
        // frame, moving nothing (the last lines stay visible)
        let tab = &self.tabs[i];
        let tab_id = tab.id;
        let banner = match &tab.state {
            TabState::Live => None,
            TabState::Connecting => Some((t!("tab-connecting", server = &tab.server, session = &tab.name), None)),
            TabState::Reconnecting { at, reason, .. } => {
                let secs = at.saturating_duration_since(Instant::now()).as_secs() + 1;
                let line = if tab.pending.is_some() {
                    t!("tab-reconnecting-now")
                } else {
                    t!("tab-reconnecting-in", secs = secs)
                };
                Some((format!("{} {line}", t!("tab-lost")), Some(reason.clone())))
            }
        };

        // the focus request holds until the terminal gets it (even while connecting)
        let focus = self.focus_terminal && self.dialog.is_none() && !self.help_open;
        let font = self.font.clone();
        let link = self.tab_link(&self.tabs[i]);
        let term_rect = ui.available_rect_before_wrap();
        let tab = &mut self.tabs[i];
        let interactive = matches!(tab.state, TabState::Live);
        let out = term::show(ui, &mut tab.live, &mut tab.sel, &font, focus, link, interactive);
        self.terminal_focused = out.focused;
        if out.focused {
            self.focus_terminal = false;
        }
        let (server, sid) = (tab.server.clone(), tab.sid);
        if out.copied {
            self.ok(t!("copied"));
        }
        if out.scroll != 0 {
            self.scroll(&server, sid, out.scroll);
        }

        let mut retry = false;
        if let Some((text, reason)) = banner {
            egui::Area::new(egui::Id::unique(("banner", tab_id)))
                .fixed_pos(term_rect.left_top() + egui::vec2(10.0, 10.0))
                .order(egui::Order::Foreground)
                .interactable(true)
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(theme::SURFACE)
                        .stroke(egui::Stroke::new(1.0, theme::EDGE))
                        .corner_radius(egui::CornerRadius::same(5))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .shadow(ui.visuals().popup_shadow)
                        .show(ui, |ui| {
                            ui.set_width(term_rect.width() - 44.0);
                            ui.horizontal(|ui| {
                                theme::glyph_slot(ui, link);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(text).color(TEXT));
                                    if let Some(r) = reason.filter(|r| !r.is_empty()) {
                                        ui.label(RichText::new(r).small().color(FAINT));
                                    }
                                    if link == Link::Reconnecting {
                                        ui.label(RichText::new(t!("tab-typing-paused")).small().color(FAINT));
                                    }
                                });
                                if link == Link::Reconnecting {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        retry = ui.button(t!("button-reconnect-now")).clicked();
                                    });
                                }
                            });
                        });
                });
        }
        if retry {
            self.reconnect_now(tab_id);
        }
    }

    fn draw_config_error(&mut self, ui: &mut egui::Ui, e: &Explained) {
        let path = config::path().map(|p| p.display().to_string()).unwrap_or_default();
        let mut retry = false;
        centered_card(ui, |ui| {
            ui.heading(t!("config-error-title"));
            ui.add_space(6.0);
            ui.label(t!("config-error-body"));
            ui.add_space(8.0);
            code_line(ui, &path);
            ui.add_space(6.0);
            egui::CollapsingHeader::new(RichText::new(t!("details")).small())
                .id_salt("config-error-details")
                .show(ui, |ui| {
                    ui.label(RichText::new(&e.detail).small().color(FAINT));
                });
            ui.add_space(12.0);
            retry = theme::primary_button(ui, true, t!("button-try-again")).clicked();
        });
        if retry {
            self.reload_config();
        }
    }

    fn draw_welcome(&mut self, ui: &mut egui::Ui) {
        let mut add = false;
        centered_card(ui, |ui| {
            ui.heading(t!("welcome-title"));
            ui.add_space(4.0);
            ui.label(RichText::new(t!("welcome-intro")).color(MUTED));
            ui.add_space(14.0);
            step(ui, 1, &t!("welcome-step-install"));
            code_line(ui, INSTALL_CMD);
            ui.add_space(10.0);
            step(ui, 2, &t!("welcome-step-expose"));
            ui.add_space(10.0);
            step(ui, 3, &t!("welcome-step-token"));
            code_line(ui, TOKEN_CMD);
            ui.add_space(16.0);
            add = theme::primary_button(ui, true, t!("button-add-server")).clicked();
        });
        if add {
            self.dialog = Some(new_server_dialog());
        }
    }

    fn draw_open_list(&mut self, ui: &mut egui::Ui) {
        let mut todo: Todo = Vec::new();
        let time = ui.input(|i| i.time);
        let current = self.current_server();
        centered_card(ui, |ui| {
            ui.heading(t!("open-title"));
            ui.add_space(4.0);
            ui.label(RichText::new(t!("open-hint")).color(MUTED));
            ui.add_space(12.0);
            let mut any = false;
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for v in &self.servers {
                    // grouped by server; a server that is down stays listed, dimmed
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 22.0), egui::Sense::hover());
                        theme::link_glyph(ui.painter(), r, v.link(), time);
                        let up = v.online();
                        ui.label(
                            RichText::new(&v.server.name)
                                .strong()
                                .color(if up { TEXT } else { MUTED }),
                        );
                        match &v.conn {
                            Conn::Offline(e) => {
                                ui.label(
                                    RichText::new(t!("server-down-retry", secs = self.server_retry_in(v)))
                                        .small()
                                        .color(MUTED),
                                )
                                .on_hover_text(&e.summary);
                            }
                            Conn::Connecting => {
                                ui.label(RichText::new(t!("server-connecting")).small().color(MUTED));
                            }
                            Conn::Online => {}
                        }
                    });
                    if v.tree.is_empty() {
                        ui.add_space(6.0);
                        continue;
                    }
                    ui.indent(("open-list", &v.server.name), |ui| {
                        if !v.online() {
                            ui.set_opacity(0.55);
                        }
                        for s in &v.tree {
                            any = true;
                            let (srv, sid) = (v.server.name.clone(), s.session.id);
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(false, RichText::new(&s.session.name).color(TEXT))
                                    .clicked()
                                {
                                    todo.push(Box::new(move |a| a.open(&srv, sid, None, None)));
                                }
                                ui.label(
                                    RichText::new(t!("session-windows", windows = s.session.windows))
                                        .small()
                                        .color(FAINT),
                                );
                            });
                        }
                    });
                    ui.add_space(6.0);
                }
            });
            if !any {
                ui.label(RichText::new(t!("open-none")).color(MUTED));
                if let Some(s) = current {
                    ui.add_space(8.0);
                    if theme::primary_button(ui, true, t!("button-new-session-on", server = &s)).clicked() {
                        todo.push(Box::new(move |a| a.ask_new_session(&s)));
                    }
                }
            }
        });
        for f in todo {
            f(self);
        }
    }

    // ---------- Dialogs ----------

    fn draw_dialog(&mut self, ctx: &egui::Context) {
        let open_tabs: HashSet<(String, u32)> = self.tabs.iter().map(|t| (t.server.clone(), t.sid)).collect();
        let palette_items = palette_items(&self.servers);
        let watchdog_alerts = self.watchdog_alerts.clone();
        let watchdog_busy = self.watchdog_busy;
        let watchdog_error = self.watchdog_error.clone();
        // The search runs synchronously here: a keyword search over the
        // in-memory index (a few dozen snapshots at most), not a provider call.
        if let Some(Dialog::Search {
            query,
            searched,
            selected,
            results,
        }) = &mut self.dialog
            && query != searched
        {
            *searched = query.clone();
            *results = self
                .search_index
                .as_ref()
                .map(|index| index.search(query, SEARCH_LIMIT))
                .unwrap_or_default();
            *selected = 0;
        }
        let search_indexing = self.search_indexing;
        let search_indexed = self.search_index.as_ref().map_or(0, SearchIndex::len);
        let search_error = self.search_error.clone();
        // the command bar parses live as the user types; computed here
        // because the dialog borrow below forbids calling `self` methods
        let nl_plan = match &self.dialog {
            Some(Dialog::NlCommand { input, .. }) => Some(self.nl_plan(input)),
            _ => None,
        };
        let Some(dialog) = &mut self.dialog else { return };
        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
        let mut close = false;
        let mut submit = false;
        let mut test = false;
        let mut save_anyway = false;
        let mut ai_save = false;
        // Deferred AI settings actions: the dialog borrow below forbids
        // calling `self` methods while drawing, so these run afterwards.
        let mut fetch_models = false;
        let mut clear_api_key = false;
        let mut open_pick: Option<(String, u32)> = None;
        let mut watchdog_open: Option<(String, String)> = None;
        let mut watchdog_dismiss: Option<usize> = None;
        let mut watchdog_clear = false;
        let mut watchdog_check_now = false;
        let mut open_search_pick: Option<(String, u32)> = None;
        let mut search_reindex = false;

        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(22));
        egui::Modal::new(egui::Id::unique("tmuxlive-dialog"))
            .backdrop_color(theme::SCRIM)
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                match dialog {
                    Dialog::Server {
                        editing,
                        form,
                        busy,
                        error,
                        reveal,
                        focus,
                        ack_http,
                        orig_url,
                    } => {
                        ui.heading(if editing.is_some() {
                            t!("dialog-edit-server")
                        } else {
                            t!("dialog-add-server")
                        });
                        ui.add_space(10.0);
                        ui.label(t!("field-url"));
                        let url = ui.add(
                            egui::TextEdit::singleline(&mut form.url)
                                .hint_text(t!("field-url-hint"))
                                .desired_width(f32::INFINITY),
                        );
                        if std::mem::take(focus) {
                            url.request_focus();
                        }
                        let url_problem = url_problem(&form.url);
                        if let Some(p) = &url_problem {
                            ui.label(RichText::new(p).small().color(theme::DOWN));
                        }
                        let exposed = url_problem.is_none() && is_exposed(&form.url);
                        if exposed {
                            ui.horizontal_wrapped(|ui| {
                                theme::glyph_slot(ui, Link::Exposed);
                                ui.label(RichText::new(t!("warn-http")).small().color(theme::EXPOSED));
                            });
                            // the URL changed: the confirmation given for the old one does not hold for the new one
                            if !orig_url.is_empty() && form.url.trim() != orig_url.trim() && *ack_http {
                                *orig_url = String::new();
                                *ack_http = false;
                            }
                            ui.checkbox(ack_http, RichText::new(t!("warn-http-ack")).small());
                        } else {
                            *ack_http = false;
                            ui.label(RichText::new(t!("field-url-help")).small().color(FAINT));
                        }
                        ui.add_space(8.0);
                        ui.label(t!("field-token"));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut form.token)
                                    .password(!*reveal)
                                    .desired_width(ui.available_width() - 92.0),
                            );
                            let label = if *reveal { t!("button-hide") } else { t!("button-show") };
                            if ui.button(label).clicked() {
                                *reveal = !*reveal;
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(t!("field-token-help")).small().color(FAINT));
                            code_line(ui, TOKEN_CMD);
                        });
                        ui.add_space(8.0);
                        ui.label(t!("field-name-optional"));
                        let hint = if form.url.trim().is_empty() {
                            t!("field-name-hint")
                        } else {
                            config::name_from_url(form.url.trim())
                        };
                        ui.add(
                            egui::TextEdit::singleline(&mut form.name)
                                .hint_text(RichText::new(hint).italics().color(FAINT))
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.0);
                        egui::CollapsingHeader::new(t!("cf-access-section"))
                            .default_open(form.cf_access_client_id.as_deref().is_some_and(|s| !s.is_empty()))
                            .show(ui, |ui| {
                                ui.label(RichText::new(t!("cf-access-help")).small().color(FAINT));
                                let id = form.cf_access_client_id.get_or_insert_default();
                                ui.add(
                                    egui::TextEdit::singleline(id)
                                        .hint_text(t!("cf-client-id-hint"))
                                        .desired_width(f32::INFINITY),
                                );
                                let secret = form.cf_access_client_secret.get_or_insert_default();
                                ui.add(
                                    egui::TextEdit::singleline(secret)
                                        .password(true)
                                        .hint_text(t!("cf-client-secret-hint"))
                                        .desired_width(f32::INFINITY),
                                );
                            });
                        if let Some(e) = error {
                            ui.add_space(8.0);
                            ui.label(RichText::new(&e.summary).color(theme::DOWN));
                            if e.detail != e.summary {
                                egui::CollapsingHeader::new(RichText::new(t!("details")).small())
                                    .id_salt("srv-err-details")
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(&e.detail).small().color(FAINT));
                                    });
                            }
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let filled = !form.url.trim().is_empty() && !form.token.trim().is_empty();
                            let can = !*busy && filled && url_problem.is_none() && (!exposed || *ack_http);
                            let label = if exposed {
                                t!("button-save-http")
                            } else {
                                t!("button-test-save")
                            };
                            let save = theme::primary_button(ui, can, label);
                            let save = if exposed && !*ack_http {
                                save.on_disabled_hover_text(t!("save-http-needs-ack"))
                            } else {
                                save
                            };
                            if save.clicked() || (can && enter) {
                                test = true;
                            }
                            if error.as_ref().is_some_and(|e| e.kind.is_network())
                                && ui
                                    .add_enabled(
                                        !*busy && (!exposed || *ack_http),
                                        egui::Button::new(t!("button-save-anyway")),
                                    )
                                    .clicked()
                            {
                                save_anyway = true;
                            }
                            if ui.button(t!("button-cancel")).clicked() || esc {
                                close = true;
                            }
                            if *busy {
                                ui.spinner();
                            }
                        });
                    }
                    Dialog::Input {
                        title,
                        label,
                        button,
                        value,
                        focus,
                        error,
                        action,
                        ..
                    } => {
                        let required = !matches!(action, Action::NewWindow(_) | Action::NewSession);
                        ui.heading(title.as_str());
                        ui.add_space(10.0);
                        ui.label(label.as_str());
                        let r = ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY));
                        if std::mem::take(focus) {
                            r.request_focus();
                        }
                        if r.changed() {
                            *error = None;
                        }
                        if let Some(e) = error {
                            ui.label(RichText::new(e.as_str()).small().color(theme::DOWN));
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let ok = !required || !value.trim().is_empty();
                            if theme::primary_button(ui, ok, button.clone()).clicked() {
                                submit = true;
                            }
                            if enter {
                                // validation in the dialog itself: it does not close with the field empty
                                if ok {
                                    submit = true;
                                } else {
                                    *error = Some(t!("toast-empty-text"));
                                }
                            }
                            if ui.button(t!("button-cancel")).clicked() || esc {
                                close = true;
                            }
                        });
                    }
                    Dialog::Confirm {
                        title, body, button, ..
                    } => {
                        ui.heading(title.as_str());
                        ui.add_space(8.0);
                        ui.label(body.as_str());
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            // destructive confirmation: Cancel comes first and Enter
                            // cancels, so an Enter meant for the terminal kills nothing
                            let cancel = ui.button(t!("button-cancel"));
                            if cancel.clicked() || esc || enter {
                                close = true;
                            }
                            if theme::danger_button(ui, button.clone()).clicked() {
                                submit = true;
                            }
                        });
                    }
                    Dialog::Palette { query, selected } => {
                        ui.heading(t!("palette-title"));
                        ui.add_space(8.0);
                        let r = ui.add(
                            egui::TextEdit::singleline(query)
                                .hint_text(t!("palette-hint"))
                                .desired_width(f32::INFINITY),
                        );
                        r.request_focus();
                        let q = query.trim().to_lowercase();
                        let all: Vec<&(String, u32, String, Link)> = palette_items
                            .iter()
                            .filter(|(_, _, label, _)| q.is_empty() || label.to_lowercase().contains(&q))
                            .collect();
                        let hidden = all.len().saturating_sub(12);
                        let hits = &all[..all.len().min(12)];
                        if down {
                            *selected = (*selected + 1).min(hits.len().saturating_sub(1));
                        }
                        if up {
                            *selected = selected.saturating_sub(1);
                        }
                        *selected = (*selected).min(hits.len().saturating_sub(1));
                        ui.add_space(6.0);
                        if hits.is_empty() {
                            ui.label(RichText::new(t!("palette-empty")).color(MUTED));
                        }
                        for (i, (srv, sid, label, link)) in hits.iter().enumerate() {
                            let fill = if i == *selected {
                                theme::SELECTED
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            let open = open_tabs.contains(&(srv.clone(), *sid));
                            let row = egui::Frame::new()
                                .fill(fill)
                                .corner_radius(egui::CornerRadius::same(5))
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        theme::glyph_slot(ui, *link);
                                        ui.label(RichText::new(label.as_str()).color(TEXT));
                                        if open {
                                            ui.label(RichText::new(t!("session-open-mark")).small().color(FAINT));
                                        }
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());
                            if row.clicked() {
                                open_pick = Some((srv.clone(), *sid));
                            }
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(t!("palette-footer")).small().color(FAINT));
                            if hidden > 0 {
                                ui.label(RichText::new(t!("palette-more", n = hidden)).small().color(FAINT));
                            }
                        });
                        if enter && let Some((srv, sid, _, _)) = hits.get(*selected) {
                            open_pick = Some((srv.clone(), *sid));
                        }
                        if esc {
                            close = true;
                        }
                    }
                    Dialog::Search {
                        query,
                        selected,
                        results,
                        ..
                    } => {
                        ui.heading(t!("search-title"));
                        ui.add_space(8.0);
                        let r = ui.add(
                            egui::TextEdit::singleline(query)
                                .hint_text(t!("search-hint"))
                                .desired_width(f32::INFINITY),
                        );
                        r.request_focus();
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if search_indexing {
                                ui.spinner();
                                ui.label(RichText::new(t!("search-indexing")).small().color(FAINT));
                            } else if let Some(e) = &search_error {
                                ui.label(RichText::new(e).small().color(theme::DOWN));
                            } else {
                                ui.label(
                                    RichText::new(t!("search-indexed", n = search_indexed))
                                        .small()
                                        .color(MUTED),
                                );
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(!search_indexing, egui::Button::new(t!("search-reindex")))
                                    .clicked()
                                {
                                    search_reindex = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        if !search_indexing && search_error.is_none() {
                            if query.trim().is_empty() {
                                ui.label(RichText::new(t!("search-empty-query")).color(MUTED));
                            } else if results.is_empty() {
                                ui.label(RichText::new(t!("search-no-results")).color(MUTED));
                            }
                        }
                        if down {
                            *selected = (*selected + 1).min(results.len().saturating_sub(1));
                        }
                        if up {
                            *selected = selected.saturating_sub(1);
                        }
                        *selected = (*selected).min(results.len().saturating_sub(1));
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for (i, hit) in results.iter().enumerate() {
                                let fill = if i == *selected {
                                    theme::SELECTED
                                } else {
                                    egui::Color32::TRANSPARENT
                                };
                                let row = egui::Frame::new()
                                    .fill(fill)
                                    .corner_radius(egui::CornerRadius::same(5))
                                    .inner_margin(egui::Margin::symmetric(6, 4))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new(format!("{} · {}", hit.server, hit.session))
                                                .strong()
                                                .color(TEXT),
                                        );
                                        for line in hit.matching_lines.iter().take(2) {
                                            ui.add(
                                                egui::Label::new(RichText::new(line).small().color(MUTED)).truncate(),
                                            );
                                        }
                                    })
                                    .response
                                    .interact(egui::Sense::click());
                                if row.clicked() {
                                    open_search_pick = Some((hit.server.clone(), hit.pane_id));
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new(t!("search-footer")).small().color(FAINT));
                        if enter && let Some(hit) = results.get(*selected) {
                            open_search_pick = Some((hit.server.clone(), hit.pane_id));
                        }
                        if esc {
                            close = true;
                        }
                    }
                    Dialog::NlCommand { input, focus } => {
                        // the live parse of the text as typed, with the
                        // server/session checks (computed above)
                        let plan = nl_plan.as_ref().expect("plan computed for the NL dialog");
                        ui.heading(t!("nl-title"));
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("nl-hint")).small().color(MUTED));
                        let r = ui.add(
                            egui::TextEdit::singleline(input)
                                .hint_text(t!("nl-placeholder"))
                                .desired_width(f32::INFINITY),
                        );
                        if std::mem::take(focus) {
                            r.request_focus();
                        }
                        ui.add_space(8.0);
                        if input.trim().is_empty() {
                            ui.label(RichText::new(t!("nl-examples")).small().color(MUTED));
                        } else if plan.actions.is_empty() {
                            ui.label(RichText::new(t!("nl-unknown")).small().color(theme::DOWN));
                            ui.label(RichText::new(t!("nl-examples")).small().color(MUTED));
                        } else {
                            ui.label(t!("nl-will-run"));
                            for line in &plan.lines {
                                ui.label(RichText::new(format!("• {line}")).color(TEXT));
                            }
                            let risk_color = match plan.risk {
                                Risk::Safe => theme::LINK,
                                Risk::NeedsConfirmation => theme::EXPOSED,
                                Risk::Destructive => theme::DOWN,
                            };
                            ui.label(
                                RichText::new(format!("{}: {}", t!("nl-risk-label"), risk_label(plan.risk)))
                                    .small()
                                    .color(risk_color),
                            );
                            if let Some(p) = &plan.problem {
                                ui.label(RichText::new(p).small().color(theme::DOWN));
                            }
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            // Cancel first; for a destructive plan Enter
                            // cancels too, so an Enter meant for the
                            // terminal kills nothing
                            if ui.button(t!("button-cancel")).clicked() || esc {
                                close = true;
                            }
                            if plan.risk == Risk::Destructive {
                                // the confirmation names the server and
                                // session it kills
                                let label = plan
                                    .actions
                                    .iter()
                                    .find_map(|a| match a {
                                        ApiAction::KillSession { server, session } => {
                                            Some(t!("nl-confirm-kill", session = session, server = server))
                                        }
                                        _ => None,
                                    })
                                    .unwrap_or_else(|| t!("nl-run"));
                                ui.add_enabled_ui(plan.can_run, |ui| {
                                    if theme::danger_button(ui, label).clicked() {
                                        submit = true;
                                    }
                                });
                                if enter {
                                    close = true;
                                }
                            } else {
                                if theme::primary_button(ui, plan.can_run, t!("nl-run")).clicked() {
                                    submit = true;
                                }
                                if enter && plan.can_run {
                                    submit = true;
                                }
                            }
                        });
                    }
                    Dialog::AiSettings {
                        enabled,
                        choice,
                        endpoint,
                        api_key,
                        api_key_saved,
                        model,
                        models,
                        models_fetching,
                        models_error,
                        models_fetched_once,
                        redact,
                        max_capture,
                    } => {
                        ui.heading(t!("ai-settings-title"));
                        ui.add_space(10.0);
                        ui.label(RichText::new(t!("ai-settings-intro")).small().color(MUTED));
                        ui.add_space(8.0);
                        ui.checkbox(enabled, t!("ai-enable"));
                        ui.add_space(8.0);
                        ui.add_enabled_ui(*enabled, |ui| {
                            ui.label(t!("ai-provider"));
                            // Switching vendor resets the endpoint to that
                            // vendor's default; the user can edit it after.
                            ui.horizontal(|ui| {
                                if ui
                                    .radio_value(choice, ProviderChoice::Local, t!("ai-provider-local"))
                                    .clicked()
                                {
                                    *endpoint = String::new();
                                }
                                if ui
                                    .radio_value(choice, ProviderChoice::Ollama, t!("ai-provider-ollama"))
                                    .clicked()
                                {
                                    *endpoint = ProviderChoice::Ollama.default_endpoint().to_string();
                                }
                                if ui
                                    .radio_value(choice, ProviderChoice::OpenAi, t!("ai-provider-openai"))
                                    .clicked()
                                {
                                    *endpoint = ProviderChoice::OpenAi.default_endpoint().to_string();
                                }
                                if ui
                                    .radio_value(choice, ProviderChoice::Anthropic, t!("ai-provider-anthropic"))
                                    .clicked()
                                {
                                    *endpoint = ProviderChoice::Anthropic.default_endpoint().to_string();
                                }
                            });
                            if *choice != ProviderChoice::Local {
                                ui.label(t!("ai-endpoint"));
                                ui.add(
                                    egui::TextEdit::singleline(endpoint)
                                        .hint_text(t!("ai-endpoint-hint"))
                                        .desired_width(f32::INFINITY),
                                );
                                ui.label(t!("ai-api-key"));
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(api_key)
                                            .password(true)
                                            .hint_text(t!("ai-api-key-hint"))
                                            .desired_width(220.0),
                                    );
                                    if *api_key_saved {
                                        ui.label(RichText::new(t!("ai-api-key-saved")).small().color(MUTED));
                                        if ui.button(t!("ai-api-key-clear")).clicked() {
                                            clear_api_key = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    let can_fetch = !*models_fetching
                                        && (*choice == ProviderChoice::Ollama
                                            || !api_key.trim().is_empty()
                                            || *api_key_saved);
                                    if ui
                                        .add_enabled(can_fetch, egui::Button::new(t!("ai-fetch-models")))
                                        .clicked()
                                    {
                                        fetch_models = true;
                                    }
                                    if *models_fetching {
                                        ui.spinner();
                                        ui.label(RichText::new(t!("ai-models-fetching")).small().color(FAINT));
                                    } else if let Some(e) = models_error {
                                        ui.label(RichText::new(e.as_str()).small().color(theme::DOWN));
                                    }
                                });
                                // Fetch once on open when a key is already
                                // available, so the dropdown is populated.
                                if !*models_fetched_once
                                    && (*choice == ProviderChoice::Ollama
                                        || !api_key.trim().is_empty()
                                        || *api_key_saved)
                                {
                                    *models_fetched_once = true;
                                    fetch_models = true;
                                }
                            }
                            ui.label(t!("ai-model"));
                            if models.is_empty() {
                                ui.add(
                                    egui::TextEdit::singleline(model)
                                        .hint_text(t!("ai-model-hint"))
                                        .desired_width(f32::INFINITY),
                                );
                            } else {
                                egui::ComboBox::from_label(t!("ai-model-select"))
                                    .selected_text(if model.is_empty() {
                                        t!("ai-model-select")
                                    } else {
                                        model.clone()
                                    })
                                    .show_ui(ui, |ui| {
                                        for m in models.iter() {
                                            ui.selectable_value(model, m.clone(), m.as_str());
                                        }
                                    });
                                ui.add(
                                    egui::TextEdit::singleline(model)
                                        .hint_text(t!("ai-model-hint"))
                                        .desired_width(f32::INFINITY),
                                );
                            }
                            ui.checkbox(redact, t!("ai-redact"));
                            ui.label(RichText::new(t!("ai-redact-help")).small().color(FAINT));
                            ui.label(t!("ai-max-capture"));
                            ui.add(
                                egui::TextEdit::singleline(max_capture)
                                    .hint_text(t!("ai-max-capture-hint"))
                                    .desired_width(f32::INFINITY),
                            );
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if theme::primary_button(ui, true, t!("button-save")).clicked() || enter {
                                ai_save = true;
                            }
                            if ui.button(t!("button-cancel")).clicked() || esc {
                                close = true;
                            }
                        });
                    }
                    Dialog::Watchdog => {
                        ui.heading(t!("watchdog-title"));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if watchdog_busy {
                                ui.spinner();
                                ui.label(RichText::new(t!("watchdog-checking")).small().color(FAINT));
                            } else if let Some(e) = &watchdog_error {
                                ui.label(RichText::new(e).small().color(theme::DOWN));
                            } else if !watchdog_alerts.is_empty() {
                                ui.label(
                                    RichText::new(t!("watchdog-status", n = watchdog_alerts.len()))
                                        .small()
                                        .color(MUTED),
                                );
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(!watchdog_busy, egui::Button::new(t!("watchdog-check-now")))
                                    .clicked()
                                {
                                    watchdog_check_now = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        if watchdog_alerts.is_empty() {
                            ui.label(RichText::new(t!("watchdog-empty")).color(MUTED));
                        }
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for (i, alert) in watchdog_alerts.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&alert.rule).strong().color(theme::DOWN));
                                    ui.label(
                                        RichText::new(format!("{} · {}", alert.server, alert.session)).color(MUTED),
                                    );
                                });
                                ui.label(RichText::new(&alert.line).monospace().color(TEXT));
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · {}",
                                        t!("watchdog-occurrences", n = alert.occurrences),
                                        t!("watchdog-first-seen", when = ago_label(alert.first_seen)),
                                        t!("watchdog-last-seen", when = ago_label(alert.last_seen)),
                                    ))
                                    .small()
                                    .color(FAINT),
                                );
                                ui.horizontal(|ui| {
                                    if theme::primary_button(ui, true, t!("watchdog-open")).clicked() {
                                        watchdog_open = Some((alert.server.clone(), alert.session.clone()));
                                    }
                                    if ui.button(t!("watchdog-dismiss")).clicked() {
                                        watchdog_dismiss = Some(i);
                                    }
                                });
                                if i + 1 < watchdog_alerts.len() {
                                    ui.add_space(4.0);
                                    ui.separator();
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if !watchdog_alerts.is_empty() && ui.button(t!("watchdog-clear-all")).clicked() {
                                watchdog_clear = true;
                            }
                            if ui.button(t!("dismiss")).clicked() || esc {
                                close = true;
                            }
                        });
                    }
                }
            });

        if test {
            self.test_server();
        } else if save_anyway {
            if let Some(Dialog::Server { form, .. }) = &self.dialog {
                let s = Self::normalized_form(form);
                self.save_server(s);
            }
        } else if ai_save {
            // Save a typed API key to the keyring first. A failure keeps
            // the dialog open so the key is not silently dropped; the key
            // itself never reaches the config file or a log.
            let key_error = match &self.dialog {
                Some(Dialog::AiSettings { choice, api_key, .. }) => match (choice.key_id(), api_key.trim()) {
                    (Some(key_id), key) if !key.is_empty() => set_api_key(key_id, key).err(),
                    _ => None,
                },
                _ => None,
            };
            if let Some(e) = key_error {
                self.fail(t!("ai-key-save-failed"), Some(e));
            } else if let Some(Dialog::AiSettings {
                enabled,
                choice,
                endpoint,
                model,
                redact,
                max_capture,
                ..
            }) = self.dialog.take()
            {
                let endpoint = endpoint.trim().to_string();
                let provider = if choice == ProviderChoice::Local {
                    ProviderKind::LocalStub
                } else {
                    let endpoint = if endpoint.is_empty() {
                        choice.default_endpoint().to_string()
                    } else {
                        endpoint
                    };
                    choice.to_kind(endpoint)
                };
                let model = model.trim().to_string();
                let max_capture = max_capture.trim().parse::<usize>().unwrap_or_default();
                self.cfg.ai = AiConfig {
                    enabled,
                    provider,
                    model: (!model.is_empty()).then_some(model),
                    redact,
                    max_capture_chars: max_capture.clamp(100, 64_000),
                };
                if !enabled {
                    // AI off: nothing AI runs, and stale alerts go away
                    // (a sweep in flight drops its result in `drain`).
                    self.watchdog = None;
                    self.watchdog_alerts.clear();
                    self.watchdog_unseen = 0;
                    self.watchdog_error = None;
                }
                if self.save_config() {
                    self.ok(t!("ai-saved"));
                }
            }
            self.focus_terminal = true;
        } else if let Some(i) = watchdog_dismiss {
            self.watchdog_alerts.remove(i);
        } else if watchdog_clear {
            self.watchdog_alerts.clear();
            self.watchdog_unseen = 0;
        } else if watchdog_check_now {
            self.watchdog_next = Instant::now();
        } else if let Some((server, session)) = watchdog_open {
            match self.session_id(&server, &session) {
                Some(sid) => {
                    self.dialog = None;
                    self.open(&server, sid, None, None);
                }
                None => self.fail(t!("watchdog-session-gone", session = &session, server = &server), None),
            }
        } else if search_reindex {
            self.start_search_indexing();
        } else if let Some((srv, pid)) = open_search_pick {
            self.dialog = None;
            if let Some((sid, wid)) = self.pane_location(&srv, pid) {
                self.open(&srv, sid, Some(wid), Some(pid));
            }
            self.focus_terminal = true;
        } else if let Some((srv, sid)) = open_pick {
            self.dialog = None;
            self.open(&srv, sid, None, None);
        } else if submit {
            match self.dialog.take() {
                Some(Dialog::Input {
                    server, value, action, ..
                }) => self.run_action(&server, action, value.trim().to_string()),
                Some(Dialog::Confirm { server, action, .. }) => self.run_action(&server, action, String::new()),
                Some(Dialog::NlCommand { input, .. }) => {
                    // re-parse at submit time: the plan shown is the plan run
                    let (actions, _) = intent_to_actions(&parse_intent(&input));
                    self.run_nl_actions(actions);
                }
                other => self.dialog = other,
            }
            self.focus_terminal = true;
        } else if close {
            self.dialog = None;
            self.focus_terminal = true;
        }
        // Deferred AI settings actions (requested while drawing).
        if clear_api_key
            && let Some(Dialog::AiSettings {
                choice,
                api_key,
                api_key_saved,
                ..
            }) = &mut self.dialog
            && let Some(key_id) = choice.key_id()
        {
            match delete_api_key(key_id) {
                Ok(()) => {
                    *api_key_saved = false;
                    api_key.clear();
                    self.ok(t!("ai-api-key-cleared"));
                }
                Err(e) => self.fail(t!("ai-key-save-failed"), Some(e)),
            }
        }
        if fetch_models
            && let Some(Dialog::AiSettings {
                choice,
                endpoint,
                api_key,
                ..
            }) = &self.dialog
        {
            let kind = choice.to_kind(endpoint.clone());
            self.fetch_ai_models(kind, api_key.clone());
        }
    }

    fn draw_help(&mut self, ctx: &egui::Context) {
        let mut open = self.help_open;
        let mut check = false;
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            open = false;
        }
        let time = ctx.input(|i| i.time);
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(22));
        let max_h = (ctx.content_rect().height() - 120.0).max(240.0);
        let modal = egui::Modal::new(egui::Id::unique("tmuxlive-help"))
            .backdrop_color(theme::SCRIM)
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.horizontal(|ui| {
                    ui.heading(t!("help-title"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::icon_button(ui, Icon::Close, t!("dismiss")).clicked() {
                            open = false;
                        }
                    });
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(max_h)
                    .min_scrolled_height(max_h.min(680.0))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        // legend of the connection line, the app's core language
                        ui.label(RichText::new(t!("help-legend")).strong());
                        ui.add_space(4.0);
                        for link in [
                            Link::Secure,
                            Link::Exposed,
                            Link::Connecting,
                            Link::Reconnecting,
                            Link::Down,
                        ] {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::hover());
                                theme::link_glyph(ui.painter(), r, link, time);
                                ui.label(link_text(link));
                            });
                        }
                        ui.add_space(10.0);
                        ui.label(RichText::new(t!("help-shortcuts")).strong());
                        let groups: [(String, Vec<(String, String)>); 3] = [
                            (
                                t!("help-group-sessions"),
                                vec![
                                    (shortcut("P"), t!("help-key-palette")),
                                    (shortcut("F"), t!("help-key-search")),
                                    (shortcut("L"), t!("help-key-nl-command")),
                                    (shortcut("T"), t!("help-key-new-session")),
                                    (shortcut("R"), t!("help-key-rename")),
                                    (shortcut("W"), t!("help-key-close-tab")),
                                    ("Ctrl+PgUp / Ctrl+PgDn".to_string(), t!("help-key-cycle")),
                                    (shortcut("E"), t!("help-key-rail")),
                                ],
                            ),
                            (
                                t!("help-group-panes"),
                                vec![
                                    (format!("{} / {}", shortcut("D"), shortcut("S")), t!("help-key-split")),
                                    (shortcut("N"), t!("help-key-new-window")),
                                    (shortcut("Z"), t!("help-key-zoom")),
                                    (shortcut("K"), t!("help-key-send")),
                                ],
                            ),
                            (
                                t!("help-group-view"),
                                vec![
                                    (
                                        if cfg!(target_os = "macos") {
                                            "Cmd+C / Cmd+V"
                                        } else {
                                            "Ctrl+C / Ctrl+V"
                                        }
                                        .to_string(),
                                        t!("help-key-copy-paste"),
                                    ),
                                    (format!("{} / − / 0", shortcut("=")), t!("help-key-font")),
                                    ("F1".to_string(), t!("help-key-help")),
                                ],
                            ),
                        ];
                        for (gi, (title, keys)) in groups.iter().enumerate() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(title.as_str()).small().color(MUTED));
                            egui::Grid::new(("shortcuts", gi))
                                .num_columns(2)
                                .min_col_width(215.0)
                                .spacing([16.0, 6.0])
                                .show(ui, |ui| {
                                    for (k, what) in keys {
                                        ui.label(RichText::new(k.as_str()).monospace().color(TEXT));
                                        ui.label(what.as_str());
                                        ui.end_row();
                                    }
                                });
                        }
                        ui.add_space(10.0);
                        ui.label(RichText::new(t!("help-mouse")).color(MUTED));
                        ui.add_space(10.0);
                        ui.label(RichText::new(t!("help-config")).strong());
                        code_line(ui, &config::path().map(|p| p.display().to_string()).unwrap_or_default());
                        ui.add_space(10.0);
                        ui.label(RichText::new(t!("help-docs")).strong());
                        ui.horizontal(|ui| {
                            if ui.link(DOCS_URL).clicked() {
                                open_url(DOCS_URL);
                            }
                            if ui.small_button(t!("button-copy")).clicked() {
                                ui.ctx().copy_text(DOCS_URL.to_string());
                            }
                        });
                        ui.add_space(10.0);
                        if let Some(n) = &self.update_notice {
                            ui.label(RichText::new(n.as_str()).color(theme::EXPOSED));
                        }
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("TmuxLive {}", env!("CARGO_PKG_VERSION"))).color(MUTED));
                            if ui
                                .add_enabled(!self.checking_update, egui::Button::new(t!("version-check-tooltip")))
                                .clicked()
                            {
                                check = true;
                            }
                        });
                    });
            });
        if modal.should_close() {
            open = false;
        }
        if self.help_open && !open {
            self.focus_terminal = true;
        }
        self.help_open = open;
        if check {
            self.check_updates();
        }
    }

    fn check_updates(&mut self) {
        self.checking_update = true;
        self.ok(t!("update-checking"));
        self.spawn(async {
            Msg::Update {
                manual: true,
                result: tmuxlive_client::update::check_now()
                    .await
                    .map(Some)
                    .map_err(|e| errors::explain(&e)),
            }
        });
    }

    // ---------- Status bar ----------

    fn draw_status(&mut self, ui: &mut egui::Ui) {
        if self.dialog.is_some() || self.help_open {
            ui.disable();
        }
        let time = ui.input(|i| i.time);
        let mut dismiss = false;
        ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            // the link summary never leaves this spot; notices come after it
            if let Some(tab) = self.active_tab() {
                let link = self.tab_link(tab);
                let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 20.0), egui::Sense::hover());
                theme::link_glyph(ui.painter(), r, link, time);
                ui.label(RichText::new(format!("{} · {}", tab.server, tab.name)).color(TEXT));
                // the long form of "no HTTPS" is already in the tab strip
                let text = if link == Link::Exposed {
                    t!("link-exposed-short")
                } else {
                    link_text(link)
                };
                ui.label(RichText::new(text).color(link_tone(link)));
            } else if !self.servers.is_empty() {
                let online = self.servers.iter().filter(|v| v.online()).count();
                ui.label(RichText::new(t!("status-servers", online = online, total = self.servers.len())).color(MUTED));
            }
            // notices with "Reopen" stay twice as long
            let notice_live = self.notice.as_ref().is_some_and(|n| {
                n.error || n.at.elapsed() < if n.reopen.is_some() { NOTICE_OK * 2 } else { NOTICE_OK }
            });
            let mut reopen = None;
            if let Some(n) = self.notice.as_ref().filter(|_| notice_live) {
                ui.separator();
                let color = if n.error { theme::DOWN } else { theme::LINK };
                let r = ui.add(egui::Label::new(RichText::new(&n.text).color(color)).truncate());
                if let Some(d) = &n.detail {
                    r.on_hover_text(d);
                }
                if n.error && theme::icon_button(ui, Icon::Close, t!("dismiss")).clicked() {
                    dismiss = true;
                }
                if let Some(r) = &n.reopen
                    && ui
                        .add(egui::Button::new(t!("button-reopen")).min_size(egui::vec2(0.0, 24.0)))
                        .clicked()
                {
                    reopen = Some(r.clone());
                }
            }
            if let Some((server, sid)) = reopen {
                self.notice = None;
                self.open(&server, sid, None, None);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t!("help-button")).on_hover_text(t!("help-tooltip")).clicked() {
                    self.help_open = !self.help_open;
                }
                let ai_label = if self.cfg.ai.enabled {
                    t!("ai-button-on")
                } else {
                    t!("ai-button")
                };
                if ui.button(ai_label).on_hover_text(t!("ai-button-tooltip")).clicked() {
                    self.dialog = Some(ai_settings_dialog(&self.cfg.ai));
                }
                if ui
                    .add_enabled(self.cfg.ai.enabled, egui::Button::new(t!("copilot-toggle")))
                    .on_hover_text(t!("copilot-toggle-tooltip"))
                    .clicked()
                {
                    self.ai_panel_open = !self.ai_panel_open;
                }
                if ui
                    .add_enabled(self.cfg.ai.enabled, egui::Button::new(t!("diagnosis-toggle")))
                    .on_hover_text(t!("diagnosis-toggle-tooltip"))
                    .clicked()
                {
                    self.diagnosis_open = !self.diagnosis_open;
                    if self.diagnosis_open {
                        self.diagnose_active_pane();
                    }
                }
                let watchdog_label = if self.watchdog_alerts.is_empty() {
                    t!("watchdog-toggle")
                } else {
                    t!("watchdog-toggle-count", n = self.watchdog_alerts.len())
                };
                let watchdog_label = if self.watchdog_unseen > 0 {
                    RichText::new(watchdog_label).color(theme::DOWN)
                } else {
                    RichText::new(watchdog_label)
                };
                if ui
                    .add_enabled(self.cfg.ai.enabled, egui::Button::new(watchdog_label))
                    .on_hover_text(t!("watchdog-toggle-tooltip"))
                    .clicked()
                {
                    self.dialog = Some(Dialog::Watchdog);
                    self.watchdog_unseen = 0;
                }
                if ui
                    .add_enabled(self.cfg.ai.enabled, egui::Button::new(t!("search-toggle")))
                    .on_hover_text(t!("search-toggle-tooltip"))
                    .clicked()
                {
                    self.open_search();
                }
                if ui
                    .add_enabled(self.cfg.ai.enabled, egui::Button::new(t!("nl-toggle")))
                    .on_hover_text(t!("nl-toggle-tooltip"))
                    .clicked()
                {
                    self.dialog = Some(Dialog::NlCommand {
                        input: String::new(),
                        focus: true,
                    });
                }
                self.language_picker(ui);
                ui.separator();
                let size = egui::vec2(32.0, 24.0);
                if ui
                    .add(egui::Button::new("A+").min_size(size))
                    .on_hover_text(t!("font-size-tooltip"))
                    .clicked()
                {
                    self.set_font(self.font.size + 1.0);
                }
                ui.label(RichText::new(format!("{}", self.font.size as u32)).color(MUTED));
                if ui
                    .add(egui::Button::new("A−").min_size(size))
                    .on_hover_text(t!("font-size-tooltip"))
                    .clicked()
                {
                    self.set_font(self.font.size - 1.0);
                }
                if let Some(n) = &self.update_notice
                    && ui
                        .button(RichText::new(t!("update-available-short")).color(theme::EXPOSED))
                        .on_hover_text(n.as_str())
                        .clicked()
                {
                    self.help_open = true;
                }
                let live = self.active_tab().is_some_and(|t| matches!(t.state, TabState::Live));
                if live && !self.terminal_focused && self.dialog.is_none() && !self.help_open {
                    ui.label(RichText::new(t!("hint-click-terminal")).small().color(FAINT));
                }
            });
        });
        if dismiss {
            self.notice = None;
        }
    }

    /// Language choice: automatic (the system's) or a fixed one, saved in client.toml.
    fn language_picker(&mut self, ui: &mut egui::Ui) {
        let saved = self.cfg.language.as_deref().and_then(Lang::from_code);
        let mut choice = saved;
        let label = |l: Option<Lang>| match l {
            None => t!("language-system"),
            Some(l) => l.native_name().to_string(),
        };
        let shown = match saved {
            None => t!("language-auto-short", code = short_lang(i18n::current())),
            Some(l) => short_lang(l).to_string(),
        };
        egui::ComboBox::from_id_salt("language")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut choice, None, label(None));
                for l in Lang::ALL {
                    ui.selectable_value(&mut choice, Some(l), label(Some(l)));
                }
            })
            .response
            .on_hover_text(t!("language-tooltip"));
        if choice != saved {
            self.cfg.language = choice.map(|l| l.code().to_string());
            i18n::set(i18n::resolve(self.cfg.language.as_deref()));
            self.save_config();
            self.focus_terminal = true;
        }
    }
}

// ---------- Drawing helpers ----------

/// Localized title for a diagnosis kind.
fn diagnosis_kind_title(kind: DiagnosisKind) -> String {
    match kind {
        DiagnosisKind::OutOfMemory => t!("diagnosis-kind-oom"),
        DiagnosisKind::DiskFull => t!("diagnosis-kind-disk-full"),
        DiagnosisKind::ServiceFailed => t!("diagnosis-kind-service-failed"),
        DiagnosisKind::PortInUse => t!("diagnosis-kind-port-in-use"),
        DiagnosisKind::CertificateExpired => t!("diagnosis-kind-cert-expired"),
        DiagnosisKind::GenericError => t!("diagnosis-kind-generic"),
    }
}

/// AI settings dialog prefilled from the saved config. The API key is
/// never read into the dialog text (it lives in the keyring); only
/// whether one is saved is shown.
fn ai_settings_dialog(ai: &AiConfig) -> Dialog {
    let choice = ProviderChoice::from_kind(&ai.provider);
    let endpoint = ai.provider.endpoint().unwrap_or("").to_string();
    let api_key_saved = ai.provider.key_id().map(has_api_key).unwrap_or(false);
    Dialog::AiSettings {
        enabled: ai.enabled,
        choice,
        endpoint,
        api_key: String::new(),
        api_key_saved,
        model: ai.model.clone().unwrap_or_default(),
        models: Vec::new(),
        models_fetching: false,
        models_error: None,
        models_fetched_once: false,
        redact: ai.redact,
        max_capture: ai.max_capture_chars.to_string(),
    }
}

fn new_server_dialog() -> Dialog {
    Dialog::Server {
        editing: None,
        form: Server::default(),
        busy: false,
        error: None,
        reveal: false,
        focus: true,
        ack_http: false,
        orig_url: String::new(),
    }
}

/// Short name of the language, in the language itself.
fn short_lang(l: Lang) -> &'static str {
    match l {
        Lang::PtBr => "Português",
        Lang::En => "English",
    }
}

/// Unix seconds now (watchdog alert timestamps).
fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Relative time for an alert timestamp ("5 min ago").
fn ago_label(secs: u64) -> String {
    let elapsed = now_secs().saturating_sub(secs);
    if elapsed < 60 {
        t!("watchdog-ago-now")
    } else if elapsed < 3_600 {
        t!("watchdog-ago-mins", n = elapsed / 60)
    } else {
        t!("watchdog-ago-hours", n = elapsed / 3_600)
    }
}

/// Shortcut text in a menu, only where the shortcut applies (the active tab).
fn hint(on: bool, key: &str) -> String {
    if on { shortcut(key) } else { String::new() }
}

fn rail_ids_key() -> egui::Id {
    egui::Id::unique("tmuxlive-rail-ids")
}

/// Registers a rail row (Ctrl+Shift+E focuses the first; egui's arrows move
/// between them) and draws its own focus outline (different from the
/// selection pill).
fn rail_item(ui: &egui::Ui, r: &egui::Response) {
    ui.ctx()
        .data_mut(|d| d.get_temp_mut_or_default::<Vec<egui::Id>>(rail_ids_key()).push(r.id));
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect.expand(2.0),
            egui::CornerRadius::same(6),
            egui::Stroke::new(2.0, TEXT),
            egui::StrokeKind::Outside,
        );
    }
}

/// What keeps the URL from being used, already while typing (empty is not an error yet).
fn url_problem(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else {
        return Some(t!("error-url-scheme"));
    };
    let host = rest.split(['/', ':', '?', '#']).next().unwrap_or_default();
    host.is_empty().then(|| t!("error-url-invalid", url = url))
}

/// Shortcut with Ctrl+Shift (Cmd+Shift on macOS).
fn shortcut(key: &str) -> String {
    let cmd = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
    format!("{cmd}+Shift+{key}")
}

/// Errors that editing the server fixes (address, certificate, token).
fn needs_edit(e: &Explained) -> bool {
    matches!(
        e.kind,
        errors::Kind::Dns | errors::Kind::Tls | errors::Kind::Problem(errors::Problem::Token)
    ) || matches!(
        e.kind,
        errors::Kind::Problem(errors::Problem::AccessToken | errors::Problem::AccessLogin)
    )
}

/// Programs running in the session's panes, without repeats, for the confirmation.
fn session_commands(s: &TreeSession) -> String {
    let mut seen: Vec<String> = Vec::new();
    for p in s.window_list.iter().flat_map(|w| &w.pane_list) {
        if !seen.contains(&p.current_command) {
            seen.push(p.current_command.clone());
        }
    }
    seen.join(", ")
}

/// Opens a URL in the system browser.
fn open_url(url: &str) {
    let cmd = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    let _ = std::process::Command::new(cmd.0).args(cmd.1).spawn();
}

/// http URL that leaves the machine: the token would travel unencrypted.
fn is_exposed(url: &str) -> bool {
    let url = url.trim();
    !url.is_empty() && Client::new(url, String::new(), None).is_ok_and(|c| !c.is_secure())
}

fn link_text(link: Link) -> String {
    match link {
        Link::Secure => t!("link-secure"),
        Link::Exposed => t!("link-exposed"),
        Link::Connecting => t!("link-connecting"),
        Link::Reconnecting => t!("link-reconnecting"),
        Link::Down => t!("link-down"),
    }
}

/// Color of the state text: only states that need attention get color.
fn link_tone(link: Link) -> egui::Color32 {
    match link {
        Link::Secure => MUTED,
        other => other.color(),
    }
}

fn server_tooltip(v: &ServerView) -> String {
    format!("{}\n{}", v.server.url, link_text(v.link()))
}

/// Sessions of every server (those that are down with their last known tree),
/// for the quick switcher.
fn palette_items(servers: &[ServerView]) -> Vec<(String, u32, String, Link)> {
    servers
        .iter()
        .flat_map(|v| {
            v.tree.iter().map(|s| {
                (
                    v.server.name.clone(),
                    s.session.id,
                    format!("{} · {}", v.server.name, s.session.name),
                    v.link(),
                )
            })
        })
        .collect()
}

/// What the natural-language command bar parsed: the actions to run,
/// their one-line descriptions, the risk of the plan, and whether it
/// can run (known server, named sessions found in the tree).
struct NlPlan {
    actions: Vec<ApiAction>,
    lines: Vec<String>,
    risk: Risk,
    can_run: bool,
    problem: Option<String>,
}

/// One planned action in plain language, naming the server and session.
fn nl_action_line(action: &ApiAction) -> String {
    match action {
        ApiAction::CreateSession { server, body } => {
            let mut line = t!("nl-plan-create", name = &body.name, server = server);
            if let Some(command) = &body.command {
                line.push_str(&format!(" — {}", t!("nl-plan-run-command", command = command)));
            }
            line
        }
        ApiAction::ListSessions { server } => t!("nl-plan-list", server = server),
        ApiAction::RenameSession { server, session, body } => {
            t!("nl-plan-rename", session = session, new = &body.name, server = server)
        }
        ApiAction::KillSession { server, session } => t!("nl-plan-kill", session = session, server = server),
        ApiAction::OpenSession { server, session } => t!("nl-plan-open", session = session, server = server),
        ApiAction::SendKeys { pane_id, keys } => t!("nl-plan-send", pane = *pane_id, keys = &keys.keys),
    }
}

/// The risk label, shared with the copilot's proposed command.
fn risk_label(risk: Risk) -> String {
    match risk {
        Risk::Safe => t!("copilot-risk-safe"),
        Risk::NeedsConfirmation => t!("copilot-risk-needs-confirmation"),
        Risk::Destructive => t!("copilot-risk-destructive"),
    }
}

fn centered_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.14).max(24.0));
        egui::Frame::new()
            .fill(theme::RAIL)
            .stroke(egui::Stroke::new(1.0, theme::EDGE))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(24))
            .show(ui, |ui| {
                ui.set_max_width(540.0);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), add);
            });
    });
}

fn step(ui: &mut egui::Ui, n: u32, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("{n}.")).strong().color(TEXT));
        ui.label(RichText::new(text).color(TEXT));
    });
}

/// Selectable code line with a copy button.
fn code_line(ui: &mut egui::Ui, code: &str) {
    ui.horizontal(|ui| {
        egui::Frame::new()
            .fill(theme::FIELD)
            .corner_radius(egui::CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(code).monospace().color(TEXT)).selectable(true));
            });
        if ui.small_button(t!("button-copy")).clicked() {
            ui.ctx().copy_text(code.to_string());
        }
    });
}

impl eframe::App for DesktopApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain();
        self.periodic();
        self.shortcuts(&ctx);

        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(theme::RAIL)
                    .inner_margin(egui::Margin::symmetric(10, 2)),
            )
            .show(ui, |ui| self.draw_status(ui));
        egui::Panel::left("servers")
            .resizable(true)
            .default_size(270.0)
            .min_size(200.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::RAIL)
                    .inner_margin(egui::Margin::symmetric(10, 4)),
            )
            .show(ui, |ui| {
                self.draw_sidebar(ui);
                // a mouse click in the rail (expand, switch session) gives the keyboard back
                // to the terminal; keyboard use of the rail (Ctrl+Shift+E) stays in the rail
                if ui.input(|i| i.pointer.any_click()) && ui.ui_contains_pointer() && self.active.is_some() {
                    self.focus_terminal = true;
                }
            });
        // side panels go before the central panel, or they get no space
        if self.cfg.ai.enabled && self.ai_panel_open && self.active.is_some() {
            egui::Panel::right("ai-copilot")
                .resizable(true)
                .default_size(360.0)
                .min_size(240.0)
                .frame(
                    egui::Frame::new()
                        .fill(theme::RAIL)
                        .inner_margin(egui::Margin::symmetric(10, 4)),
                )
                .show(ui, |ui| self.draw_ai_panel(ui));
        }
        if self.cfg.ai.enabled && self.diagnosis_open && self.active.is_some() {
            egui::Panel::right("ai-diagnosis")
                .resizable(true)
                .default_size(360.0)
                .min_size(240.0)
                .frame(
                    egui::Frame::new()
                        .fill(theme::RAIL)
                        .inner_margin(egui::Margin::symmetric(10, 4)),
                )
                .show(ui, |ui| self.draw_diagnosis_panel(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(term::BG).inner_margin(egui::Margin::same(4)))
            .show(ui, |ui| self.draw_central(ui));
        self.draw_dialog(&ctx);
        if self.help_open {
            self.draw_help(&ctx);
        }

        // periodic refreshes, countdowns and notices expiring
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}
