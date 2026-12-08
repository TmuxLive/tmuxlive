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
    /// A user-configured external provider. No vendor is bundled; the
    /// endpoint and credentials live in the user's own configuration and
    /// are never written to a log or a shared file by this crate.
    External { endpoint: String },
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
