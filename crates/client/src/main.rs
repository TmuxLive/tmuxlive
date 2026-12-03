mod api;
mod attach;
mod config;
mod live;
mod tui;
mod update;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use tmuxlive_proto::{Keys, NewSession, NewWindow, Split, TreeSession};

use crate::{
    api::{CfAccess, Client},
    attach::Ended,
};

/// Cliente TmuxLive: gerencie o tmux da sua VPS pelo terminal.
///
/// Sem subcomando, abre a interface interativa (TUI).
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// URL do servidor (ex.: https://tmux.seudominio.com). Padrão: a salva por `login`.
    #[arg(long, global = true, env = "TMUXLIVE_URL")]
    url: Option<String>,

    /// Token de acesso. Padrão: o salvo por `login`.
    #[arg(long, global = true, env = "TMUXLIVE_TOKEN", hide_env_values = true)]
    token: Option<String>,

    /// Client ID do service token do Cloudflare Access (servidor atrás de um
    /// Cloudflare Tunnel protegido por Access). Padrão: o salvo por `login`.
    #[arg(long, global = true, env = "TMUXLIVE_CF_ACCESS_CLIENT_ID")]
    cf_access_client_id: Option<String>,

    /// Client Secret do service token do Cloudflare Access. Em `login`, é
    /// pedido no terminal se só o Client ID for informado.
    #[arg(
        long,
        global = true,
        env = "TMUXLIVE_CF_ACCESS_CLIENT_SECRET",
        hide_env_values = true
    )]
    cf_access_client_secret: Option<String>,

    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Salva URL e token (e o service token do Cloudflare Access, se dado) em
    /// client.toml, após testar a conexão.
    Login {
        /// URL do servidor.
        server: String,
    },
    /// Mostra versões do servidor e do tmux remoto.
    Info,
    /// Verifica e instala a versão mais recente do tmuxlive (assinada).
    Update,
    /// Lista sessões, janelas e painéis.
    #[command(alias = "list")]
    Ls,
    /// Cria uma sessão e entra nela (use -d para não entrar).
    New {
        name: String,
        /// Diretório inicial.
        #[arg(short = 'c', long)]
        cwd: Option<String>,
        /// Não entrar na sessão após criá-la.
        #[arg(short, long)]
        detached: bool,
        /// Comando a executar no lugar do shell.
        #[arg(last = true)]
        command: Vec<String>,
    },
    /// Entra numa sessão (nome ou $id). Saia com o detach do tmux (Ctrl-b d).
    #[command(alias = "a")]
    Attach { session: String },
    /// Encerra uma sessão.
    Kill { session: String },
    /// Renomeia uma sessão.
    Rename { session: String, name: String },
    /// Cria uma janela na sessão.
    Neww {
        session: String,
        #[arg(short, long)]
        name: Option<String>,
        #[arg(short = 'c', long)]
        cwd: Option<String>,
        #[arg(last = true)]
        command: Vec<String>,
    },
    /// Renomeia uma janela (@id).
    Renamew { window: String, name: String },
    /// Fecha uma janela (@id).
    Killw { window: String },
    /// Divide um painel (%id). Padrão: em cima/embaixo; -H para lado a lado.
    Split {
        pane: String,
        #[arg(short = 'H', long)]
        horizontal: bool,
        #[arg(short = 'c', long)]
        cwd: Option<String>,
        #[arg(last = true)]
        command: Vec<String>,
    },
    /// Fecha um painel (%id).
    Killp { pane: String },
    /// Envia texto a um painel (%id) sem entrar na sessão.
    Send {
        pane: String,
        /// Texto a digitar.
        text: Vec<String>,
        /// Pressiona Enter ao final.
        #[arg(short, long)]
        enter: bool,
        /// Interpreta o texto como nomes de teclas do tmux (ex.: C-c).
        #[arg(short, long)]
        keys: bool,
    },
    /// Imprime o conteúdo de um painel (%id).
    Capture {
        pane: String,
        /// Linhas de histórico além da tela visível.
        #[arg(short = 'n', long, default_value_t = 0)]
        lines: u32,
        /// Mantém cores (sequências ANSI).
        #[arg(short, long)]
        escapes: bool,
    },
}

/// Aceita `@5`/`%7`/`5`.
fn parse_id(s: &str, prefix: char) -> Result<u32> {
    s.strip_prefix(prefix)
        .unwrap_or(s)
        .parse()
        .map_err(|_| anyhow!("id inválido: {s:?} (esperado algo como {prefix}3)"))
}

/// Sessão por `$id`, nome exato ou número.
fn resolve_session(tree: &[TreeSession], target: &str) -> Result<u32> {
    if let Some(id) = target.strip_prefix('$') {
        return id.parse().map_err(|_| anyhow!("id de sessão inválido: {target}"));
    }
    if let Some(s) = tree.iter().find(|s| s.session.name == target) {
        return Ok(s.session.id);
    }
    if let Ok(id) = target.parse::<u32>()
        && tree.iter().any(|s| s.session.id == id)
    {
        return Ok(id);
    }
    bail!("sessão não encontrada: {target}")
}

fn joined(cmd: Vec<String>) -> Option<String> {
    (!cmd.is_empty()).then(|| cmd.join(" "))
}

fn make_client(cli: &Cli) -> Result<(Client, String)> {
    let cfg = config::load()?;
    let url = cli
        .url
        .clone()
        .or(cfg.url)
        .context("servidor não configurado: rode `tmuxlive login <url>` ou use --url")?;
    let token = cli
        .token
        .clone()
        .or(cfg.token)
        .context("token não configurado: rode `tmuxlive login <url>` ou use --token")?;
    let access = cf_access(
        cli.cf_access_client_id.clone().or(cfg.cf_access_client_id),
        cli.cf_access_client_secret.clone().or(cfg.cf_access_client_secret),
    )?;
    Ok((Client::new(&url, token, access)?, url))
}

fn cf_access(id: Option<String>, secret: Option<String>) -> Result<Option<CfAccess>> {
    match (id, secret) {
        (None, None) => Ok(None),
        (Some(client_id), Some(client_secret)) => Ok(Some(CfAccess {
            client_id,
            client_secret,
        })),
        _ => bail!("o service token do Cloudflare Access precisa do Client ID e do Client Secret"),
    }
}

fn print_tree(tree: &[TreeSession]) {
    if tree.is_empty() {
        println!("nenhuma sessão");
        return;
    }
    for s in tree {
        let att = if s.session.attached > 0 {
            format!(" ({} anexado(s))", s.session.attached)
        } else {
            String::new()
        };
        println!(
            "${:<4} {}: {} janela(s){att}",
            s.session.id, s.session.name, s.session.windows
        );
        for w in &s.window_list {
            let act = if w.window.active { " *" } else { "" };
            println!("  @{:<4} {}: {}{act}", w.window.id, w.window.index, w.window.name);
            for p in &w.pane_list {
                let act = if p.active { " *" } else { "" };
                println!(
                    "    %{:<4} {} {} [{}x{}]{act}",
                    p.id, p.current_command, p.current_path, p.width, p.height
                );
            }
        }
    }
}

async fn attach_and_report(client: &Client, sid: u32) -> Result<()> {
    if !client.is_secure() {
        eprintln!("aviso: conexão sem HTTPS — o token trafega em texto puro");
    }
    match attach::run(client, sid).await? {
        Ended::Detached => eprintln!("[desanexado]"),
        Ended::Lost(e) => bail!("conexão perdida: {e}"),
    }
    Ok(())
}

async fn login(cli: &Cli, server: String) -> Result<()> {
    let token = match &cli.token {
        Some(t) => t.clone(),
        None => rpassword::prompt_password("Token: ")?,
    };
    let token = token.trim().to_string();
    let secret = match (&cli.cf_access_client_id, &cli.cf_access_client_secret) {
        (Some(_), None) => Some(rpassword::prompt_password("Cloudflare Access Client Secret: ")?),
        (_, s) => s.clone(),
    };
    let access = cf_access(cli.cf_access_client_id.clone(), secret)?;
    let client = Client::new(&server, token.clone(), access.clone())?;
    let info = client.info().await.context("não foi possível validar o token")?;
    let mut cfg = config::load().unwrap_or_default();
    cfg.url = Some(server.clone());
    cfg.token = Some(token);
    // o service token vale só para este servidor: sem as opções, limpa o anterior
    cfg.cf_access_client_id = access.as_ref().map(|a| a.client_id.trim().to_string());
    cfg.cf_access_client_secret = access.map(|a| a.client_secret.trim().to_string());
    let path = config::save(&cfg)?;
    println!("conectado a {server} ({}, servidor v{})", info.tmux, info.server);
    println!("configuração salva em {}", path.display());
    if !client.is_secure() {
        eprintln!("aviso: a URL não usa HTTPS — use túnel SSH ou um proxy com TLS");
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("erro: {e:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    match &cli.cmd {
        Some(Cmd::Login { server }) => return login(&cli, server.clone()).await,
        Some(Cmd::Update) => return update::update_now().await,
        _ => {}
    }
    let (c, url) = make_client(&cli)?;

    let Some(cmd) = cli.cmd else {
        return tui::run(c, &url).await;
    };

    match cmd {
        Cmd::Login { .. } | Cmd::Update => unreachable!(),
        Cmd::Info => {
            let i = c.info().await?;
            println!("servidor: {url} (v{})\ntmux:     {}", i.server, i.tmux);
        }
        Cmd::Ls => print_tree(&c.tree().await?),
        Cmd::New {
            name,
            cwd,
            detached,
            command,
        } => {
            let id = c
                .new_session(&NewSession {
                    name,
                    cwd,
                    command: joined(command),
                })
                .await?;
            if detached {
                println!("${id}");
            } else {
                attach_and_report(&c, id).await?;
            }
        }
        Cmd::Attach { session } => {
            let sid = resolve_session(&c.tree().await?, &session)?;
            attach_and_report(&c, sid).await?;
        }
        Cmd::Kill { session } => {
            let sid = resolve_session(&c.tree().await?, &session)?;
            c.kill_session(sid).await?;
        }
        Cmd::Rename { session, name } => {
            let sid = resolve_session(&c.tree().await?, &session)?;
            c.rename_session(sid, &name).await?;
        }
        Cmd::Neww {
            session,
            name,
            cwd,
            command,
        } => {
            let sid = resolve_session(&c.tree().await?, &session)?;
            let id = c
                .new_window(
                    sid,
                    &NewWindow {
                        name,
                        cwd,
                        command: joined(command),
                    },
                )
                .await?;
            println!("@{id}");
        }
        Cmd::Renamew { window, name } => c.rename_window(parse_id(&window, '@')?, &name).await?,
        Cmd::Killw { window } => c.kill_window(parse_id(&window, '@')?).await?,
        Cmd::Split {
            pane,
            horizontal,
            cwd,
            command,
        } => {
            let id = c
                .split(
                    parse_id(&pane, '%')?,
                    &Split {
                        horizontal,
                        cwd,
                        command: joined(command),
                    },
                )
                .await?;
            println!("%{id}");
        }
        Cmd::Killp { pane } => c.kill_pane(parse_id(&pane, '%')?).await?,
        Cmd::Send {
            pane,
            text,
            enter,
            keys,
        } => {
            let pid = parse_id(&pane, '%')?;
            c.send_keys(
                pid,
                &Keys {
                    keys: text.join(" "),
                    literal: !keys,
                    enter,
                },
            )
            .await?;
        }
        Cmd::Capture { pane, lines, escapes } => {
            print!("{}", c.capture(parse_id(&pane, '%')?, lines, escapes).await?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tmuxlive_proto::Session;

    fn sess(id: u32, name: &str) -> TreeSession {
        TreeSession {
            session: Session {
                id,
                name: name.into(),
                windows: 0,
                attached: 0,
                created: 0,
            },
            window_list: vec![],
        }
    }

    #[test]
    fn resolves_sessions() {
        let t = vec![sess(0, "dev"), sess(1, "5"), sess(5, "logs")];
        assert_eq!(resolve_session(&t, "dev").unwrap(), 0);
        assert_eq!(resolve_session(&t, "$5").unwrap(), 5);
        assert_eq!(resolve_session(&t, "5").unwrap(), 1); // nome tem prioridade sobre número
        assert_eq!(resolve_session(&t, "0").unwrap(), 0);
        assert!(resolve_session(&t, "nada").is_err());
    }

    #[test]
    fn parses_ids() {
        assert_eq!(parse_id("@5", '@').unwrap(), 5);
        assert_eq!(parse_id("7", '%').unwrap(), 7);
        assert!(parse_id("%x", '%').is_err());
    }
}
