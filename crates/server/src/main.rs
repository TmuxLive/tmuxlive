mod api;
mod auth;
mod terminal;
mod tmux;
mod updater;

use std::{io::Read, net::SocketAddr, path::Path, sync::Arc, time::Duration};

use axum::Router;
use clap::{Parser, Subcommand, builder::BoolishValueParser};
use tracing_subscriber::EnvFilter;

/// Servidor TmuxLive — expõe o tmux desta máquina para o cliente `tmuxlive`.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    #[command(subcommand)]
    cmd: Option<Cmd>,

    /// Endereço de escuta. Mantenha em 127.0.0.1 e exponha via Cloudflare Tunnel, proxy reverso com TLS ou túnel SSH.
    #[arg(long, env = "TMUXLIVE_BIND", default_value = "127.0.0.1:7681")]
    bind: SocketAddr,

    /// Token de acesso. Se omitido, um token aleatório é gerado e exibido no log.
    #[arg(long, env = "TMUXLIVE_TOKEN", hide_env_values = true)]
    token: Option<String>,

    /// Arquivo com o token (alternativa a --token, útil com systemd). Se não
    /// existir, um token aleatório é gerado e gravado nele (permissão 600).
    #[arg(long, env = "TMUXLIVE_TOKEN_FILE")]
    token_file: Option<std::path::PathBuf>,

    /// Caminho do socket do servidor tmux (equivale a `tmux -S`). Padrão: o socket padrão do usuário.
    #[arg(long, env = "TMUXLIVE_SOCKET")]
    socket: Option<String>,

    /// Desliga a proteção contra `exit`. Por padrão, `exit` no último shell de
    /// uma sessão reinicia o shell em vez de destruir a sessão.
    #[arg(long, env = "TMUXLIVE_NO_EXIT_GUARD", value_parser = BoolishValueParser::new())]
    no_exit_guard: bool,

    /// Binário do tmux.
    #[arg(long, env = "TMUXLIVE_TMUX_BIN", default_value = "tmux")]
    tmux_bin: String,

    /// Desliga a verificação/instalação automática de atualizações.
    #[arg(long, env = "TMUXLIVE_NO_AUTO_UPDATE", value_parser = BoolishValueParser::new())]
    no_auto_update: bool,

    /// Intervalo, em horas, entre verificações de atualização.
    #[arg(long, env = "TMUXLIVE_UPDATE_INTERVAL_HOURS", default_value_t = 6, value_parser = clap::value_parser!(u64).range(1..))]
    update_interval_hours: u64,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Verifica e instala agora a versão mais recente (assinada).
    Update,
}

#[derive(Clone)]
pub struct AppState {
    pub tmux: tmux::Tmux,
    pub token: Arc<str>,
    pub activity: updater::Activity,
}

fn random_token() -> anyhow::Result<String> {
    let mut buf = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn resolve_token(args: &Args) -> anyhow::Result<String> {
    let token = match (&args.token, &args.token_file) {
        (Some(t), _) => t.trim().to_string(),
        (None, Some(path)) if !path.exists() => create_token_file(path)?,
        (None, Some(path)) => std::fs::read_to_string(path)?.trim().to_string(),
        (None, None) => {
            let t = random_token()?;
            tracing::warn!("nenhum token configurado; token gerado para esta execução: {t}");
            return Ok(t);
        }
    };
    anyhow::ensure!(token.len() >= 16, "o token deve ter pelo menos 16 caracteres");
    anyhow::ensure!(
        token.chars().all(|c| c.is_ascii_graphic() && c != ';' && c != ','),
        "o token deve conter apenas caracteres ASCII visíveis (sem ';' ou ',')"
    );
    Ok(token)
}

/// Gera um token e o grava em `path` com permissão 600.
fn create_token_file(path: &Path) -> anyhow::Result<String> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let token = random_token()?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(format!("{token}\n").as_bytes())?;
    tracing::info!("token de acesso gerado em {}", path.display());
    Ok(token)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "tmuxlive=info".into()))
        .init();

    let args = Args::parse();
    if let Some(Cmd::Update) = args.cmd {
        return updater::update_now().await;
    }

    let token = resolve_token(&args)?;
    let tmux = tmux::Tmux::new(args.tmux_bin.clone(), args.socket.clone(), !args.no_exit_guard);

    match tmux.version().await {
        Ok(v) => tracing::info!("usando {v}"),
        Err(e) => tracing::warn!("tmux não encontrado ({e}); a API retornará erros até ele estar disponível"),
    }

    tmux.ensure_exit_guard(true).await;
    let activity = updater::Activity::default();
    let state = AppState {
        tmux,
        token: token.into(),
        activity: activity.clone(),
    };

    let restarter = updater::Restarter::new(activity)?;
    restarter.clone().watch_binary();
    if args.no_auto_update {
        tracing::info!("auto-update desligado");
    } else {
        restarter.auto_update(Duration::from_secs(args.update_interval_hours * 3600));
    }

    let app = Router::new().merge(api::router(state.clone())).with_state(state);

    let listener = tokio::net::TcpListener::bind(args.bind).await?;
    tracing::info!("tmuxlive-server {} ouvindo em http://{}", updater::VERSION, args.bind);
    if !args.bind.ip().is_loopback() {
        tracing::warn!(
            "escutando em interface pública: use HTTPS (proxy reverso) para não trafegar o token em texto puro"
        );
    }

    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_with_env(var: &str, value: &str) -> Args {
        // SAFETY: só este teste lê/escreve variáveis TMUXLIVE_* do processo.
        unsafe { std::env::set_var(var, value) };
        let args = Args::try_parse_from(["tmuxlive-server"]).unwrap();
        unsafe { std::env::remove_var(var) };
        args
    }

    #[test]
    fn boolish_env_flags() {
        for v in ["1", "true", "yes", "on"] {
            assert!(parse_with_env("TMUXLIVE_NO_AUTO_UPDATE", v).no_auto_update, "{v}");
        }
        for v in ["0", "false", "no", "off"] {
            assert!(!parse_with_env("TMUXLIVE_NO_AUTO_UPDATE", v).no_auto_update, "{v}");
        }
        assert!(parse_with_env("TMUXLIVE_NO_EXIT_GUARD", "1").no_exit_guard);
        assert!(
            Args::try_parse_from(["tmuxlive-server", "--no-auto-update"])
                .unwrap()
                .no_auto_update
        );
    }
}
