//! Configuração do cliente em `client.toml`, no diretório de configuração do
//! sistema: `~/.config/tmuxlive` (Linux), `~/Library/Application Support/tmuxlive`
//! (macOS) ou `%APPDATA%\tmuxlive` (Windows).

use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    pub url: Option<String>,
    pub token: Option<String>,
    /// Service token do Cloudflare Access (servidor atrás de um Cloudflare Tunnel com Access).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cf_access_client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cf_access_client_secret: Option<String>,
    /// `false` desliga a verificação automática de atualizações.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_update: Option<bool>,
}

pub fn dir() -> Result<PathBuf> {
    let base = dirs::config_dir().context("não foi possível descobrir o diretório de configuração")?;
    Ok(base.join("tmuxlive"))
}

pub fn path() -> Result<PathBuf> {
    Ok(dir()?.join("client.toml"))
}

pub fn load() -> Result<Config> {
    let p = path()?;
    match std::fs::read_to_string(&p) {
        Ok(s) => toml::from_str(&s).with_context(|| format!("arquivo inválido: {}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| format!("lendo {}", p.display())),
    }
}

pub fn save(cfg: &Config) -> Result<PathBuf> {
    let p = path()?;
    std::fs::create_dir_all(p.parent().unwrap())?;
    write_private(&p, toml::to_string_pretty(cfg)?.as_bytes()).with_context(|| format!("gravando {}", p.display()))?;
    Ok(p)
}

/// Grava um arquivo legível só pelo usuário (o token fica nele).
#[cfg(unix)]
fn write_private(p: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt, os::unix::fs::PermissionsExt};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(p)?;
    f.write_all(data)?;
    // garante 600 mesmo se o arquivo já existia com outra permissão
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600))
}

/// No Windows, `%APPDATA%` já é privado do usuário.
#[cfg(not(unix))]
fn write_private(p: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(p, data)
}
