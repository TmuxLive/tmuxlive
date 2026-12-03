//! Explained errors: likely cause and what to do, in the interface language,
//! with the technical detail kept apart (for a "Details" view or a tooltip).

use std::fmt;

use crate::t;

/// Problems the API recognizes that call for a specific user action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// 401: TmuxLive token refused.
    Token,
    /// Cloudflare Access refused the given service token.
    AccessToken,
    /// Cloudflare Access asked for a login and there is no service token.
    AccessLogin,
    /// 404 on a new route: the server is older than the app.
    OldServer,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&match self {
            Problem::Token => t!("err-token"),
            Problem::AccessToken => t!("err-access-token"),
            Problem::AccessLogin => t!("err-access-login"),
            Problem::OldServer => t!("err-old-server"),
        })
    }
}

impl std::error::Error for Problem {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Refused,
    Timeout,
    Dns,
    Tls,
    Problem(Problem),
    Other,
}

impl Kind {
    /// Network failure (the server may just be down right now).
    pub fn is_network(self) -> bool {
        matches!(self, Kind::Refused | Kind::Timeout | Kind::Dns)
    }
}

#[derive(Debug, Clone)]
pub struct Explained {
    pub kind: Kind,
    /// Short sentence with the likely cause and the action.
    pub summary: String,
    /// The full technical chain.
    pub detail: String,
}

pub fn explain(e: &anyhow::Error) -> Explained {
    let detail = format!("{e:#}");
    let kind = classify(e, &detail.to_ascii_lowercase());
    let summary = match kind {
        Kind::Refused => t!("err-refused"),
        Kind::Timeout => t!("err-timeout"),
        Kind::Dns => t!("err-dns"),
        Kind::Tls => t!("err-tls"),
        Kind::Problem(p) => p.to_string(),
        Kind::Other => e.to_string(),
    };
    Explained { kind, summary, detail }
}

fn classify(e: &anyhow::Error, lower: &str) -> Kind {
    for cause in e.chain() {
        if let Some(p) = cause.downcast_ref::<Problem>() {
            return Kind::Problem(*p);
        }
    }
    for cause in e.chain() {
        if let Some(r) = cause.downcast_ref::<reqwest::Error>() {
            if r.is_timeout() {
                return Kind::Timeout;
            }
            if r.is_connect() {
                return connect_kind(lower);
            }
        }
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            match io.kind() {
                std::io::ErrorKind::ConnectionRefused => return Kind::Refused,
                std::io::ErrorKind::TimedOut => return Kind::Timeout,
                _ => {}
            }
        }
    }
    if lower.contains("certificate") || lower.contains("tls") || lower.contains("handshake") {
        Kind::Tls
    } else if lower.contains("connection refused") || lower.contains("os error 111") {
        Kind::Refused
    } else if lower.contains("dns") || lower.contains("lookup") || lower.contains("name or service not known") {
        Kind::Dns
    } else {
        Kind::Other
    }
}

fn connect_kind(lower: &str) -> Kind {
    if lower.contains("dns") || lower.contains("lookup") || lower.contains("name or service not known") {
        Kind::Dns
    } else if lower.contains("certificate") || lower.contains("tls") || lower.contains("handshake") {
        Kind::Tls
    } else if lower.contains("timed out") {
        Kind::Timeout
    } else {
        Kind::Refused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies() {
        let e = anyhow::Error::new(Problem::Token).context("x");
        assert_eq!(explain(&e).kind, Kind::Problem(Problem::Token));
        let e = anyhow::anyhow!("tcp connect error: Connection refused (os error 111)");
        assert!(explain(&e).kind.is_network());
        let e = anyhow::anyhow!("invalid peer certificate: UnknownIssuer");
        assert_eq!(explain(&e).kind, Kind::Tls);
        let e = anyhow::anyhow!("session $9 not found");
        let x = explain(&e);
        assert_eq!(x.kind, Kind::Other);
        assert_eq!(x.summary, "session $9 not found");
    }
}
