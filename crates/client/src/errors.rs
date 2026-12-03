//! Erros explicados: causa provável e o que fazer, no idioma da interface,
//! com o detalhe técnico separado (para um "Detalhes" ou uma dica).

use std::fmt;

use crate::t;

/// Problemas que a API reconhece e que pedem uma ação específica do usuário.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// 401: token do TmuxLive recusado.
    Token,
    /// O Cloudflare Access recusou o service token informado.
    AccessToken,
    /// O Cloudflare Access pediu login e não há service token.
    AccessLogin,
    /// 404 numa rota nova: servidor mais antigo que o app.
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
    /// Falha de rede (o servidor pode só estar fora do ar agora).
    pub fn is_network(self) -> bool {
        matches!(self, Kind::Refused | Kind::Timeout | Kind::Dns)
    }
}

#[derive(Debug, Clone)]
pub struct Explained {
    pub kind: Kind,
    /// Frase curta com a causa provável e a ação.
    pub summary: String,
    /// A cadeia técnica completa.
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
        let e = anyhow::anyhow!("sessão $9 não encontrada");
        let x = explain(&e);
        assert_eq!(x.kind, Kind::Other);
        assert_eq!(x.summary, "sessão $9 não encontrada");
    }
}
