//! Opt-in AI configuration. AI is disabled by default; nothing is sent
//! anywhere until the user enables it and, for an external provider,
//! supplies the provider details.

use serde::{Deserialize, Serialize};

/// Which provider answers AI requests.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    /// [`crate::LocalStubProvider`]: deterministic, offline, no network.
    #[default]
    LocalStub,
    /// Ollama, local. Speaks the OpenAI-compatible `/v1` API; an API key
    /// is not required. Default endpoint `http://localhost:11434/v1`.
    Ollama { endpoint: String },
    /// OpenAI, `https://api.openai.com/v1`. Requires an API key, stored
    /// in the system keyring — never in this config file.
    #[serde(rename = "openai")]
    OpenAI { endpoint: String },
    /// Anthropic, `https://api.anthropic.com/v1` (Messages API, `x-api-key`
    /// header). Requires an API key, stored in the system keyring.
    Anthropic { endpoint: String },
    /// Legacy user-configured external provider, kept so older
    /// `client.toml` files still parse. Treated as an OpenAI-compatible
    /// endpoint, like [`ProviderKind::OpenAI`].
    External { endpoint: String },
}

impl ProviderKind {
    /// Default endpoint URL for a vendor (empty for the local stub).
    pub fn default_endpoint(&self) -> &'static str {
        match self {
            ProviderKind::LocalStub => "",
            ProviderKind::Ollama { .. } => "http://localhost:11434/v1",
            ProviderKind::OpenAI { .. } | ProviderKind::External { .. } => "https://api.openai.com/v1",
            ProviderKind::Anthropic { .. } => "https://api.anthropic.com/v1",
        }
    }

    /// The endpoint URL this provider talks to, if any.
    pub fn endpoint(&self) -> Option<&str> {
        match self {
            ProviderKind::LocalStub => None,
            ProviderKind::Ollama { endpoint }
            | ProviderKind::OpenAI { endpoint }
            | ProviderKind::Anthropic { endpoint }
            | ProviderKind::External { endpoint } => Some(endpoint.as_str()),
        }
    }

    /// `true` when this provider talks to a remote API.
    pub fn is_remote(&self) -> bool {
        !matches!(self, ProviderKind::LocalStub)
    }

    /// `true` when this provider needs an API key before it can answer.
    /// Ollama runs locally and works without one.
    pub fn needs_api_key(&self) -> bool {
        matches!(
            self,
            ProviderKind::OpenAI { .. } | ProviderKind::Anthropic { .. } | ProviderKind::External { .. }
        )
    }

    /// Short vendor key used for keyring storage and env vars
    /// (`"ollama"`, `"openai"`, `"anthropic"`). `None` for the local stub
    /// and for the legacy external provider (which shares OpenAI's key).
    pub fn key_id(&self) -> Option<&'static str> {
        match self {
            ProviderKind::LocalStub => None,
            ProviderKind::Ollama { .. } => Some("ollama"),
            ProviderKind::OpenAI { .. } | ProviderKind::External { .. } => Some("openai"),
            ProviderKind::Anthropic { .. } => Some("anthropic"),
        }
    }
}

/// AI configuration, stored with the rest of the app configuration.
/// `enabled == false` (the default) means no provider is ever called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiConfig {
    /// Master switch. Off by default.
    #[serde(default)]
    pub enabled: bool,
    /// Provider to use when enabled.
    #[serde(default)]
    pub provider: ProviderKind,
    /// Model name for external providers, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Redact non-secret-looking text as well. Secret redaction in
    /// [`crate::privacy::redact`] always applies, regardless of this flag.
    #[serde(default = "default_redact")]
    pub redact: bool,
    /// Maximum number of capture characters included in a prompt.
    #[serde(default = "default_max_capture_chars")]
    pub max_capture_chars: usize,
}

fn default_redact() -> bool {
    true
}

fn default_max_capture_chars() -> usize {
    8_000
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: ProviderKind::default(),
            model: None,
            redact: true,
            max_capture_chars: default_max_capture_chars(),
        }
    }
}

impl AiConfig {
    /// `true` when this is the default configuration (AI disabled).
    /// Used to keep `client.toml` free of an `[ai]` section until the
    /// user changes an AI setting.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// `true` only when AI is enabled and a provider is configured.
    pub fn usable(&self) -> bool {
        self.enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default() {
        let c = AiConfig::default();
        assert!(!c.enabled);
        assert!(!c.usable());
        assert_eq!(c.provider, ProviderKind::LocalStub);
        assert!(c.redact);
        assert_eq!(c.max_capture_chars, 8_000);
    }

    #[test]
    fn vendors_roundtrip_and_defaults() {
        for kind in [
            ProviderKind::Ollama {
                endpoint: "http://localhost:11434/v1".into(),
            },
            ProviderKind::OpenAI {
                endpoint: "https://api.openai.com/v1".into(),
            },
            ProviderKind::Anthropic {
                endpoint: "https://api.anthropic.com/v1".into(),
            },
        ] {
            let json = serde_json::to_string(&kind).unwrap();
            let back: ProviderKind = serde_json::from_str(&json).unwrap();
            assert_eq!(kind, back);
            assert!(kind.is_remote());
            assert_eq!(kind.endpoint(), Some(kind.default_endpoint()));
        }
        assert!(!ProviderKind::LocalStub.is_remote());
        assert!(!ProviderKind::LocalStub.needs_api_key());
        assert!(
            !ProviderKind::Ollama {
                endpoint: String::new()
            }
            .needs_api_key()
        );
        assert!(
            ProviderKind::OpenAI {
                endpoint: String::new()
            }
            .needs_api_key()
        );
        assert!(
            ProviderKind::Anthropic {
                endpoint: String::new()
            }
            .needs_api_key()
        );
        // Legacy external configs still parse.
        let legacy: ProviderKind = serde_json::from_str(r#"{"external":{"endpoint":"https://x/v1"}}"#).unwrap();
        assert!(legacy.is_remote());
    }

    #[test]
    fn config_roundtrip() {
        let c = AiConfig {
            enabled: true,
            provider: ProviderKind::External {
                endpoint: "https://example.invalid/v1".into(),
            },
            model: Some("example-model".into()),
            redact: true,
            max_capture_chars: 100,
        };
        let json = serde_json::to_string(&c).unwrap();
        let back: AiConfig = serde_json::from_str(&json).unwrap();
        assert!(back.enabled);
        assert_eq!(back.max_capture_chars, 100);
    }
}
