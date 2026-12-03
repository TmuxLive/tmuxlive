//! Configuração do cliente em `client.toml`, no diretório de configuração do
//! sistema: `~/.config/tmuxlive` (Linux), `~/Library/Application Support/tmuxlive`
//! (macOS) ou `%APPDATA%\tmuxlive` (Windows).
//!
//! O arquivo guarda N servidores, cada um com nome, URL, token e,
//! opcionalmente, o service token do Cloudflare Access:
//!
//! ```toml
//! default = "prod"
//!
//! [[server]]
//! name = "prod"
//! url = "https://tmux.exemplo.com"
//! token = "..."
//! ```
//!
//! O formato antigo (`url`/`token` no topo, um só servidor) é lido e
//! convertido na primeira gravação.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::{
    api::{CfAccess, Client},
    t,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub url: String,
    pub token: String,
    /// Service token do Cloudflare Access (servidor atrás de um Cloudflare Tunnel com Access).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cf_access_client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cf_access_client_secret: Option<String>,
}

impl Server {
    pub fn access(&self) -> Option<CfAccess> {
        match (&self.cf_access_client_id, &self.cf_access_client_secret) {
            (Some(id), Some(secret)) => Some(CfAccess {
                client_id: id.clone(),
                client_secret: secret.clone(),
            }),
            _ => None,
        }
    }

    pub fn client(&self) -> Result<Client> {
        Client::new(&self.url, self.token.clone(), self.access())
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    /// Nome do servidor usado quando nenhum é escolhido com `--server`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// `false` desliga a verificação automática de atualizações.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_update: Option<bool>,
    /// Tamanho da fonte do terminal no app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    /// Idioma da interface (`pt-BR` ou `en`); ausente = o do sistema.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, rename = "server", skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<Server>,

    // Formato antigo (um servidor só): lido para migrar, nunca gravado.
    #[serde(default, skip_serializing)]
    url: Option<String>,
    #[serde(default, skip_serializing)]
    token: Option<String>,
    #[serde(default, skip_serializing)]
    cf_access_client_id: Option<String>,
    #[serde(default, skip_serializing)]
    cf_access_client_secret: Option<String>,
}

impl Config {
    /// Converte o formato antigo (url/token no topo) num servidor da lista.
    fn migrate(&mut self) {
        if let (Some(url), Some(token)) = (self.url.take(), self.token.take())
            && !self.servers.iter().any(|s| s.url == url)
        {
            let name = self.unique_name(&name_from_url(&url));
            self.default.get_or_insert_with(|| name.clone());
            self.servers.push(Server {
                name,
                url,
                token,
                cf_access_client_id: self.cf_access_client_id.take(),
                cf_access_client_secret: self.cf_access_client_secret.take(),
            });
        }
    }

    /// `base`, ou `base-2`, `base-3`... se já houver um servidor com esse nome.
    pub fn unique_name(&self, base: &str) -> String {
        let taken = |n: &str| self.servers.iter().any(|s| s.name == n);
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base}-{i}")).find(|n| !taken(n)).unwrap()
    }

    pub fn find(&self, name: &str) -> Option<&Server> {
        self.servers.iter().find(|s| s.name == name)
    }

    /// Inclui ou substitui (pelo nome) um servidor. O primeiro vira o padrão.
    pub fn upsert(&mut self, server: Server) {
        if self.servers.is_empty() {
            self.default = Some(server.name.clone());
        }
        match self.servers.iter_mut().find(|s| s.name == server.name) {
            Some(s) => *s = server,
            None => self.servers.push(server),
        }
    }

    pub fn remove(&mut self, name: &str) -> Result<Server> {
        let i = self
            .servers
            .iter()
            .position(|s| s.name == name)
            .with_context(|| t!("error-server-not-found", name = name))?;
        let removed = self.servers.remove(i);
        if self.default.as_deref() == Some(name) {
            self.default = self.servers.first().map(|s| s.name.clone());
        }
        Ok(removed)
    }

    pub fn rename(&mut self, old: &str, new: &str) -> Result<()> {
        let new = validate_name(new)?;
        if old == new {
            return Ok(());
        }
        if self.find(&new).is_some() {
            bail!(t!("server-name-taken", name = &new));
        }
        let s = self
            .servers
            .iter_mut()
            .find(|s| s.name == old)
            .with_context(|| t!("error-server-not-found", name = old))?;
        s.name = new.clone();
        if self.default.as_deref() == Some(old) {
            self.default = Some(new);
        }
        Ok(())
    }

    pub fn set_default(&mut self, name: &str) -> Result<()> {
        if self.find(name).is_none() {
            bail!(t!("error-server-not-found", name = name));
        }
        self.default = Some(name.to_string());
        Ok(())
    }
}

/// Nome sugerido para um servidor: o host da URL (com a porta, se houver).
pub fn name_from_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            let host = u.host_str()?.to_string();
            Some(match u.port() {
                Some(p) => format!("{host}:{p}"),
                None => host,
            })
        })
        .unwrap_or_else(|| t!("server-default-name"))
}

pub fn validate_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() {
        bail!(t!("error-name-empty"));
    }
    if n.chars().any(char::is_control) {
        bail!(t!("error-name-invalid", name = format!("{n:?}")));
    }
    Ok(n.to_string())
}

pub fn dir() -> Result<PathBuf> {
    let base = dirs::config_dir().with_context(|| t!("error-config-dir"))?;
    Ok(base.join("tmuxlive"))
}

pub fn path() -> Result<PathBuf> {
    Ok(dir()?.join("client.toml"))
}

pub fn parse(s: &str) -> Result<Config> {
    let mut cfg: Config = toml::from_str(s)?;
    cfg.migrate();
    Ok(cfg)
}

pub fn load() -> Result<Config> {
    let p = path()?;
    match std::fs::read_to_string(&p) {
        Ok(s) => parse(&s).with_context(|| t!("error-config-invalid", path = p.display().to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| t!("error-config-read", path = p.display().to_string())),
    }
}

pub fn save(cfg: &Config) -> Result<PathBuf> {
    let p = path()?;
    std::fs::create_dir_all(p.parent().unwrap())?;
    // cópia da versão anterior: um erro de gravação nunca leva os servidores salvos
    if let Ok(old) = std::fs::read(&p) {
        let _ = write_private(&p.with_extension("toml.bak"), &old);
    }
    write_private(&p, toml::to_string_pretty(cfg)?.as_bytes())
        .with_context(|| t!("error-config-write", path = p.display().to_string()))?;
    Ok(p)
}

/// Grava um arquivo legível só pelo usuário (os tokens ficam nele).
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

#[cfg(test)]
mod tests {
    use super::*;

    fn srv(name: &str, url: &str) -> Server {
        Server {
            name: name.into(),
            url: url.into(),
            token: "t".repeat(16),
            ..Default::default()
        }
    }

    #[test]
    fn migrates_legacy_format() {
        let cfg = parse(
            "url = \"https://tmux.exemplo.com\"\ntoken = \"abc\"\ncf_access_client_id = \"i\"\ncf_access_client_secret = \"s\"\n",
        )
        .unwrap();
        assert_eq!(cfg.servers.len(), 1);
        let s = &cfg.servers[0];
        assert_eq!(s.name, "tmux.exemplo.com");
        assert_eq!(s.token, "abc");
        assert!(s.access().is_some());
        assert_eq!(cfg.default.as_deref(), Some("tmux.exemplo.com"));
        // ao gravar, só o formato novo
        let out = toml::to_string_pretty(&cfg).unwrap();
        assert!(out.contains("[[server]]") && !out.starts_with("url"));
        let again = parse(&out).unwrap();
        assert_eq!(again.servers, cfg.servers);
        assert_eq!(again.default, cfg.default);
    }

    #[test]
    fn manages_servers() {
        let mut cfg = Config::default();
        cfg.upsert(srv("a", "https://a"));
        assert_eq!(cfg.default.as_deref(), Some("a")); // o primeiro vira padrão
        cfg.upsert(srv("b", "https://b"));
        assert_eq!(cfg.find("b").unwrap().url, "https://b");
        assert!(cfg.set_default("c").is_err());
        cfg.set_default("b").unwrap();
        cfg.rename("b", "bee").unwrap();
        assert_eq!(cfg.default.as_deref(), Some("bee"));
        assert!(cfg.rename("a", "bee").is_err());
        cfg.remove("bee").unwrap();
        assert_eq!(cfg.default.as_deref(), Some("a"));
        assert!(cfg.remove("bee").is_err());
    }

    #[test]
    fn keeps_language() {
        let cfg = parse("language = \"en\"\n").unwrap();
        assert_eq!(cfg.language.as_deref(), Some("en"));
        assert!(toml::to_string_pretty(&cfg).unwrap().contains("language = \"en\""));
    }

    #[test]
    fn names() {
        assert_eq!(name_from_url("https://tmux.exemplo.com/x"), "tmux.exemplo.com");
        assert_eq!(name_from_url("http://127.0.0.1:7681"), "127.0.0.1:7681");
        let mut cfg = Config::default();
        cfg.upsert(srv("vps", "https://a"));
        assert_eq!(cfg.unique_name("vps"), "vps-2");
        assert_eq!(cfg.unique_name("outra"), "outra");
        assert!(validate_name("  ").is_err());
        assert_eq!(validate_name(" prod ").unwrap(), "prod");
    }
}
