//! Copilot panel state for the desktop app.
//!
//! This is deliberately UI-toolkit free: it holds the question, the
//! answer and the proposed command, and the approval state. The app's
//! `egui` code renders it next to the active terminal tab
//! (`DesktopApp::draw_ai_panel`) and, only after the user presses the
//! approve button, sends the approved command with `Client::send_keys`
//! (`POST /api/panes/{id}/keys`).

use tmuxlive_ai::Approval;

/// State of the copilot panel for one terminal tab.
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

#[cfg(test)]
mod tests {
    use super::*;
    use tmuxlive_ai::Risk;

    #[test]
    fn approve_gates_the_command() {
        let mut panel = AiPanel::new();
        panel.set_answer(
            "Try listing the files.",
            Some(Approval::new("Run `ls -la` in the terminal", Risk::NeedsConfirmation).with_command("ls -la")),
        );
        assert_eq!(panel.approved_command(), None);
        assert!(panel.approve_proposed());
        assert_eq!(panel.approved_command(), Some("ls -la"));
    }

    #[test]
    fn ask_clears_the_previous_answer() {
        let mut panel = AiPanel::new();
        panel.set_answer("old", None);
        panel.ask("what happened?");
        assert_eq!(panel.question, "what happened?");
        assert!(panel.answer.is_none());
        assert!(panel.busy);
    }
}
