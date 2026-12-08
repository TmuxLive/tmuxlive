//! Approval model. Nothing that changes state on a VPS happens without
//! the user approving it, and destructive actions always name the server
//! and session they affect.

use serde::{Deserialize, Serialize};

/// How much confirmation an action needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Risk {
    /// Read-only: explaining output, summarising, searching.
    Safe,
    /// Changes state but is reversible (create a session, send ordinary keys).
    NeedsConfirmation,
    /// Irreversible or dangerous (kill a session/window/pane, `rm -rf`, reboot).
    Destructive,
}

/// A proposed action, awaiting the user's explicit approval.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Approval {
    /// What the AI proposes to do, in plain language.
    pub action: String,
    /// Server the action affects, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Session the action affects, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Command text, if the action sends keys to a pane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Risk classification.
    pub risk: Risk,
    /// Set only by an explicit user confirmation in the UI.
    #[serde(default)]
    pub approved: bool,
}

impl Approval {
    pub fn new(action: impl Into<String>, risk: Risk) -> Self {
        Self {
            action: action.into(),
            server: None,
            session: None,
            command: None,
            risk,
            approved: false,
        }
    }

    pub fn with_server(mut self, server: impl Into<String>) -> Self {
        self.server = Some(server.into());
        self
    }

    pub fn with_session(mut self, session: impl Into<String>) -> Self {
        self.session = Some(session.into());
        self
    }

    pub fn with_command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
        self
    }

    /// Record an explicit user confirmation. Safe actions do not need it;
    /// `NeedsConfirmation` and `Destructive` actions are not approved
    /// until this is called by the UI.
    pub fn approve(&mut self) {
        self.approved = true;
    }

    /// `true` when the action may be executed.
    pub fn is_approved(&self) -> bool {
        match self.risk {
            Risk::Safe => true,
            Risk::NeedsConfirmation | Risk::Destructive => self.approved,
        }
    }
}

/// Classify a command the AI wants to send to a pane.
///
/// Destructive patterns are matched conservatively: a command is
/// `Destructive` when it contains a known dangerous operation, even
/// as part of a longer line.
pub fn classify_command(command: &str) -> Risk {
    let lower = command.to_ascii_lowercase();
    const DESTRUCTIVE: &[&str] = &[
        "rm -rf",
        "rm --no-preserve-root",
        "mkfs",
        "dd if=",
        "shutdown",
        "reboot",
        "kill -9",
        "killall",
        "pkill",
        "drop database",
        "drop table",
        "truncate table",
        ":(){",
        "chmod -r 777",
        "> /dev/sda",
    ];
    if DESTRUCTIVE.iter().any(|p| lower.contains(p)) {
        return Risk::Destructive;
    }
    // Killing a tmux session/window/pane is destructive by definition.
    if lower.contains("tmux kill-session") || lower.contains("tmux kill-window") || lower.contains("tmux kill-pane") {
        return Risk::Destructive;
    }
    // Sending keys / creating things changes state: confirm first.
    if lower.trim_start().starts_with("tmux new-session")
        || lower.trim_start().starts_with("tmux new-window")
        || lower.contains("systemctl restart")
        || lower.contains("systemctl stop")
    {
        return Risk::NeedsConfirmation;
    }
    Risk::NeedsConfirmation
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_needs_no_approval() {
        let a = Approval::new("Explain this output", Risk::Safe);
        assert!(a.is_approved());
    }

    #[test]
    fn destructive_needs_explicit_approval() {
        let mut a = Approval::new("Kill session", Risk::Destructive)
            .with_server("prod")
            .with_session("deploy");
        assert!(!a.is_approved());
        a.approve();
        assert!(a.is_approved());
        assert_eq!(a.server.as_deref(), Some("prod"));
    }

    #[test]
    fn classify_command_marks_danger() {
        assert_eq!(classify_command("rm -rf /tmp/x"), Risk::Destructive);
        assert_eq!(classify_command("tmux kill-session -t deploy"), Risk::Destructive);
        assert_eq!(classify_command("ls -la"), Risk::NeedsConfirmation);
        assert_eq!(classify_command("tmux new-session -s deploy"), Risk::NeedsConfirmation);
    }
}
