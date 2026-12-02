//! Auto-update do servidor e reinício sem derrubar as sessões tmux.
//!
//! - Instalação independente (tar.gz): a cada `interval`, baixa e verifica a
//!   release nova (ver `tmuxlive-update`) e substitui o próprio binário.
//! - Instalação por pacote (deb/rpm/AUR): só registra no log o comando de
//!   atualização; quem atualiza é o gerenciador de pacotes.
//!
//! Em ambos os casos, quando o binário em disco muda, o servidor se reinicia
//! com `exec` (mesmo PID, compatível com systemd) assim que não houver
//! terminais abertos. As sessões tmux vivem no servidor tmux, que é outro
//! processo, e não são afetadas.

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

/// Conta os terminais (WebSockets de attach) abertos.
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

/// Identidade do arquivo do executável (muda quando ele é substituído).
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

    /// Reinicia (via `exec`) quando não houver terminais abertos.
    async fn restart_when_idle(&self, reason: &str) {
        if self.pending.swap(true, Ordering::SeqCst) {
            return; // já agendado
        }
        tracing::info!("{reason}; o servidor será reiniciado quando não houver terminais abertos");
        loop {
            let n = self.activity.count();
            if n == 0 {
                break;
            }
            tracing::info!("aguardando {n} terminal(is) aberto(s) fechar(em) para reiniciar");
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        tracing::info!("reiniciando com o novo binário: {}", self.exe.display());
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let err = std::process::Command::new(&self.exe).args(args).exec();
        tracing::error!("falha ao reiniciar ({err}); encerrando para o systemd reiniciar");
        std::process::exit(1);
    }

    /// Observa o binário em disco e reinicia quando ele for substituído
    /// (por exemplo, por `apt upgrade` ou pelo auto-update).
    pub fn watch_binary(self) {
        tokio::spawn(async move {
            let start = fingerprint(&self.exe);
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let now = fingerprint(&self.exe);
                if now.is_some() && now != start {
                    self.restart_when_idle("o binário do servidor foi atualizado em disco")
                        .await;
                }
            }
        });
    }

    /// Verifica atualizações periodicamente.
    pub fn auto_update(self, interval: Duration) {
        tokio::spawn(async move {
            let updater = match Updater::new(Program::Server, VERSION) {
                Ok(u) => u,
                Err(e) => return tracing::warn!("auto-update indisponível: {e:#}"),
            };
            tokio::time::sleep(Duration::from_secs(60)).await;
            loop {
                match updater.run().await {
                    Ok(Outcome::Updated { from, to }) => {
                        self.restart_when_idle(&format!("servidor atualizado de {from} para {to}"))
                            .await;
                    }
                    Ok(Outcome::Available { version, method, hint }) => tracing::warn!(
                        "nova versão {version} disponível (instalado como {}); atualize com: {hint}",
                        method.label()
                    ),
                    Ok(Outcome::UpToDate(v)) => tracing::debug!("servidor atualizado ({v})"),
                    Err(e) => tracing::warn!("verificação de atualização falhou: {e:#}"),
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
        Outcome::UpToDate(v) => println!("tmuxlive-server {v} já é a versão mais recente"),
        Outcome::Updated { from, to } => println!(
            "tmuxlive-server atualizado de {from} para {to}.\n\
             Um servidor em execução detecta a troca e se reinicia sozinho em até 1 minuto\n\
             (assim que não houver terminais abertos)."
        ),
        Outcome::Available { version, method, hint } => {
            println!(
                "nova versão {version} disponível. Este servidor foi instalado como {}; atualize com:\n  {hint}",
                method.label()
            )
        }
    }
    Ok(())
}
