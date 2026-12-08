//! App configuration in `client.toml`, in the system configuration
//! directory: `~/.config/tmuxlive` (Linux), `~/Library/Application Support/tmuxlive`
//! (macOS) or `%APPDATA%\tmuxlive` (Windows).
//!
//! The file holds N servers, each with a name, URL, token and, optionally,
//! a Cloudflare Access service token:
//!
//! ```toml
//! default = "prod"
//!
//! [[server]]
//! name = "prod"
//! url = "https://tmux.example.com"
//! token = "..."
//! ```
//!
//! A file in the old single-server format of v0.4 (`url`/`token` at the top)
//! is not converted: the app starts with an empty list, and those keys are
//! dropped on the first save.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use tmuxlive_ai::AiConfig;

use crate::{
    api::{CfAccess, Client},
    t,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub url: String,
    pub token: String,
    /// Cloudflare Access service token (server behind a Cloudflare Tunnel with Access).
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
    /// Server used for new sessions when no tab is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// `false` turns off automatic update checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_update: Option<bool>,
    /// Terminal font size in the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    /// Interface language (`pt-BR` or `en`); missing = the system's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// AI settings (opt-in, off by default); persisted under `[ai]`.
    /// A config without `[ai]` loads with AI disabled.
    #[serde(default, skip_serializing_if = "AiConfig::is_default")]
    pub ai: AiConfig,
    #[serde(default, rename = "server", skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<Server>,
}

impl Config {
    /// `base`, or `base-2`, `base-3`... if a server with that name already exists.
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

    /// Adds or replaces (by name) a server. The first one becomes the default.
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

/// Suggested name for a server: the URL's host (with the port, if any).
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
    Ok(toml::from_str(s)?)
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
    // copy of the previous version: a write error never takes the saved servers with it
    if let Ok(old) = std::fs::read(&p) {
        let _ = write_private(&p.with_extension("toml.bak"), &old);
    }
    write_private(&p, toml::to_string_pretty(cfg)?.as_bytes())
        .with_context(|| t!("error-config-write", path = p.display().to_string()))?;
    Ok(p)
}

/// Writes a file only the user can read (the tokens live in it).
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
    // ensures 600 even if the file already existed with other permissions
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600))
}

/// On Windows, `%APPDATA%` is already private to the user.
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
    fn ignores_legacy_format() {
        // v0.4 wrote a single server at the top; the app no longer adopts it
        let cfg = parse("url = \"http://127.0.0.1:7681\"\ntoken = \"abc\"\nfont_size = 15.0\n").unwrap();
        assert!(cfg.servers.is_empty());
        assert_eq!(cfg.default, None);
        assert_eq!(cfg.font_size, Some(15.0));
        // and the old keys are not written back
        let out = toml::to_string_pretty(&cfg).unwrap();
        assert!(!out.contains("url") && !out.contains("token"));
    }

    #[test]
    fn starts_empty() {
        assert!(parse("").unwrap().servers.is_empty());
        assert!(Config::default().servers.is_empty());
    }

    #[test]
    fn manages_servers() {
        let mut cfg = Config::default();
        cfg.upsert(srv("a", "https://a"));
        assert_eq!(cfg.default.as_deref(), Some("a")); // the first one becomes the default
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
    fn ai_defaults_to_disabled() {
        // a config without [ai] loads with AI disabled, and saving it
        // does not invent an [ai] section
        let cfg = parse("language = \"en\"\n").unwrap();
        assert!(!cfg.ai.enabled);
        assert!(!cfg.ai.usable());
        assert_eq!(cfg.ai.provider, tmuxlive_ai::ProviderKind::LocalStub);
        assert!(!toml::to_string_pretty(&cfg).unwrap().contains("[ai]"));
    }

    #[test]
    fn ai_settings_roundtrip() {
        let cfg = parse(
            "[ai]\nenabled = true\nprovider = { external = { endpoint = \"https://example.invalid/v1\" } }\nmodel = \"example-model\"\nmax_capture_chars = 100\n",
        )
        .unwrap();
        assert!(cfg.ai.enabled);
        assert_eq!(
            cfg.ai.provider,
            tmuxlive_ai::ProviderKind::External {
                endpoint: "https://example.invalid/v1".into()
            }
        );
        assert_eq!(cfg.ai.model.as_deref(), Some("example-model"));
        assert_eq!(cfg.ai.max_capture_chars, 100);
        let out = toml::to_string_pretty(&cfg).unwrap();
        assert!(out.contains("[ai]"));
        assert_eq!(parse(&out).unwrap().ai, cfg.ai);
    }

    #[test]
    fn names() {
        assert_eq!(name_from_url("https://tmux.example.com/x"), "tmux.example.com");
        assert_eq!(name_from_url("http://127.0.0.1:7681"), "127.0.0.1:7681");
        let mut cfg = Config::default();
        cfg.upsert(srv("vps", "https://a"));
        assert_eq!(cfg.unique_name("vps"), "vps-2");
        assert_eq!(cfg.unique_name("other"), "other");
        assert!(validate_name("  ").is_err());
        assert_eq!(validate_name(" prod ").unwrap(), "prod");
    }
}
