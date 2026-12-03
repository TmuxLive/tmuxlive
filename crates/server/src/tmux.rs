//! Wrapper assíncrono sobre o binário `tmux`.
//!
//! Todos os comandos são executados sem shell intermediário (argumentos passados
//! diretamente ao processo), e os alvos usam os IDs únicos do tmux
//! (`$sessão`, `@janela`, `%painel`), nunca nomes digitados pelo usuário.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use tmuxlive_proto::{Pane, Session, TreeSession, TreeWindow, Window};

use tokio::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum TmuxError {
    #[error("entrada inválida: {0}")]
    Invalid(String),
    #[error("não encontrado: {0}")]
    NotFound(String),
    #[error("tmux falhou: {0}")]
    Command(String),
    #[error("falha ao executar tmux: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, TmuxError>;

#[derive(Clone, Debug)]
pub struct Tmux {
    bin: String,
    socket: Option<String>,
    /// Proteção contra `exit` (ver [`Tmux::ensure_exit_guard`]); guarda o
    /// instante (unix, s) da última aplicação. `None` = desligada.
    exit_guard: Option<Arc<AtomicU64>>,
}

/// Intervalo mínimo entre reaplicações periódicas da proteção.
const GUARD_EVERY_SECS: u64 = 30;

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Shell usado ao reiniciar o último painel. Só aceitamos caminhos simples,
/// pois o valor é embutido no comando do hook do tmux.
fn safe_shell(shell: &str) -> &str {
    let ok = shell.starts_with('/') && shell.chars().all(|c| c.is_ascii_alphanumeric() || "/._+-".contains(c));
    if ok { shell } else { "/bin/sh" }
}

/// Hook `pane-died`: se o painel que morreu é o último da sessão (1 janela com
/// 1 painel), reinicia um shell de login nele; senão, fecha o painel como o
/// tmux faria normalmente.
fn guard_hook(shell: &str) -> String {
    format!(
        "if-shell -F '#{{&&:#{{==:#{{window_panes}},1}},#{{==:#{{session_windows}},1}}}}' \"respawn-pane -k '{}' -l\" 'kill-pane'",
        safe_shell(shell)
    )
}

const SESSION_FMT: &str = "#{session_id}\t#{session_windows}\t#{session_attached}\t#{session_created}\t#{session_name}";
const WINDOW_FMT: &str =
    "#{window_id}\t#{session_id}\t#{window_index}\t#{window_panes}\t#{window_active}\t#{window_layout}\t#{window_name}";
const PANE_FMT: &str = "#{pane_id}\t#{window_id}\t#{session_id}\t#{pane_index}\t#{pane_active}\t#{pane_width}\t#{pane_height}\t#{pane_pid}\t#{pane_dead}\t#{pane_current_path}\t#{pane_current_command}";

/// Valida nomes de sessão/janela: sem caracteres de controle, sem `:` ou `.`
/// (que o tmux interpreta como separadores de alvo).
pub fn validate_name(name: &str) -> Result<()> {
    let len = name.chars().count();
    if len == 0 || len > 64 {
        return Err(TmuxError::Invalid("o nome deve ter entre 1 e 64 caracteres".into()));
    }
    if name.chars().any(|c| c.is_control() || c == ':' || c == '.') {
        return Err(TmuxError::Invalid(
            "o nome não pode conter ':', '.' ou caracteres de controle".into(),
        ));
    }
    Ok(())
}

fn validate_cwd(cwd: &str) -> Result<()> {
    if !cwd.starts_with('/') || cwd.chars().any(char::is_control) {
        return Err(TmuxError::Invalid("cwd deve ser um caminho absoluto".into()));
    }
    Ok(())
}

fn parse_id(s: &str, prefix: char) -> Result<u32> {
    s.strip_prefix(prefix)
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| TmuxError::Command(format!("id inesperado do tmux: {s:?}")))
}

fn num(s: &str) -> u32 {
    s.parse().unwrap_or(0)
}

fn fields<const N: usize>(line: &str) -> Option<[&str; N]> {
    let mut it = line.splitn(N, '\t');
    let mut out = [""; N];
    for slot in out.iter_mut() {
        *slot = it.next()?;
    }
    Some(out)
}

fn is_no_server(err: &str) -> bool {
    err.contains("no server running") || err.contains("error connecting to")
}

impl Tmux {
    pub fn new(bin: String, socket: Option<String>, exit_guard: bool) -> Self {
        Self {
            bin,
            socket,
            exit_guard: exit_guard.then(|| Arc::new(AtomicU64::new(0))),
        }
    }

    /// Impede que `exit` no último shell destrua a sessão: liga
    /// `remain-on-exit` e instala o hook `pane-died` (ver [`guard_hook`]).
    /// As opções globais somem quando o servidor tmux encerra, por isso isso é
    /// reaplicado ao criar/anexar sessões e periodicamente.
    pub async fn ensure_exit_guard(&self, force: bool) {
        let Some(last) = &self.exit_guard else { return };
        let now = now_secs();
        if !force && now.saturating_sub(last.load(Ordering::Relaxed)) < GUARD_EVERY_SECS {
            return;
        }
        let shell = match self.run(&["show-options", "-gv", "default-shell"]).await {
            Ok(s) => s.trim().to_string(),
            Err(_) => return, // servidor tmux não está rodando: nada a proteger
        };
        let hook = guard_hook(&shell);
        let res = self
            .run(&[
                "set-option",
                "-g",
                "remain-on-exit",
                "on",
                ";",
                "set-hook",
                "-g",
                "pane-died",
                &hook,
            ])
            .await;
        match res {
            Ok(_) => last.store(now, Ordering::Relaxed),
            Err(e) => tracing::warn!("não foi possível aplicar a proteção contra exit: {e}"),
        }
    }

    /// Binário e argumentos globais (ex.: `-S socket`), para quem precisa
    /// lançar o tmux por conta própria (ex.: o anexo via PTY).
    pub fn base_command(&self) -> (String, Vec<String>) {
        let mut args = Vec::new();
        if let Some(s) = &self.socket {
            args.push("-S".to_string());
            args.push(s.clone());
        }
        (self.bin.clone(), args)
    }

    async fn run(&self, args: &[&str]) -> Result<String> {
        let (bin, base) = self.base_command();
        let out = Command::new(bin)
            .args(base)
            .args(args)
            .env_remove("TMUX")
            .kill_on_drop(true)
            .output()
            .await?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if err.contains("can't find") || err.contains("not found") || is_no_server(&err) {
            Err(TmuxError::NotFound(err))
        } else {
            Err(TmuxError::Command(err))
        }
    }

    /// Como `run`, mas trata "servidor não está rodando" como saída vazia.
    async fn run_list(&self, args: &[&str]) -> Result<String> {
        match self.run(args).await {
            Err(TmuxError::NotFound(e)) if is_no_server(&e) => Ok(String::new()),
            other => other,
        }
    }

    pub async fn version(&self) -> Result<String> {
        Ok(self.run(&["-V"]).await?.trim().to_string())
    }

    // ---------- Sessões ----------

    pub async fn list_sessions(&self) -> Result<Vec<Session>> {
        let out = self.run_list(&["list-sessions", "-F", SESSION_FMT]).await?;
        out.lines()
            .filter_map(fields::<5>)
            .map(|[id, windows, attached, created, name]| {
                Ok(Session {
                    id: parse_id(id, '$')?,
                    name: name.to_string(),
                    windows: num(windows),
                    attached: num(attached),
                    created: created.parse().unwrap_or(0),
                })
            })
            .collect()
    }

    pub async fn has_session(&self, id: u32) -> bool {
        self.run(&["has-session", "-t", &format!("${id}")]).await.is_ok()
    }

    pub async fn new_session(&self, name: &str, cwd: Option<&str>, command: Option<&str>) -> Result<u32> {
        validate_name(name)?;
        let mut args = vec!["new-session", "-d", "-P", "-F", "#{session_id}", "-s", name];
        if let Some(c) = cwd {
            validate_cwd(c)?;
            args.extend(["-c", c]);
        }
        if let Some(cmd) = command.filter(|c| !c.trim().is_empty()) {
            args.push(cmd);
        }
        let id = parse_id(self.run(&args).await?.trim(), '$')?;
        self.ensure_exit_guard(true).await;
        Ok(id)
    }

    pub async fn rename_session(&self, id: u32, name: &str) -> Result<()> {
        validate_name(name)?;
        self.run(&["rename-session", "-t", &format!("${id}"), name]).await?;
        Ok(())
    }

    pub async fn kill_session(&self, id: u32) -> Result<()> {
        self.run(&["kill-session", "-t", &format!("${id}")]).await?;
        Ok(())
    }

    // ---------- Janelas ----------

    pub async fn list_windows(&self, session: Option<u32>) -> Result<Vec<Window>> {
        let target = session.map(|s| format!("${s}"));
        let mut args = vec!["list-windows", "-F", WINDOW_FMT];
        match &target {
            Some(t) => args.extend(["-t", t.as_str()]),
            None => args.push("-a"),
        }
        let out = if session.is_some() {
            self.run(&args).await?
        } else {
            self.run_list(&args).await?
        };
        out.lines()
            .filter_map(fields::<7>)
            .map(|[id, sid, index, panes, active, layout, name]| {
                Ok(Window {
                    id: parse_id(id, '@')?,
                    session_id: parse_id(sid, '$')?,
                    index: num(index),
                    name: name.to_string(),
                    panes: num(panes),
                    active: active == "1",
                    layout: layout.to_string(),
                })
            })
            .collect()
    }

    pub async fn new_window(
        &self,
        session: u32,
        name: Option<&str>,
        cwd: Option<&str>,
        command: Option<&str>,
    ) -> Result<u32> {
        let target = format!("${session}:");
        let mut args = vec!["new-window", "-P", "-F", "#{window_id}", "-t", &target];
        if let Some(n) = name {
            validate_name(n)?;
            args.extend(["-n", n]);
        }
        if let Some(c) = cwd {
            validate_cwd(c)?;
            args.extend(["-c", c]);
        }
        if let Some(cmd) = command.filter(|c| !c.trim().is_empty()) {
            args.push(cmd);
        }
        parse_id(self.run(&args).await?.trim(), '@')
    }

    pub async fn rename_window(&self, id: u32, name: &str) -> Result<()> {
        validate_name(name)?;
        self.run(&["rename-window", "-t", &format!("@{id}"), name]).await?;
        Ok(())
    }

    pub async fn select_window(&self, id: u32) -> Result<()> {
        self.run(&["select-window", "-t", &format!("@{id}")]).await?;
        Ok(())
    }

    pub async fn kill_window(&self, id: u32) -> Result<()> {
        self.run(&["kill-window", "-t", &format!("@{id}")]).await?;
        Ok(())
    }

    // ---------- Painéis ----------

    pub async fn list_panes(&self, window: Option<u32>) -> Result<Vec<Pane>> {
        let target = window.map(|w| format!("@{w}"));
        let mut args = vec!["list-panes", "-F", PANE_FMT];
        match &target {
            Some(t) => args.extend(["-t", t.as_str()]),
            None => args.push("-a"),
        }
        let out = if window.is_some() {
            self.run(&args).await?
        } else {
            self.run_list(&args).await?
        };
        out.lines()
            .filter_map(fields::<11>)
            .map(|[id, wid, sid, index, active, w, h, pid, dead, path, cmd]| {
                Ok(Pane {
                    id: parse_id(id, '%')?,
                    window_id: parse_id(wid, '@')?,
                    session_id: parse_id(sid, '$')?,
                    index: num(index),
                    active: active == "1",
                    width: num(w),
                    height: num(h),
                    pid: num(pid),
                    dead: dead == "1",
                    current_path: path.to_string(),
                    current_command: cmd.to_string(),
                })
            })
            .collect()
    }

    pub async fn split_pane(
        &self,
        pane: u32,
        horizontal: bool,
        cwd: Option<&str>,
        command: Option<&str>,
    ) -> Result<u32> {
        let target = format!("%{pane}");
        let dir = if horizontal { "-h" } else { "-v" };
        let mut args = vec!["split-window", dir, "-P", "-F", "#{pane_id}", "-t", &target];
        if let Some(c) = cwd {
            validate_cwd(c)?;
            args.extend(["-c", c]);
        }
        if let Some(cmd) = command.filter(|c| !c.trim().is_empty()) {
            args.push(cmd);
        }
        parse_id(self.run(&args).await?.trim(), '%')
    }

    pub async fn select_pane(&self, id: u32) -> Result<()> {
        self.run(&["select-pane", "-t", &format!("%{id}")]).await?;
        Ok(())
    }

    pub async fn zoom_pane(&self, id: u32) -> Result<()> {
        self.run(&["resize-pane", "-Z", "-t", &format!("%{id}")]).await?;
        Ok(())
    }

    /// Rola o histórico do painel pelo copy-mode do tmux (`-e`: sai sozinho ao
    /// voltar ao fim), funcionando mesmo sem `mouse on`.
    pub async fn scroll_pane(&self, id: u32, lines: i32) -> Result<()> {
        let target = format!("%{id}");
        let n = lines.unsigned_abs().clamp(1, 500).to_string();
        if lines > 0 {
            self.run(&["copy-mode", "-e", "-t", &target]).await?;
            self.run(&["send-keys", "-t", &target, "-X", "-N", &n, "scroll-up"])
                .await?;
        } else if lines < 0 {
            // fora do copy-mode não há o que rolar para baixo: não é erro
            let _ = self
                .run(&["send-keys", "-t", &target, "-X", "-N", &n, "scroll-down"])
                .await;
        }
        Ok(())
    }

    pub async fn kill_pane(&self, id: u32) -> Result<()> {
        self.run(&["kill-pane", "-t", &format!("%{id}")]).await?;
        Ok(())
    }

    /// Envia texto ao painel. Com `literal`, o texto é digitado tal qual;
    /// sem ele, é interpretado como nomes de teclas do tmux (ex.: `C-c`).
    pub async fn send_keys(&self, id: u32, keys: &str, literal: bool, enter: bool) -> Result<()> {
        let target = format!("%{id}");
        if !keys.is_empty() {
            let mut args = vec!["send-keys", "-t", &target];
            if literal {
                args.push("-l");
            }
            args.extend(["--", keys]);
            self.run(&args).await?;
        }
        if enter {
            self.run(&["send-keys", "-t", &target, "Enter"]).await?;
        }
        Ok(())
    }

    /// Captura o conteúdo visível + `lines` linhas de histórico.
    pub async fn capture_pane(&self, id: u32, lines: u32, escapes: bool) -> Result<String> {
        let start = format!("-{}", lines.min(50_000));
        let target = format!("%{id}");
        let mut args = vec!["capture-pane", "-p", "-J", "-t", &target, "-S", &start];
        if escapes {
            args.push("-e");
        }
        self.run(&args).await
    }

    // ---------- Visão geral ----------

    pub async fn tree(&self) -> Result<Vec<TreeSession>> {
        self.ensure_exit_guard(false).await;
        let (sessions, windows, panes) =
            tokio::try_join!(self.list_sessions(), self.list_windows(None), self.list_panes(None))?;
        let mut tree: Vec<TreeSession> = sessions
            .into_iter()
            .map(|s| TreeSession {
                session: s,
                window_list: Vec::new(),
            })
            .collect();
        for w in windows {
            if let Some(ts) = tree.iter_mut().find(|t| t.session.id == w.session_id) {
                ts.window_list.push(TreeWindow {
                    window: w,
                    pane_list: Vec::new(),
                });
            }
        }
        for p in panes {
            if let Some(tw) = tree
                .iter_mut()
                .flat_map(|t| t.window_list.iter_mut())
                .find(|w| w.window.id == p.window_id)
            {
                tw.pane_list.push(p);
            }
        }
        for ts in &mut tree {
            ts.window_list.sort_by_key(|w| w.window.index);
            for tw in &mut ts.window_list {
                tw.pane_list.sort_by_key(|p| p.index);
            }
        }
        tree.sort_by(|a, b| a.session.name.cmp(&b.session.name));
        Ok(tree)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(validate_name("dev").is_ok());
        assert!(validate_name("meu projeto").is_ok());
        assert!(validate_name("").is_err());
        assert!(validate_name("a:b").is_err());
        assert!(validate_name("a.b").is_err());
        assert!(validate_name("a\nb").is_err());
        assert!(validate_name(&"x".repeat(65)).is_err());
    }

    #[test]
    fn guard() {
        assert_eq!(safe_shell("/usr/bin/fish"), "/usr/bin/fish");
        assert_eq!(safe_shell("/bin/sh'; rm -rf ~"), "/bin/sh");
        assert_eq!(safe_shell("fish"), "/bin/sh");
        let h = guard_hook("/bin/bash");
        assert!(h.starts_with("if-shell -F '#{&&:#{==:#{window_panes},1},#{==:#{session_windows},1}}'"));
        assert!(h.ends_with(r#""respawn-pane -k '/bin/bash' -l" 'kill-pane'"#));
    }

    #[test]
    fn parsing() {
        assert_eq!(parse_id("$12", '$').unwrap(), 12);
        assert!(parse_id("@12", '$').is_err());
        assert_eq!(fields::<3>("a\tb\tc\td"), Some(["a", "b", "c\td"]));
        assert_eq!(fields::<3>("a\tb"), None);
    }
}
