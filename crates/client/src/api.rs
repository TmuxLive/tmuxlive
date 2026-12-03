//! HTTP client for the `tmuxlive-server` API.

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{Method, StatusCode};
use serde::{Serialize, de::DeserializeOwned};
use tmuxlive_proto::*;

use crate::{errors::Problem, t};
use url::Url;

/// Cloudflare Access service token, for servers behind a Cloudflare Tunnel
/// protected by Access. It goes in the `CF-Access-Client-Id` and
/// `CF-Access-Client-Secret` headers of every request (HTTP and WebSocket).
#[derive(Clone, Debug)]
pub struct CfAccess {
    pub client_id: String,
    pub client_secret: String,
}

impl CfAccess {
    pub const ID_HEADER: &str = "CF-Access-Client-Id";
    pub const SECRET_HEADER: &str = "CF-Access-Client-Secret";

    /// (header, value) pairs; the secret is marked as sensitive.
    pub fn headers(&self) -> Result<Vec<(&'static str, reqwest::header::HeaderValue)>> {
        let id =
            reqwest::header::HeaderValue::from_str(self.client_id.trim()).with_context(|| t!("error-cf-id-invalid"))?;
        let mut secret = reqwest::header::HeaderValue::from_str(self.client_secret.trim())
            .with_context(|| t!("error-cf-secret-invalid"))?;
        secret.set_sensitive(true);
        Ok(vec![(Self::ID_HEADER, id), (Self::SECRET_HEADER, secret)])
    }
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
    token: String,
    access: Option<CfAccess>,
}

impl Client {
    pub fn new(base: &str, token: String, access: Option<CfAccess>) -> Result<Self> {
        let mut base = Url::parse(base).with_context(|| t!("error-url-invalid", url = base))?;
        if !matches!(base.scheme(), "http" | "https") {
            bail!(t!("error-url-scheme"));
        }
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let mut headers = reqwest::header::HeaderMap::new();
        if let Some(a) = &access {
            for (name, value) in a.headers()? {
                headers.insert(name, value);
            }
        }
        let http = reqwest::Client::builder()
            .user_agent(concat!("tmuxlive/", env!("CARGO_PKG_VERSION")))
            .default_headers(headers)
            // the server never redirects; a redirect is the Cloudflare Access
            // login, and following it would send the token and secret to another host
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            base,
            token,
            access,
        })
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn access(&self) -> Option<&CfAccess> {
        self.access.as_ref()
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
            .with_context(|| t!("error-no-connection", url = self.base.to_string()))?;
        let status = res.status();
        if status.is_success() {
            return Ok(res);
        }
        if status.is_redirection() && is_access_login(&res) {
            if self.access.is_some() {
                return Err(Problem::AccessToken.into());
            }
            return Err(Problem::AccessLogin.into());
        }
        if status == StatusCode::FORBIDDEN && self.access.is_some() && res.headers().contains_key("cf-ray") {
            return Err(Problem::AccessToken.into());
        }
        let msg = res
            .json::<ErrorBody>()
            .await
            .map(|e| e.error)
            .unwrap_or_else(|_| status.to_string());
        if status == StatusCode::UNAUTHORIZED {
            return Err(Problem::Token.into());
        }
        if status == StatusCode::NOT_FOUND && path.ends_with("/scroll") {
            return Err(Problem::OldServer.into());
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

    // ---------- Sessions ----------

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

    // ---------- Panes ----------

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

    /// Scrolls the pane's history (`lines > 0` goes back). Servers older than
    /// v0.5 lack this route and answer with an error.
    pub async fn scroll(&self, pid: u32, lines: i32) -> Result<()> {
        self.unit(
            Method::POST,
            &format!("api/panes/{pid}/scroll"),
            Some(&Scroll { lines }),
        )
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
        u.set_scheme(scheme).map_err(|_| anyhow!(t!("error-ws-url")))?;
        Ok(u)
    }

    pub fn is_secure(&self) -> bool {
        // HTTPS, or a loopback address (the token never leaves the machine)
        self.base.scheme() == "https"
            || match self.base.host() {
                Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            }
    }
}

/// Access answers anyone without valid credentials with a redirect to the
/// login page (`<team>.cloudflareaccess.com` or `/cdn-cgi/access/...`).
fn is_access_login(res: &reqwest::Response) -> bool {
    let Some(loc) = res
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let Ok(url) = res.url().join(loc) else { return false };
    url.host_str().is_some_and(|h| h.ends_with(".cloudflareaccess.com")) || url.path().starts_with("/cdn-cgi/access/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        let c = Client::new("https://vps.example.com/tmux", "t".into(), None).unwrap();
        assert_eq!(
            c.url("api/tree").unwrap().as_str(),
            "https://vps.example.com/tmux/api/tree"
        );
        assert_eq!(
            c.attach_url(3, 80, 24).unwrap().as_str(),
            "wss://vps.example.com/tmux/ws/attach/3?cols=80&rows=24"
        );
        let c = Client::new("http://127.0.0.1:7681", "t".into(), None).unwrap();
        assert!(
            c.attach_url(0, 1, 1)
                .unwrap()
                .as_str()
                .starts_with("ws://127.0.0.1:7681/ws/")
        );
        assert!(c.is_secure());
        assert!(!Client::new("http://1.2.3.4", "t".into(), None).unwrap().is_secure());
        assert!(
            Client::new("http://127.0.0.2:7681", "t".into(), None)
                .unwrap()
                .is_secure()
        );
        assert!(Client::new("http://[::1]:7681", "t".into(), None).unwrap().is_secure());
        assert!(Client::new("ftp://x", "t".into(), None).is_err());
    }

    #[test]
    fn access_headers() {
        let a = CfAccess {
            client_id: "abc.access".into(),
            client_secret: " s3cr3t\n".into(),
        };
        let h = a.headers().unwrap();
        assert_eq!(h[0].0, "CF-Access-Client-Id");
        assert_eq!(h[0].1, "abc.access");
        assert_eq!(h[1].1, "s3cr3t");
        assert!(h[1].1.is_sensitive());
        assert!(Client::new("https://tmux.example.com", "t".into(), Some(a)).is_ok());
    }
}
