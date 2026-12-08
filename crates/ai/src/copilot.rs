//! Copilot in the terminal: explain pane output and suggest commands.
//!
//! The copilot only reads redacted capture text
//! (`Client::capture`, `GET /api/panes/{id}/capture`) and only *proposes*
//! commands. Sending a proposed command to a pane
//! (`POST /api/panes/{id}/keys`, `Client::send_keys`) happens only after
//! the user approves the returned [`Approval`] in the UI.

use std::sync::Arc;

use crate::approval::{Approval, classify_command};
use crate::config::AiConfig;
use crate::prompt::{PromptContext, build_prompt};
use crate::provider::{AiError, AiProvider};

/// A command proposed by the copilot, together with its approval.
#[derive(Debug, Clone)]
pub struct SuggestedCommand {
    /// Provider's explanation, in plain language.
    pub explanation: String,
    /// The proposed command text.
    pub command: String,
    /// Approval for sending the command; never pre-approved.
    pub approval: Approval,
}

/// Copilot service. Holds no terminal state; every call takes the
/// capture text explicitly, so callers control exactly what is shared.
pub struct CopilotService {
    config: AiConfig,
    provider: Arc<dyn AiProvider>,
}

impl CopilotService {
    pub fn new(config: AiConfig, provider: Arc<dyn AiProvider>) -> Self {
        Self { config, provider }
    }

    /// `false` when AI is disabled in the config.
    pub fn is_enabled(&self) -> bool {
        self.config.enabled
    }

    fn require_enabled(&self) -> Result<(), AiError> {
        if self.config.enabled {
            Ok(())
        } else {
            Err(AiError::Disabled)
        }
    }

    /// Explain what happened in the pane, from its (redacted) capture.
    /// Returns the provider's answer; never sends keys.
    pub fn explain_capture(&self, context: &PromptContext, capture: &str) -> Result<String, AiError> {
        self.require_enabled()?;
        let prompt = build_prompt(
            context,
            capture,
            "Explain what happened in this terminal, including any error and its likely cause. Be concise.",
            self.config.max_capture_chars,
        );
        self.provider.complete(&prompt)
    }

    /// Suggest a single command to achieve `goal`, from the pane capture.
    /// The command is extracted from the provider answer and wrapped in
    /// an [`Approval`]; the caller must get the user to approve it
    /// before sending it with `Client::send_keys`.
    pub fn suggest_command(
        &self,
        context: &PromptContext,
        capture: &str,
        goal: &str,
    ) -> Result<SuggestedCommand, AiError> {
        self.require_enabled()?;
        let question = format!(
            "Suggest exactly one shell command to achieve this goal: {goal}. \
             Answer with a short explanation, then a line `Command: <command>`."
        );
        let prompt = build_prompt(context, capture, &question, self.config.max_capture_chars);
        let explanation = self.provider.complete(&prompt)?;
        let command = extract_command(&explanation).unwrap_or_default();
        let risk = classify_command(&command);
        let approval = Approval::new(format!("Run `{command}` in the terminal"), risk)
            .with_server(context.server.clone().unwrap_or_default())
            .with_session(context.session.clone().unwrap_or_default())
            .with_command(command.clone());
        Ok(SuggestedCommand {
            explanation,
            command,
            approval,
        })
    }
}

/// Extract the proposed command from a provider answer.
///
/// Accepts `Command: <command>` lines and fenced code blocks; returns
/// the first non-empty command found, or `None`.
pub fn extract_command(answer: &str) -> Option<String> {
    for line in answer.lines() {
        let trimmed = line.trim().trim_start_matches(['$', '>']).trim();
        if let Some(rest) = trimmed.strip_prefix("Command:") {
            let cmd = rest.trim().trim_matches('`').trim().to_string();
            if !cmd.is_empty() {
                return Some(cmd);
            }
        }
    }
    // Fenced code block: first non-empty line inside ``` ... ```.
    let mut in_fence = false;
    for line in answer.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence && !trimmed.is_empty() {
            return Some(trimmed.trim_matches('`').to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approval::Risk;
    use crate::provider::LocalStubProvider;

    /// Test provider returning a canned answer.
    struct Canned(&'static str);
    impl AiProvider for Canned {
        fn name(&self) -> &str {
            "canned-test"
        }
        fn is_local(&self) -> bool {
            true
        }
        fn complete(&self, _prompt: &str) -> Result<String, AiError> {
            Ok(self.0.to_string())
        }
    }

    fn enabled_config() -> AiConfig {
        AiConfig {
            enabled: true,
            ..AiConfig::default()
        }
    }

    fn context() -> PromptContext {
        PromptContext {
            server: Some("prod".into()),
            session: Some("deploy".into()),
            pane_command: Some("cargo test".into()),
        }
    }

    #[test]
    fn disabled_copilot_refuses() {
        let svc = CopilotService::new(AiConfig::default(), Arc::new(LocalStubProvider));
        assert!(!svc.is_enabled());
        assert!(matches!(svc.explain_capture(&context(), "ok"), Err(AiError::Disabled)));
    }

    #[test]
    fn explain_redacts_tokens() {
        let svc = CopilotService::new(enabled_config(), Arc::new(Canned("all good")));
        let answer = svc
            .explain_capture(&context(), "Authorization: Bearer hunter2\nok\n")
            .unwrap();
        assert_eq!(answer, "all good");
        // The stub provider only sees the redacted prompt; assert the
        // redaction itself (also covered by prompt tests) by checking the
        // prompt the service builds is token-free.
        let prompt = build_prompt(&context(), "Authorization: Bearer hunter2\n", "q?", 8_000);
        assert!(!prompt.contains("hunter2"));
    }

    #[test]
    fn suggest_command_is_approval_gated() {
        let svc = CopilotService::new(
            enabled_config(),
            Arc::new(Canned("The tests failed.\nCommand: cargo test -- --nocapture")),
        );
        let suggested = svc.suggest_command(&context(), "FAILED", "rerun the tests").unwrap();
        assert_eq!(suggested.command, "cargo test -- --nocapture");
        assert_eq!(suggested.approval.risk, Risk::NeedsConfirmation);
        assert!(!suggested.approval.is_approved());
    }

    #[test]
    fn destructive_suggestion_is_destructive() {
        let svc = CopilotService::new(enabled_config(), Arc::new(Canned("Command: rm -rf /tmp/build")));
        let suggested = svc.suggest_command(&context(), "disk full", "free space").unwrap();
        assert_eq!(suggested.approval.risk, Risk::Destructive);
        assert!(!suggested.approval.is_approved());
    }

    #[test]
    fn extract_command_handles_fences() {
        assert_eq!(
            extract_command("Try this:\n```\nls -la\n```\n"),
            Some("ls -la".to_string())
        );
        assert_eq!(extract_command("nothing here"), None);
    }
}
