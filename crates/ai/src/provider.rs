//! Provider abstraction. The default provider is a deterministic local
//! stub: it performs no network I/O, so AI can be exercised and tested
//! without any terminal content leaving the machine.

use std::fmt;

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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
