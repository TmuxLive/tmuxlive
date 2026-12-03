mod api;
mod auth;
mod terminal;
mod tmux;
mod updater;

use std::{io::Read, net::SocketAddr, path::Path, sync::Arc, time::Duration};

use axum::Router;
use clap::{Parser, Subcommand, builder::BoolishValueParser};
use tracing_subscriber::EnvFilter;

/// TmuxLive server: exposes this machine's tmux to the `tmuxlive` app.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    #[command(subcommand)]
    cmd: Option<Cmd>,

    /// Listen address. Keep it on 127.0.0.1 and expose it through a Cloudflare Tunnel, a TLS reverse proxy or an SSH tunnel.
    #[arg(long, env = "TMUXLIVE_BIND", default_value = "127.0.0.1:7681")]
    bind: SocketAddr,

    /// Access token. If omitted, a random token is generated and shown in the log.
    #[arg(long, env = "TMUXLIVE_TOKEN", hide_env_values = true)]
    token: Option<String>,

    /// File holding the token (alternative to --token, handy with systemd). If it
    /// does not exist, a random token is generated and written to it (mode 600).
    #[arg(long, env = "TMUXLIVE_TOKEN_FILE")]
    token_file: Option<std::path::PathBuf>,

    /// Path of the tmux server socket (same as `tmux -S`). Default: the user's default socket.
    #[arg(long, env = "TMUXLIVE_SOCKET")]
    socket: Option<String>,

    /// Turns off the `exit` guard. By default, `exit` in a session's last shell
    /// restarts the shell instead of destroying the session.
    #[arg(long, env = "TMUXLIVE_NO_EXIT_GUARD", value_parser = BoolishValueParser::new())]
    no_exit_guard: bool,

    /// tmux binary.
    #[arg(long, env = "TMUXLIVE_TMUX_BIN", default_value = "tmux")]
    tmux_bin: String,

    /// Turns off automatic update checks and installs.
    #[arg(long, env = "TMUXLIVE_NO_AUTO_UPDATE", value_parser = BoolishValueParser::new())]
    no_auto_update: bool,

    /// Interval, in hours, between update checks.
    #[arg(long, env = "TMUXLIVE_UPDATE_INTERVAL_HOURS", default_value_t = 6, value_parser = clap::value_parser!(u64).range(1..))]
    update_interval_hours: u64,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Checks for and installs the latest (signed) version now.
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
            tracing::warn!("no token configured; token generated for this run: {t}");
            return Ok(t);
        }
    };
    anyhow::ensure!(token.len() >= 16, "the token must have at least 16 characters");
    anyhow::ensure!(
        token.chars().all(|c| c.is_ascii_graphic() && c != ';' && c != ','),
        "the token must contain only visible ASCII characters (no ';' or ',')"
    );
    Ok(token)
}

/// Generates a token and writes it to `path` with mode 600.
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
    tracing::info!("access token generated in {}", path.display());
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
        Err(e) => tracing::warn!("tmux not found ({e}); the API will return errors until it is available"),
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
    tracing::info!("tmuxlive-server {} listening on http://{}", updater::VERSION, args.bind);
    if !args.bind.ip().is_loopback() {
        tracing::warn!(
            "listening on a public interface: use HTTPS (reverse proxy) so the token does not travel in plain text"
        );
    }

    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_with_env(var: &str, value: &str) -> Args {
        // SAFETY: only this test reads/writes the process's TMUXLIVE_* variables.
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
