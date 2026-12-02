//! Atualização do cliente: `tmuxlive update` e verificação automática
//! (no máximo uma vez por dia) quando a TUI abre.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use tmuxlive_update::{Outcome, Program, Updater};

use crate::config;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);

/// Auto-update ligado? Desliga com `auto_update = false` no client.toml ou
/// com a variável `TMUXLIVE_NO_AUTO_UPDATE`.
pub fn auto_enabled() -> bool {
    std::env::var_os("TMUXLIVE_NO_AUTO_UPDATE").is_none()
        && config::load().ok().and_then(|c| c.auto_update) != Some(false)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Registra a verificação e diz se já passou um dia desde a anterior.
fn due() -> bool {
    let Some(dir) = dirs::cache_dir().map(|d| d.join("tmuxlive")) else {
        return true;
    };
    let file = dir.join("last-update-check");
    let last: u64 = std::fs::read_to_string(&file)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    if now().saturating_sub(last) < CHECK_EVERY.as_secs() {
        return false;
    }
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&file, now().to_string());
    true
}

/// Verificação em segundo plano da TUI. Devolve um aviso para exibir, se houver.
/// Erros (sem internet, GitHub fora do ar...) são ignorados em silêncio.
pub async fn background() -> Option<String> {
    if !auto_enabled() || !due() {
        return None;
    }
    match Updater::new(Program::Client, VERSION).ok()?.run().await.ok()? {
        Outcome::UpToDate(_) => None,
        Outcome::Updated { to, .. } => Some(format!("⬆ atualizado para {to} — vale na próxima execução")),
        Outcome::Available { version, hint, .. } => Some(format!("⬆ versão {version} disponível: {hint}")),
    }
}

/// `tmuxlive update`.
pub async fn update_now() -> Result<()> {
    let updater = Updater::new(Program::Client, VERSION)?;
    println!("versão instalada: {}", updater.current());
    match updater.run().await? {
        Outcome::UpToDate(v) => println!("tmuxlive {v} já é a versão mais recente"),
        Outcome::Updated { from, to } => println!("tmuxlive atualizado de {from} para {to}"),
        Outcome::Available { version, method, hint } => println!(
            "nova versão {version} disponível. Este tmuxlive foi instalado como {}; atualize com:\n  {hint}",
            method.label()
        ),
    }
    Ok(())
}
