//! Provider abstraction. The default provider is a deterministic local
//! stub: it performs no network I/O, so AI can be exercised and tested
//! without any terminal content leaving the machine.
//!
//! Remote providers (Ollama, OpenAI, Anthropic) are HTTP clients. Ollama
//! and OpenAI share one OpenAI-compatible client, using
//! `/v1/chat/completions` and `GET /v1/models`; Anthropic has its own
//! client (Messages API, `x-api-key` header). API keys live in the system
//! keyring or an env var (see [`crate::keystore`]) and are never stored in
//! the config file, never logged, and never included in an error message.
//! All calls are blocking and are meant to run in `spawn_blocking`, never
//! on the egui thread.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::config::{AiConfig, ProviderKind};
use crate::keystore;

/// Errors returned by an [`AiProvider`].
#[derive(Debug)]
pub enum AiError {
    /// AI is disabled in [`crate::AiConfig`].
    Disabled,
    /// The provider refused or failed; the message must not contain secrets.
    Provider(String),
    /// The (redacted) prompt exceeded the provider's input limit.
    TooLarge,
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => write!(f, "AI is disabled"),
            Self::Provider(msg) => write!(f, "AI provider error: {msg}"),
            Self::TooLarge => write!(f, "AI prompt is too large"),
        }
    }
}

impl std::error::Error for AiError {}

/// A text-completion provider. Implementations must never log the prompt
/// and must only receive text that has already been redacted by
/// [`crate::privacy::redact`].
pub trait AiProvider: Send + Sync {
    /// Human-readable provider name, e.g. `"local-stub"`.
    fn name(&self) -> &str;
    /// `true` when the provider runs on this machine with no network I/O.
    fn is_local(&self) -> bool;
    /// Complete an already-redacted prompt.
    fn complete(&self, prompt: &str) -> Result<String, AiError>;
    /// List the model ids the provider offers (`GET /models`).
    /// The default implementation reports that listing is unsupported.
    fn list_models(&self) -> Result<Vec<String>, AiError> {
        Err(AiError::Provider(format!(
            "model listing is not supported by {}",
            self.name()
        )))
    }
}

/// Deterministic offline provider used as the default and in tests.
///
/// It never contacts a network and never stores anything. It returns a
/// short, clearly-labelled summary of the prompt so callers can verify
/// the plumbing (capture -> redact -> prompt -> provider) end to end.
/// Real providers implement [`AiProvider`] and are selected only when
/// the user opts in via [`crate::AiConfig`].
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalStubProvider;

impl AiProvider for LocalStubProvider {
    fn name(&self) -> &str {
        "local-stub"
    }

    fn is_local(&self) -> bool {
        true
    }

    fn complete(&self, prompt: &str) -> Result<String, AiError> {
        if prompt.len() > 64_000 {
            return Err(AiError::TooLarge);
        }
        let first_line = prompt.lines().next().unwrap_or("");
        Ok(format!(
            "[local-stub] received {} chars. First line: {first_line}",
            prompt.chars().count()
        ))
    }

    fn list_models(&self) -> Result<Vec<String>, AiError> {
        Ok(Vec::new())
    }
}

/// Build the provider for a config. Remote providers read their API key
/// from the keyring/env var at call time; OpenAI and Anthropic without a
/// key return an error here instead of calling anything. Ollama works
/// without a key.
pub fn provider_for(config: &AiConfig) -> Result<Arc<dyn AiProvider>, AiError> {
    match &config.provider {
        ProviderKind::LocalStub => Ok(Arc::new(LocalStubProvider)),
        ProviderKind::Ollama { endpoint } => Ok(Arc::new(OpenAiCompatibleProvider::new(
            "ollama",
            endpoint,
            keystore::get_api_key("ollama"),
            config.model.clone(),
        ))),
        ProviderKind::OpenAI { endpoint } | ProviderKind::External { endpoint } => {
            let key = keystore::get_api_key("openai")
                .ok_or_else(|| AiError::Provider("API key missing for OpenAI. Add it in AI settings.".to_string()))?;
            Ok(Arc::new(OpenAiCompatibleProvider::new(
                "openai",
                endpoint,
                Some(key),
                config.model.clone(),
            )))
        }
        ProviderKind::Anthropic { endpoint } => {
            let key = keystore::get_api_key("anthropic").ok_or_else(|| {
                AiError::Provider("API key missing for Anthropic. Add it in AI settings.".to_string())
            })?;
            Ok(Arc::new(AnthropicProvider::new(endpoint, key, config.model.clone())))
        }
    }
}

fn trim_endpoint(endpoint: &str) -> String {
    endpoint.trim().trim_end_matches('/').to_string()
}

fn require_model(model: &Option<String>, provider: &str) -> Result<String, AiError> {
    model.clone().filter(|m| !m.trim().is_empty()).ok_or_else(|| {
        AiError::Provider(format!(
            "No model selected for {provider}. Fetch the model list in AI settings and pick one."
        ))
    })
}

/// Parse an OpenAI-compatible `/models` response: `{ "data": [{ "id": … }] }`.
pub fn parse_openai_models(body: &serde_json::Value) -> Vec<String> {
    body.get("data")
        .and_then(|d| d.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("id")?.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Parse an OpenAI-compatible chat-completion response.
pub fn parse_openai_completion(body: &serde_json::Value) -> Result<String, AiError> {
    body.get("choices")
        .and_then(|c| c.as_array())
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(|content| content.as_str())
        .map(str::to_string)
        .ok_or_else(|| AiError::Provider("provider returned an unexpected response".into()))
}

/// Parse an Anthropic `/models` response: `{ "data": [{ "id": … }] }`.
pub fn parse_anthropic_models(body: &serde_json::Value) -> Vec<String> {
    parse_openai_models(body)
}

/// Parse an Anthropic Messages response: `{ "content": [{ "type": "text",
/// "text": … }] }`.
pub fn parse_anthropic_completion(body: &serde_json::Value) -> Result<String, AiError> {
    body.get("content")
        .and_then(|c| c.as_array())
        .and_then(|blocks| {
            blocks.iter().find_map(|block| {
                if block.get("type").and_then(|t| t.as_str()) == Some("text") {
                    block.get("text").and_then(|t| t.as_str())
                } else {
                    None
                }
            })
        })
        .map(str::to_string)
        .ok_or_else(|| AiError::Provider("provider returned an unexpected response".into()))
}

fn http_error(e: ureq::Error) -> AiError {
    match e {
        ureq::Error::Status(code, _) => AiError::Provider(format!("provider returned HTTP {code}")),
        ureq::Error::Transport(t) => AiError::Provider(format!("could not reach the provider: {t}")),
    }
}

/// OpenAI-compatible HTTP provider: covers OpenAI and Ollama (and any
/// other `/v1` endpoint). The API key is optional — Ollama runs locally
/// without one. Deliberately has no `Debug` impl: it holds a secret.
pub struct OpenAiCompatibleProvider {
    label: &'static str,
    endpoint: String,
    api_key: Option<String>,
    model: Option<String>,
}

impl OpenAiCompatibleProvider {
    pub fn new(label: &'static str, endpoint: &str, api_key: Option<String>, model: Option<String>) -> Self {
        Self {
            label,
            endpoint: trim_endpoint(endpoint),
            api_key,
            model,
        }
    }

    fn agent(&self) -> ureq::Agent {
        ureq::AgentBuilder::new().build()
    }

    fn auth(&self, req: ureq::Request) -> ureq::Request {
        match &self.api_key {
            Some(key) => req.set("Authorization", &format!("Bearer {key}")),
            None => req,
        }
    }
}

impl AiProvider for OpenAiCompatibleProvider {
    fn name(&self) -> &str {
        self.label
    }

    fn is_local(&self) -> bool {
        self.label == "ollama"
    }

    fn complete(&self, prompt: &str) -> Result<String, AiError> {
        if prompt.len() > 64_000 {
            return Err(AiError::TooLarge);
        }
        let model = require_model(&self.model, self.label)?;
        let url = format!("{}/chat/completions", self.endpoint);
        let body = serde_json::json!({
            "model": model,
            "messages": [{ "role": "user", "content": prompt }],
        });
        let response = self
            .auth(self.agent().post(&url).timeout(Duration::from_secs(120)))
            .send_json(body)
            .map_err(http_error)?;
        let json: serde_json::Value = response
            .into_json()
            .map_err(|e| AiError::Provider(format!("could not read provider response: {e}")))?;
        parse_openai_completion(&json)
    }

    fn list_models(&self) -> Result<Vec<String>, AiError> {
        let url = format!("{}/models", self.endpoint);
        let response = self
            .auth(self.agent().get(&url).timeout(Duration::from_secs(15)))
            .call()
            .map_err(http_error)?;
        let json: serde_json::Value = response
            .into_json()
            .map_err(|e| AiError::Provider(format!("could not read provider response: {e}")))?;
        Ok(parse_openai_models(&json))
    }
}

/// Anthropic HTTP provider (Messages API). Deliberately has no `Debug`
/// impl: it holds a secret.
pub struct AnthropicProvider {
    endpoint: String,
    api_key: String,
    model: Option<String>,
}

impl AnthropicProvider {
    pub fn new(endpoint: &str, api_key: String, model: Option<String>) -> Self {
        Self {
            endpoint: trim_endpoint(endpoint),
            api_key,
            model,
        }
    }

    fn agent(&self) -> ureq::Agent {
        ureq::AgentBuilder::new().build()
    }
}

impl AiProvider for AnthropicProvider {
    fn name(&self) -> &str {
        "anthropic"
    }

    fn is_local(&self) -> bool {
        false
    }

    fn complete(&self, prompt: &str) -> Result<String, AiError> {
        if prompt.len() > 64_000 {
            return Err(AiError::TooLarge);
        }
        let model = require_model(&self.model, "anthropic")?;
        let url = format!("{}/messages", self.endpoint);
        let body = serde_json::json!({
            "model": model,
            "max_tokens": 1024,
            "messages": [{ "role": "user", "content": prompt }],
        });
        let response = self
            .agent()
            .post(&url)
            .timeout(Duration::from_secs(120))
            .set("x-api-key", &self.api_key)
            .set("anthropic-version", "2023-06-01")
            .send_json(body)
            .map_err(http_error)?;
        let json: serde_json::Value = response
            .into_json()
            .map_err(|e| AiError::Provider(format!("could not read provider response: {e}")))?;
        parse_anthropic_completion(&json)
    }

    fn list_models(&self) -> Result<Vec<String>, AiError> {
        let url = format!("{}/models", self.endpoint);
        let response = self
            .agent()
            .get(&url)
            .timeout(Duration::from_secs(15))
            .set("x-api-key", &self.api_key)
            .set("anthropic-version", "2023-06-01")
            .call()
            .map_err(http_error)?;
        let json: serde_json::Value = response
            .into_json()
            .map_err(|e| AiError::Provider(format!("could not read provider response: {e}")))?;
        Ok(parse_anthropic_models(&json))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn stub_is_local_and_deterministic() {
        let p = LocalStubProvider;
        assert!(p.is_local());
        assert_eq!(p.name(), "local-stub");
        let a = p.complete("hello").unwrap();
        let b = p.complete("hello").unwrap();
        assert_eq!(a, b);
        assert!(a.contains("5 chars"));
    }

    #[test]
    fn stub_rejects_oversize_prompt() {
        let p = LocalStubProvider;
        assert!(matches!(p.complete(&"x".repeat(64_001)), Err(AiError::TooLarge)));
    }

    #[test]
    fn stub_lists_no_models() {
        assert!(LocalStubProvider.list_models().unwrap().is_empty());
    }

    #[test]
    fn parse_openai_models_and_completion() {
        let models = serde_json::json!({
            "data": [{ "id": "gpt-4o-mini" }, { "id": "gpt-4o" }, { "object": "model" }]
        });
        assert_eq!(
            parse_openai_models(&models),
            vec!["gpt-4o-mini".to_string(), "gpt-4o".to_string()]
        );
        let completion = serde_json::json!({
            "choices": [{ "message": { "role": "assistant", "content": "hello there" } }]
        });
        assert_eq!(parse_openai_completion(&completion).unwrap(), "hello there");
        assert!(parse_openai_completion(&serde_json::json!({})).is_err());
        assert!(parse_openai_models(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn parse_anthropic_models_and_completion() {
        let models = serde_json::json!({
            "data": [{ "id": "claude-sonnet-4-20250514" }, { "id": "claude-opus-4-1" }]
        });
        assert_eq!(
            parse_anthropic_models(&models),
            vec!["claude-sonnet-4-20250514".to_string(), "claude-opus-4-1".to_string()]
        );
        let completion = serde_json::json!({
            "content": [
                { "type": "thinking", "thinking": "..." },
                { "type": "text", "text": "the answer" }
            ]
        });
        assert_eq!(parse_anthropic_completion(&completion).unwrap(), "the answer");
        assert!(parse_anthropic_completion(&serde_json::json!({})).is_err());
    }

    #[test]
    fn provider_for_requires_a_key_for_openai_and_anthropic() {
        // No real keys in this environment: env vars are unset and the
        // keyring holds nothing for these accounts.
        let openai = AiConfig {
            enabled: true,
            provider: ProviderKind::OpenAI {
                endpoint: "https://api.openai.com/v1".into(),
            },
            ..AiConfig::default()
        };
        assert!(matches!(provider_for(&openai), Err(AiError::Provider(_))));
        let anthropic = AiConfig {
            enabled: true,
            provider: ProviderKind::Anthropic {
                endpoint: "https://api.anthropic.com/v1".into(),
            },
            ..AiConfig::default()
        };
        assert!(matches!(provider_for(&anthropic), Err(AiError::Provider(_))));
        let ollama = AiConfig {
            enabled: true,
            provider: ProviderKind::Ollama {
                endpoint: "http://localhost:11434/v1".into(),
            },
            ..AiConfig::default()
        };
        assert!(provider_for(&ollama).is_ok());
        assert!(provider_for(&AiConfig::default()).is_ok());
    }

    /// Serve one canned HTTP response on 127.0.0.1, then close.
    /// Returns the base URL (without trailing slash).
    fn mock_server(status: u16, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let response = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        format!("http://127.0.0.1:{}/v1", addr.port())
    }

    #[test]
    fn openai_compatible_lists_models_and_completes_against_mock() {
        let base = mock_server(200, r#"{"data":[{"id":"llama3.1"},{"id":"mistral"}]}"#);
        let lister = OpenAiCompatibleProvider::new("ollama", &base, None, None);
        assert_eq!(
            lister.list_models().unwrap(),
            vec!["llama3.1".to_string(), "mistral".to_string()]
        );
        let base = mock_server(
            200,
            r#"{"choices":[{"message":{"role":"assistant","content":"mock answer"}}]}"#,
        );
        let completer =
            OpenAiCompatibleProvider::new("openai", &base, Some("sk-test-fake".into()), Some("llama3.1".into()));
        assert_eq!(completer.complete("hello").unwrap(), "mock answer");
    }

    #[test]
    fn openai_compatible_reports_http_errors_without_body() {
        let base = mock_server(401, r#"{"error":{"message":"bad key sk-secret"}}"#);
        let p = OpenAiCompatibleProvider::new("openai", &base, Some("sk-test-fake".into()), Some("gpt-4o-mini".into()));
        let err = p.list_models().unwrap_err();
        let text = format!("{err}");
        assert!(text.contains("401"), "{text}");
        assert!(!text.contains("sk-secret"), "{text}");
    }

    #[test]
    fn anthropic_lists_models_and_completes_against_mock() {
        let base = mock_server(200, r#"{"data":[{"id":"claude-sonnet-4-20250514"}]}"#);
        let lister = AnthropicProvider::new(&base, "sk-ant-test-fake".into(), None);
        assert_eq!(
            lister.list_models().unwrap(),
            vec!["claude-sonnet-4-20250514".to_string()]
        );
        let base = mock_server(200, r#"{"content":[{"type":"text","text":"mock prose"}]}"#);
        let completer = AnthropicProvider::new(
            &base,
            "sk-ant-test-fake".into(),
            Some("claude-sonnet-4-20250514".into()),
        );
        assert_eq!(completer.complete("hello").unwrap(), "mock prose");
    }

    #[test]
    fn complete_without_a_model_is_a_clear_error() {
        let p = OpenAiCompatibleProvider::new("openai", "http://127.0.0.1:1/v1", Some("sk-test-fake".into()), None);
        assert!(matches!(p.complete("hello"), Err(AiError::Provider(_))));
    }
}
