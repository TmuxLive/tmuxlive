//! App updates: automatic check (at most once a day, on launch) and on
//! demand from the app's button.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use tmuxlive_update::{InstallMethod, Outcome, Program, Updater};

use crate::{config, t};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);

/// Is auto-update on? Turn it off with `auto_update = false` in client.toml
/// or with the `TMUXLIVE_NO_AUTO_UPDATE` variable.
pub fn auto_enabled() -> bool {
    !env_flag(std::env::var("TMUXLIVE_NO_AUTO_UPDATE").ok().as_deref())
        && config::load().ok().and_then(|c| c.auto_update) != Some(false)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Records the check and says whether a day has passed since the last one.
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

/// Background check on app launch. Returns a notice to show, if any.
/// Errors (no internet, GitHub down...) are ignored.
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

/// Check requested by the user: always queries and always reports the result.
pub async fn check_now() -> Result<String> {
    let outcome = Updater::new(Program::Client, VERSION)?.run().await?;
    Ok(describe(outcome))
}

fn describe(outcome: Outcome) -> String {
    match outcome {
        Outcome::UpToDate(v) => t!("update-up-to-date", version = v.to_string()),
        Outcome::Updated { to, .. } => t!("update-installed", version = to.to_string()),
        Outcome::Available { version, method, hint } => {
            // package manager commands are not translated; the rest is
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

/// Boolean variable value, as the server accepts it: `1`/`true`/`yes`/`on`
/// turn it on; missing, empty, `0`/`false`/`no`/`off` turn it off. Other
/// values count as on (whoever set the variable wanted updates off).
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
