//! Cliente HTTP da API do `tmuxlive-server`.

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{Method, StatusCode};
use serde::{Serialize, de::DeserializeOwned};
use tmuxlive_proto::*;
use url::Url;

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
    token: String,
}

impl Client {
    pub fn new(base: &str, token: String) -> Result<Self> {
        let mut base = Url::parse(base).with_context(|| format!("URL inválida: {base}"))?;
        if !matches!(base.scheme(), "http" | "https") {
            bail!("a URL deve começar com http:// ou https://");
        }
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let http = reqwest::Client::builder()
            .user_agent(concat!("tmuxlive/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        Ok(Self { http, base, token })
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    fn url(&self, path: &str) -> Result<Url> {
        Ok(self.base.join(path.trim_start_matches('/'))?)
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&(impl Serialize + ?Sized)>,
    ) -> Result<reqwest::Response> {
        let mut req = self.http.request(method, self.url(path)?).bearer_auth(&self.token);
        if let Some(b) = body {
            req = req.json(b);
        }
        let res = req
            .send()
            .await
            .with_context(|| format!("sem conexão com {}", self.base))?;
        let status = res.status();
        if status.is_success() {
            return Ok(res);
        }
        let msg = res
            .json::<ErrorBody>()
            .await
            .map(|e| e.error)
            .unwrap_or_else(|_| status.to_string());
        if status == StatusCode::UNAUTHORIZED {
            bail!("token recusado pelo servidor (rode `tmuxlive login`)");
        }
        Err(anyhow!(msg))
    }

    async fn json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&(impl Serialize + ?Sized)>,
    ) -> Result<T> {
        Ok(self.send(method, path, body).await?.json().await?)
    }

    async fn unit(&self, method: Method, path: &str, body: Option<&(impl Serialize + ?Sized)>) -> Result<()> {
        self.send(method, path, body).await.map(drop)
    }

    // ---------- Geral ----------

    pub async fn info(&self) -> Result<Info> {
        self.json(Method::GET, "api/info", None::<&()>).await
    }

    pub async fn tree(&self) -> Result<Vec<TreeSession>> {
        self.json(Method::GET, "api/tree", None::<&()>).await
    }

    // ---------- Sessões ----------

    pub async fn new_session(&self, b: &NewSession) -> Result<u32> {
        Ok(self.json::<Created>(Method::POST, "api/sessions", Some(b)).await?.id)
    }

    pub async fn rename_session(&self, sid: u32, name: &str) -> Result<()> {
        self.unit(
            Method::PATCH,
            &format!("api/sessions/{sid}"),
            Some(&Rename { name: name.into() }),
        )
        .await
    }

    pub async fn kill_session(&self, sid: u32) -> Result<()> {
        self.unit(Method::DELETE, &format!("api/sessions/{sid}"), None::<&()>)
            .await
    }

    // ---------- Janelas ----------

    pub async fn new_window(&self, sid: u32, b: &NewWindow) -> Result<u32> {
        Ok(self
            .json::<Created>(Method::POST, &format!("api/sessions/{sid}/windows"), Some(b))
            .await?
            .id)
    }

    pub async fn rename_window(&self, wid: u32, name: &str) -> Result<()> {
        self.unit(
            Method::PATCH,
            &format!("api/windows/{wid}"),
            Some(&Rename { name: name.into() }),
        )
        .await
    }

    pub async fn select_window(&self, wid: u32) -> Result<()> {
        self.unit(Method::POST, &format!("api/windows/{wid}/select"), None::<&()>)
            .await
    }

    pub async fn kill_window(&self, wid: u32) -> Result<()> {
        self.unit(Method::DELETE, &format!("api/windows/{wid}"), None::<&()>)
            .await
    }

    // ---------- Painéis ----------

    pub async fn split(&self, pid: u32, b: &Split) -> Result<u32> {
        Ok(self
            .json::<Created>(Method::POST, &format!("api/panes/{pid}/split"), Some(b))
            .await?
            .id)
    }

    pub async fn select_pane(&self, pid: u32) -> Result<()> {
        self.unit(Method::POST, &format!("api/panes/{pid}/select"), None::<&()>)
            .await
    }

    pub async fn zoom_pane(&self, pid: u32) -> Result<()> {
        self.unit(Method::POST, &format!("api/panes/{pid}/zoom"), None::<&()>)
            .await
    }

    pub async fn kill_pane(&self, pid: u32) -> Result<()> {
        self.unit(Method::DELETE, &format!("api/panes/{pid}"), None::<&()>)
            .await
    }

    pub async fn send_keys(&self, pid: u32, b: &Keys) -> Result<()> {
        self.unit(Method::POST, &format!("api/panes/{pid}/keys"), Some(b)).await
    }

    pub async fn capture(&self, pid: u32, lines: u32, escapes: bool) -> Result<String> {
        let path = format!("api/panes/{pid}/capture?lines={lines}&escapes={escapes}");
        Ok(self.send(Method::GET, &path, None::<&()>).await?.text().await?)
    }

    // ---------- Terminal ----------

    pub fn attach_url(&self, sid: u32, cols: u16, rows: u16) -> Result<Url> {
        let mut u = self.url(&format!("ws/attach/{sid}?cols={cols}&rows={rows}"))?;
        let scheme = if u.scheme() == "https" { "wss" } else { "ws" };
        u.set_scheme(scheme)
            .map_err(|_| anyhow!("não foi possível montar a URL do WebSocket"))?;
        Ok(u)
    }

    pub fn is_secure(&self) -> bool {
        self.base.scheme() == "https"
            || matches!(self.base.host_str(), Some("localhost" | "127.0.0.1" | "::1" | "[::1]"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        let c = Client::new("https://vps.exemplo.com/tmux", "t".into()).unwrap();
        assert_eq!(
            c.url("api/tree").unwrap().as_str(),
            "https://vps.exemplo.com/tmux/api/tree"
        );
        assert_eq!(
            c.attach_url(3, 80, 24).unwrap().as_str(),
            "wss://vps.exemplo.com/tmux/ws/attach/3?cols=80&rows=24"
        );
        let c = Client::new("http://127.0.0.1:7681", "t".into()).unwrap();
        assert!(
            c.attach_url(0, 1, 1)
                .unwrap()
                .as_str()
                .starts_with("ws://127.0.0.1:7681/ws/")
        );
        assert!(c.is_secure());
        assert!(!Client::new("http://1.2.3.4", "t".into()).unwrap().is_secure());
        assert!(Client::new("ftp://x", "t".into()).is_err());
    }
}
