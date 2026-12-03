//! Server auto-update and restart without killing the tmux sessions.
//!
//! - Standalone install (tar.gz): every `interval`, downloads and verifies the
//!   new release (see `tmuxlive-update`) and replaces its own binary.
//! - Package install (deb/rpm/AUR): only logs the update command; the package
//!   manager does the update.
//!
//! Either way, when the binary on disk changes, the server restarts itself
//! with `exec` (same PID, systemd-friendly) as soon as no terminals are open.
//! tmux sessions live in the tmux server, a separate process, and are not
//! affected.

use std::{
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use tmuxlive_update::{Outcome, Program, Updater};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Counts the open terminals (attach WebSockets).
#[derive(Clone, Default)]
pub struct Activity(Arc<AtomicUsize>);

pub struct ActiveGuard(Arc<AtomicUsize>);

impl Activity {
    pub fn enter(&self) -> ActiveGuard {
        self.0.fetch_add(1, Ordering::SeqCst);
        ActiveGuard(self.0.clone())
    }

    fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Identity of the executable file (changes when it is replaced).
fn fingerprint(path: &Path) -> Option<(u64, u64, i64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.dev(), m.ino(), m.mtime()))
}

#[derive(Clone)]
pub struct Restarter {
    exe: PathBuf,
    activity: Activity,
    pending: Arc<AtomicBool>,
}

impl Restarter {
    pub fn new(activity: Activity) -> anyhow::Result<Self> {
        Ok(Self {
            exe: std::env::current_exe()?.canonicalize()?,
            activity,
            pending: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Restarts (via `exec`) once no terminals are open.
    async fn restart_when_idle(&self, reason: &str) {
        if self.pending.swap(true, Ordering::SeqCst) {
            return; // already scheduled
        }
        tracing::info!("{reason}; the server will restart once no terminals are open");
        loop {
            let n = self.activity.count();
            if n == 0 {
                break;
            }
            tracing::info!("waiting for {n} open terminal(s) to close before restarting");
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        tracing::info!("restarting with the new binary: {}", self.exe.display());
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let err = std::process::Command::new(&self.exe).args(args).exec();
        tracing::error!("failed to restart ({err}); exiting so systemd restarts it");
        std::process::exit(1);
    }

    /// Watches the binary on disk and restarts when it is replaced
    /// (for example by `apt upgrade` or by auto-update).
    pub fn watch_binary(self) {
        tokio::spawn(async move {
            let start = fingerprint(&self.exe);
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let now = fingerprint(&self.exe);
                if now.is_some() && now != start {
                    self.restart_when_idle("the server binary was updated on disk").await;
                }
            }
        });
    }

    /// Checks for updates periodically.
    pub fn auto_update(self, interval: Duration) {
        tokio::spawn(async move {
            let updater = match Updater::new(Program::Server, VERSION) {
                Ok(u) => u,
                Err(e) => return tracing::warn!("auto-update unavailable: {e:#}"),
            };
            tokio::time::sleep(Duration::from_secs(60)).await;
            loop {
                match updater.run().await {
                    Ok(Outcome::Updated { from, to }) => {
                        self.restart_when_idle(&format!("server updated from {from} to {to}"))
                            .await;
                    }
                    Ok(Outcome::Available { version, method, hint }) => tracing::warn!(
                        "new version {version} available (installed as {}); update with: {hint}",
                        method.label()
                    ),
                    Ok(Outcome::UpToDate(v)) => tracing::debug!("server up to date ({v})"),
                    Err(e) => tracing::warn!("update check failed: {e:#}"),
                }
                tokio::time::sleep(interval).await;
            }
        });
    }
}

/// `tmuxlive-server update`: verifica e aplica agora.
pub async fn update_now() -> anyhow::Result<()> {
    let updater = Updater::new(Program::Server, VERSION)?;
    match updater.run().await? {
        Outcome::UpToDate(v) => println!("tmuxlive-server {v} is the latest version"),
        Outcome::Updated { from, to } => println!(
            "tmuxlive-server updated from {from} to {to}.\n\
             A running server notices the change and restarts itself within 1 minute\n\
             (once no terminals are open)."
        ),
        Outcome::Available { version, method, hint } => {
            println!(
                "new version {version} available. This server was installed as {}; update with:\n  {hint}",
                method.label()
            )
        }
    }
    Ok(())
}
