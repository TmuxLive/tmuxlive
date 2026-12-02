mod api;
mod auth;
mod terminal;
mod tmux;

use std::{io::Read, net::SocketAddr, sync::Arc};

use axum::Router;
use clap::Parser;
use tracing_subscriber::EnvFilter;

/// Servidor TmuxLive — expõe o tmux desta máquina para o cliente `tmuxlive`.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    /// Endereço de escuta. Mantenha em 127.0.0.1 e exponha via proxy reverso com TLS ou túnel SSH.
    #[arg(long, env = "TMUXLIVE_BIND", default_value = "127.0.0.1:7681")]
    bind: SocketAddr,

    /// Token de acesso. Se omitido, um token aleatório é gerado e exibido no log.
    #[arg(long, env = "TMUXLIVE_TOKEN", hide_env_values = true)]
    token: Option<String>,

    /// Arquivo contendo o token (alternativa a --token, útil com systemd).
    #[arg(long, env = "TMUXLIVE_TOKEN_FILE")]
    token_file: Option<std::path::PathBuf>,

    /// Caminho do socket do servidor tmux (equivale a `tmux -S`). Padrão: o socket padrão do usuário.
    #[arg(long, env = "TMUXLIVE_SOCKET")]
    socket: Option<String>,

    /// Desliga a proteção contra `exit`. Por padrão, `exit` no último shell de
    /// uma sessão reinicia o shell em vez de destruir a sessão.
    #[arg(long, env = "TMUXLIVE_NO_EXIT_GUARD")]
    no_exit_guard: bool,

    /// Binário do tmux.
    #[arg(long, env = "TMUXLIVE_TMUX_BIN", default_value = "tmux")]
    tmux_bin: String,
}

#[derive(Clone)]
pub struct AppState {
    pub tmux: tmux::Tmux,
    pub token: Arc<str>,
}

fn random_token() -> anyhow::Result<String> {
    let mut buf = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn resolve_token(args: &Args) -> anyhow::Result<String> {
    let token = match (&args.token, &args.token_file) {
        (Some(t), _) => t.trim().to_string(),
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

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "tmuxlive=info".into()))
        .init();

    let args = Args::parse();
    let token = resolve_token(&args)?;
    let tmux = tmux::Tmux::new(args.tmux_bin.clone(), args.socket.clone(), !args.no_exit_guard);

    match tmux.version().await {
        Ok(v) => tracing::info!("usando {v}"),
        Err(e) => tracing::warn!("tmux não encontrado ({e}); a API retornará erros até ele estar disponível"),
    }

    tmux.ensure_exit_guard(true).await;
    let state = AppState {
        tmux,
        token: token.into(),
    };

    let app = Router::new().merge(api::router(state.clone())).with_state(state);

    let listener = tokio::net::TcpListener::bind(args.bind).await?;
    tracing::info!("tmuxlive-server ouvindo em http://{}", args.bind);
    if !args.bind.ip().is_loopback() {
        tracing::warn!(
            "escutando em interface pública: use HTTPS (proxy reverso) para não trafegar o token em texto puro"
        );
    }

    axum::serve(listener, app).await?;
    Ok(())
}
