//! Copilot panel state for the desktop app.
//!
//! This is deliberately UI-toolkit free: it holds the question, the
//! answer and the proposed command, and the approval state. The app's
//! `egui` code renders it and, only after the user presses the approve
//! button, sends the approved command with `Client::send_keys`
//! (`POST /api/panes/{id}/keys`).
//!
//! Wiring (not done in this PR, so the app crate is untouched until the
//! panel is rendered): add `mod ai_panel;` to `crates/app/src/main.rs`,
//! add `tmuxlive-ai` to `crates/app/Cargo.toml`, and render an
//! `AiPanel` next to the active terminal tab.

use tmuxlive_ai::Approval;

/// State of the copilot panel for one terminal tab.
///
/// Not rendered by the app UI yet, so the struct is currently unused;
/// the `allow` goes away once `app.rs` renders it.
#[allow(dead_code)]
#[derive(Debug, Default)]
pub struct AiPanel {
    /// The user's question, or the goal for a suggested command.
    pub question: String,
    /// The copilot's last answer, if any.
    pub answer: Option<String>,
    /// The proposed command and its approval, if the copilot suggested one.
    pub proposed: Option<Approval>,
    /// Whether a request is in flight.
    pub busy: bool,
}

#[allow(dead_code)]
impl AiPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start a new question; clears the previous answer and proposal.
    pub fn ask(&mut self, question: impl Into<String>) {
        self.question = question.into();
        self.answer = None;
        self.proposed = None;
        self.busy = true;
    }

    /// Record the copilot's answer.
    pub fn set_answer(&mut self, answer: impl Into<String>, proposed: Option<Approval>) {
        self.answer = Some(answer.into());
        self.proposed = proposed;
        self.busy = false;
    }

    /// Record the user's explicit approval of the proposed command.
    /// Returns `true` when there is an approved, non-destructive-or-
    /// confirmed proposal ready to send.
    pub fn approve_proposed(&mut self) -> bool {
        let Some(proposed) = self.proposed.as_mut() else {
            return false;
        };
        proposed.approve();
        proposed.is_approved()
    }

    /// The approved command text, if any. `None` means nothing may be sent.
    pub fn approved_command(&self) -> Option<&str> {
        self.proposed
            .as_ref()
            .filter(|p| p.is_approved())
            .and_then(|p| p.command.as_deref())
    }
}
