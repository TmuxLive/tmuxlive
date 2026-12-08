//! Prompt building. Prompts are built from redacted capture text only,
//! capped in size, and always carry the server/session context so the
//! provider can answer about the right machine.

use crate::privacy::redact;

/// Where the capture text came from.
#[derive(Debug, Clone, Default)]
pub struct PromptContext {
    pub server: Option<String>,
    pub session: Option<String>,
    pub pane_command: Option<String>,
}

/// Build a provider prompt from redacted capture text.
///
/// The capture is redacted first, then truncated to `max_chars`
/// characters (counted after redaction). The question is appended
/// verbatim; callers must not put secrets in it.
pub fn build_prompt(context: &PromptContext, capture: &str, question: &str, max_chars: usize) -> String {
    let redacted = redact(capture);
    let truncated: String = redacted.chars().take(max_chars).collect();
    let mut prompt = String::new();
    prompt.push_str("You are helping a developer inspect a tmux session.\n");
    if let Some(server) = &context.server {
        prompt.push_str(&format!("Server: {server}\n"));
    }
    if let Some(session) = &context.session {
        prompt.push_str(&format!("Session: {session}\n"));
    }
    if let Some(command) = &context.pane_command {
        prompt.push_str(&format!("Running command: {command}\n"));
    }
    prompt.push_str("\nTerminal capture (secrets redacted):\n```\n");
    prompt.push_str(&truncated);
    prompt.push_str("\n```\n\nQuestion: ");
    prompt.push_str(question);
    prompt.push('\n');
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_redacts_and_caps() {
        let ctx = PromptContext {
            server: Some("prod".into()),
            session: Some("deploy".into()),
            pane_command: Some("cargo test".into()),
        };
        let p = build_prompt(&ctx, "Authorization: Bearer hunter2\nok\n", "What happened?", 8_000);
        assert!(p.contains("Server: prod"));
        assert!(p.contains("Session: deploy"));
        assert!(!p.contains("hunter2"));
        assert!(p.contains("[REDACTED]"));
        assert!(p.contains("What happened?"));
    }

    #[test]
    fn prompt_truncates_long_capture() {
        let ctx = PromptContext::default();
        let p = build_prompt(&ctx, &"x".repeat(100), "q?", 10);
        assert!(p.contains("xxxxxxxxxx"));
        assert!(!p.contains(&"x".repeat(11)));
    }
}
