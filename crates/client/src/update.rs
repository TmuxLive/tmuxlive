//! Atualização do app: verificação automática (no máximo uma vez por dia,
//! ao abrir) e sob demanda pelo botão do app.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use tmuxlive_update::{InstallMethod, Outcome, Program, Updater};

use crate::{config, t};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);

/// Auto-update ligado? Desliga com `auto_update = false` no client.toml ou
/// com a variável `TMUXLIVE_NO_AUTO_UPDATE`.
pub fn auto_enabled() -> bool {
    !env_flag(std::env::var("TMUXLIVE_NO_AUTO_UPDATE").ok().as_deref())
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

/// Verificação em segundo plano ao abrir o app. Devolve um aviso para exibir,
/// se houver. Erros (sem internet, GitHub fora do ar...) são ignorados.
pub async fn background() -> Option<String> {
    if !auto_enabled() || !due() {
        return None;
    }
    let outcome = Updater::new(Program::Client, VERSION).ok()?.run().await.ok()?;
    match outcome {
        Outcome::UpToDate(_) => None,
        other => Some(describe(other)),
    }
}

/// Verificação pedida pelo usuário: sempre consulta e sempre diz o resultado.
pub async fn check_now() -> Result<String> {
    let outcome = Updater::new(Program::Client, VERSION)?.run().await?;
    Ok(describe(outcome))
}

fn describe(outcome: Outcome) -> String {
    match outcome {
        Outcome::UpToDate(v) => t!("update-up-to-date", version = v.to_string()),
        Outcome::Updated { to, .. } => t!("update-installed", version = to.to_string()),
        Outcome::Available { version, method, hint } => {
            // os comandos do gerenciador não se traduzem; o resto sim
            let hint = match method {
                InstallMethod::Standalone => t!("update-hint-reopen"),
                _ => hint,
            };
            t!(
                "update-available",
                version = version.to_string(),
                method = method_label(method),
                hint = hint
            )
        }
    }
}

fn method_label(method: InstallMethod) -> String {
    match method {
        InstallMethod::Deb => t!("install-deb"),
        InstallMethod::Rpm => t!("install-rpm"),
        InstallMethod::Arch => t!("install-arch"),
        InstallMethod::Flatpak => t!("install-flatpak"),
        InstallMethod::Homebrew => t!("install-homebrew"),
        InstallMethod::Standalone => t!("install-standalone"),
    }
}

/// Valor de variável booleana como o servidor aceita: `1`/`true`/`yes`/`on`
/// ligam; ausente, vazio, `0`/`false`/`no`/`off` desligam. Outros valores
/// contam como ligado (quem definiu a variável quis desligar o update).
fn env_flag(v: Option<&str>) -> bool {
    match v.map(|s| s.trim().to_ascii_lowercase()) {
        None => false,
        Some(s) => !matches!(s.as_str(), "" | "0" | "false" | "no" | "off" | "n" | "f"),
    }
}

#[cfg(test)]
mod env_tests {
    use super::env_flag;

    #[test]
    fn parses_env_flag() {
        for v in ["1", "true", "YES", "on"] {
            assert!(env_flag(Some(v)), "{v}");
        }
        for v in ["0", "false", "no", "off", ""] {
            assert!(!env_flag(Some(v)), "{v}");
        }
        assert!(!env_flag(None));
    }
}
