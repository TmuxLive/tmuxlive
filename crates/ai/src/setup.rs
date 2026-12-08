//! Assisted setup: diagnose why a server will not connect and give the
//! exact fix.
//!
//! This is local pattern matching over the error text and the server
//! URL, mirroring the classification in `tmuxlive_client::errors`
//! (`Problem::Token` / `AccessToken` / `AccessLogin`, `Kind::Refused` /
//! `Timeout` / `Tls`). No provider call is needed. Steps never ask the
//! user to paste a token anywhere; tokens are generated on the VPS.

/// Why a server will not connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupCause {
    /// 401 / token refused.
    InvalidToken,
    /// TCP connection refused (nothing listening, wrong port, firewall).
    ConnectionRefused,
    /// The connection timed out.
    Timeout,
    /// Cloudflare Access asked for a login and no service token is set.
    CloudflareAccessLogin,
    /// Cloudflare Access refused the configured service token.
    CloudflareAccessToken,
    /// HTTP works but the terminal WebSocket handshake fails.
    WebsocketFailed,
    /// TLS / certificate problem.
    TlsError,
    /// Not recognised; only generic checks are given, never a wrong
    /// specific fix.
    Unknown,
}

impl SetupCause {
    pub fn title(&self) -> &'static str {
        match self {
            Self::InvalidToken => "Invalid server token",
            Self::ConnectionRefused => "Connection refused",
            Self::Timeout => "Connection timed out",
            Self::CloudflareAccessLogin => "Cloudflare Access login required",
            Self::CloudflareAccessToken => "Cloudflare Access service token refused",
            Self::WebsocketFailed => "Terminal WebSocket failed",
            Self::TlsError => "TLS / certificate error",
            Self::Unknown => "Unknown connection problem",
        }
    }
}

/// A diagnosis with an ordered checklist of exact fix steps.
#[derive(Debug, Clone)]
pub struct SetupDiagnosis {
    pub cause: SetupCause,
    pub title: String,
    pub explanation: String,
    pub steps: Vec<String>,
    /// `true` when the fix needs an account owner / org admin or the
    /// Cloudflare dashboard, not just the user.
    pub needs_admin: bool,
}

/// Diagnose a connection error for the server at `url`.
///
/// `error` is the error text (for example the `detail` from
/// `tmuxlive_client::errors::explain`). Matching is case-insensitive
/// and ordered from most specific to most generic.
pub fn diagnose_setup_error(error: &str, url: &str) -> SetupDiagnosis {
    let lower = error.to_ascii_lowercase();
    let cause = classify(&lower);
    let is_https = url.trim_start().to_ascii_lowercase().starts_with("https://");
    let is_loopback = url.contains("127.0.0.1") || url.contains("localhost") || url.contains("[::1]");
    let (explanation, steps, needs_admin) = match cause {
        SetupCause::InvalidToken => (
            "The server refused the token (401). The token in the app does not match the one `tmuxlive-server` is using.",
            vec![
                "On the VPS, print the current token: `cat ~/.config/tmuxlive/token`.".to_string(),
                "If the file is missing, restart the server so it generates one: `tmuxlive-server --token-file ~/.config/tmuxlive/token`.".to_string(),
                "In the app, edit the server and paste that exact token (tokens are never pasted anywhere else).".to_string(),
                "If you run several servers, check you copied the token from the right VPS.".to_string(),
            ],
            false,
        ),
        SetupCause::ConnectionRefused => (
            "Nothing is listening at that address and port, or a firewall is blocking it.",
            if is_loopback {
                vec![
                    "Check the server is running on the VPS: `systemctl --user status tmuxlive-server`.".to_string(),
                    "Check it listens on 127.0.0.1:7681: `ss -ltnp | grep 7681`.".to_string(),
                    "If you connect through an SSH tunnel, check the tunnel is up: `ssh -N -L 7681:127.0.0.1:7681 user@vps`.".to_string(),
                ]
            } else {
                vec![
                    "Check the server is running on the VPS: `systemctl --user status tmuxlive-server`.".to_string(),
                    "Check the tunnel or reverse proxy in front of it (Cloudflare Tunnel or nginx) is running.".to_string(),
                    "Check the URL host and port in the app, and that the VPS firewall allows the tunnel/proxy, not port 7681 directly.".to_string(),
                ]
            },
            false,
        ),
        SetupCause::Timeout => (
            "The connection timed out: the host is unreachable or a middlebox is dropping the traffic.",
            vec![
                "Check the VPS is up and reachable: `ping` it, or open its SSH port.".to_string(),
                "Check the URL host and port in the app for typos.".to_string(),
                "If it worked before, check whether the VPS IP changed or the Cloudflare Tunnel went down.".to_string(),
            ],
            false,
        ),
        SetupCause::CloudflareAccessLogin => (
            "Cloudflare Access redirected to a login page: the tunnel is protected by Access but the app has no service token configured.",
            vec![
                "In Cloudflare Zero Trust -> Access, create a Service Token for this application.".to_string(),
                "In the app, edit the server and fill in Cloudflare Access with that token's Client ID and Client Secret.".to_string(),
                "Check the Access policy includes that service token for this hostname.".to_string(),
            ],
            true,
        ),
        SetupCause::CloudflareAccessToken => (
            "Cloudflare Access refused the configured service token (403).",
            vec![
                "In Cloudflare Zero Trust -> Access, check the service token still exists and has not been revoked.".to_string(),
                "Check the Access policy for this hostname includes that service token.".to_string(),
                "In the app, edit the server and re-enter the Client ID and Client Secret exactly.".to_string(),
            ],
            true,
        ),
        SetupCause::WebsocketFailed => (
            "HTTP answers but the terminal WebSocket (`/ws/attach/...`) fails: a proxy in the middle is not forwarding WebSocket upgrades.",
            vec![
                "If you use nginx, check `deploy/nginx.conf` proxies `/ws/` with `proxy_http_version 1.1` and the `Upgrade` / `Connection` headers.".to_string(),
                "If you use Cloudflare Tunnel, check the public hostname points to the HTTP service on 127.0.0.1:7681.".to_string(),
                "Reload the proxy after changing it, then try again.".to_string(),
            ],
            false,
        ),
        SetupCause::TlsError => (
            "The TLS handshake failed: the certificate is invalid, expired, or for another hostname.",
            vec![
                "Open the server URL in a browser and check the certificate error it reports.".to_string(),
                "If the certificate expired, renew it on the proxy/tunnel and restart the proxy.".to_string(),
                format!(
                    "The app URL is {} — a plain-http URL to a remote host is not secure; use HTTPS.",
                    if is_https { "https" } else { "http" }
                ),
            ],
            false,
        ),
        SetupCause::Unknown => (
            "The error was not recognised, so only generic checks are given.",
            vec![
                "Check the server is running on the VPS: `systemctl --user status tmuxlive-server`.".to_string(),
                "Check the URL in the app for typos, and that the hostname resolves (DNS).".to_string(),
                "Open the technical details of the error in the app and compare them with the troubleshooting section of the README.".to_string(),
            ],
            false,
        ),
    };
    SetupDiagnosis {
        cause,
        title: cause.title().to_string(),
        explanation: explanation.to_string(),
        steps,
        needs_admin,
    }
}

fn classify(lower: &str) -> SetupCause {
    // Most specific first: Cloudflare Access, then auth, then transport.
    if lower.contains("cloudflareaccess.com") || lower.contains("/cdn-cgi/access/") {
        return SetupCause::CloudflareAccessLogin;
    }
    if (lower.contains("403") || lower.contains("forbidden")) && lower.contains("cf-ray")
        || lower.contains("access token") && lower.contains("refused")
        || lower.contains("cf-access")
    {
        return SetupCause::CloudflareAccessToken;
    }
    if lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("token")
            && (lower.contains("invalid") || lower.contains("refused") || lower.contains("incorrect"))
    {
        return SetupCause::InvalidToken;
    }
    if lower.contains("websocket") || lower.contains("ws/attach") || lower.contains("upgrade") {
        return SetupCause::WebsocketFailed;
    }
    if lower.contains("certificate") || lower.contains("tls") || lower.contains("handshake") {
        return SetupCause::TlsError;
    }
    if lower.contains("connection refused") || lower.contains("os error 111") {
        return SetupCause::ConnectionRefused;
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return SetupCause::Timeout;
    }
    SetupCause::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_token() {
        let d = diagnose_setup_error("401 Unauthorized: token refused", "http://127.0.0.1:7681");
        assert_eq!(d.cause, SetupCause::InvalidToken);
        assert!(d.steps.iter().any(|s| s.contains("~/.config/tmuxlive/token")));
        assert!(!d.needs_admin);
    }

    #[test]
    fn connection_refused_loopback() {
        let d = diagnose_setup_error(
            "tcp connect error: Connection refused (os error 111)",
            "http://127.0.0.1:7681",
        );
        assert_eq!(d.cause, SetupCause::ConnectionRefused);
        assert!(d.steps.iter().any(|s| s.contains("systemctl")));
        assert!(d.steps.iter().any(|s| s.contains("7681")));
    }

    #[test]
    fn timeout() {
        let d = diagnose_setup_error("connection timed out after 10s", "https://tmux.example.com");
        assert_eq!(d.cause, SetupCause::Timeout);
    }

    #[test]
    fn cloudflare_access_login() {
        let d = diagnose_setup_error(
            "redirect to https://team.cloudflareaccess.com/cdn-cgi/access/login",
            "https://tmux.example.com",
        );
        assert_eq!(d.cause, SetupCause::CloudflareAccessLogin);
        assert!(d.needs_admin);
        assert!(d.steps.iter().any(|s| s.contains("Service Token")));
    }

    #[test]
    fn cloudflare_access_token_refused() {
        let d = diagnose_setup_error(
            "403 Forbidden, cf-ray: abc, access token refused",
            "https://tmux.example.com",
        );
        assert_eq!(d.cause, SetupCause::CloudflareAccessToken);
        assert!(d.needs_admin);
    }

    #[test]
    fn websocket_failed() {
        let d = diagnose_setup_error("websocket handshake failed on /ws/attach/3", "https://tmux.example.com");
        assert_eq!(d.cause, SetupCause::WebsocketFailed);
        assert!(d.steps.iter().any(|s| s.contains("nginx.conf")));
    }

    #[test]
    fn tls_error() {
        let d = diagnose_setup_error("invalid peer certificate: UnknownIssuer", "https://tmux.example.com");
        assert_eq!(d.cause, SetupCause::TlsError);
    }

    #[test]
    fn unknown_gets_generic_checks_only() {
        let d = diagnose_setup_error("session $9 not found", "https://tmux.example.com");
        assert_eq!(d.cause, SetupCause::Unknown);
        assert!(!d.steps.is_empty());
    }
}
