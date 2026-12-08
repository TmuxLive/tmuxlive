//! Natural-language commands: translate plain language into the
//! existing server API calls.
//!
//! Parsing is deterministic and rule-based, so it works with no provider
//! call. When the rules do not cover the phrasing and AI is enabled, a
//! provider may restate the request as a canonical command, which is
//! then parsed by the same rules. Parsing never executes anything: it
//! returns [`ApiAction`]s plus an [`Approval`], and the app only runs
//! them after the user confirms.

use std::sync::Arc;

use tmuxlive_proto::{Keys, NewSession, Rename};

use crate::approval::{Approval, Risk};
use crate::config::AiConfig;
use crate::prompt::{PromptContext, build_prompt};
use crate::provider::{AiError, AiProvider};

/// What the user wants, parsed from plain language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    OpenSession {
        server: String,
        session: String,
    },
    CreateSession {
        server: String,
        name: String,
        command: Option<String>,
    },
    ListSessions {
        server: String,
    },
    KillSession {
        server: String,
        session: String,
    },
    RenameSession {
        server: String,
        session: String,
        new_name: String,
    },
    /// Could not be parsed; never guess an action (especially not a
    /// destructive one) from unrecognised phrasing.
    Unknown {
        text: String,
    },
}

/// An action the app can execute, mirroring an existing REST endpoint
/// (or, for `OpenSession`, the UI step of finding the session in the
/// tree and opening a tab for it).
#[derive(Debug, Clone)]
pub enum ApiAction {
    /// `POST /api/sessions` on `server`.
    CreateSession { server: String, body: NewSession },
    /// `GET /api/sessions` on `server`.
    ListSessions { server: String },
    /// `PATCH /api/sessions/{id}` on `server`, resolved by session name.
    RenameSession {
        server: String,
        session: String,
        body: Rename,
    },
    /// `DELETE /api/sessions/{id}` on `server`, resolved by session name.
    KillSession { server: String, session: String },
    /// Open the session in a tab (UI: tree lookup, then attach).
    OpenSession { server: String, session: String },
    /// `POST /api/panes/{id}/keys`.
    SendKeys { pane_id: u32, keys: Keys },
}

/// Parse plain language into an [`Intent`] using deterministic rules.
/// Returns [`Intent::Unknown`] when the phrasing is not covered.
pub fn parse_intent(text: &str) -> Intent {
    let tokens = tokenize(text);
    if tokens.is_empty() {
        return Intent::Unknown { text: text.to_string() };
    }
    let after = |word: &str| -> Option<String> {
        tokens
            .iter()
            .position(|t| t == word)
            .and_then(|i| tokens.get(i + 1).cloned())
    };
    // Session name: after "called" ("session called deploy"), after
    // "session" ("session deploy"), or before "session" ("deploy session").
    let session_name = || -> Option<String> {
        if let Some(name) = after("called") {
            return Some(name);
        }
        if let Some(name) = after("session") {
            if name != "on" && name != "the" {
                return Some(name);
            }
        }
        let idx = tokens.iter().position(|t| t == "session" || t == "sessions")?;
        if idx > 0 {
            let prev = tokens[idx - 1].clone();
            if !["a", "the", "new", "my"].contains(&prev.as_str()) {
                return Some(prev);
            }
        }
        None
    };
    // Server: the word after "on" ("on prod", "on the prod vps").
    let server = after("on").or_else(|| after("server"));
    let session = session_name();
    let has = |word: &str| tokens.iter().any(|t| t == word);

    if has("kill") || has("delete") || has("destroy") {
        if let (Some(server), Some(session)) = (server.clone(), session.clone()) {
            return Intent::KillSession { server, session };
        }
    }
    if has("rename") {
        if let (Some(server), Some(session)) = (server.clone(), session.clone()) {
            if let Some(new_name) = after("to") {
                return Intent::RenameSession {
                    server,
                    session,
                    new_name,
                };
            }
        }
    }
    if has("create") || has("new") || has("start") {
        if let (Some(server), Some(name)) = (server.clone(), session.clone()) {
            // Optional command: "... running <command>" / "... run <command>".
            let command = after("running").or_else(|| after("run")).map(|c| c.to_string());
            return Intent::CreateSession { server, name, command };
        }
    }
    if has("list") || has("show") || has("what") {
        if let Some(server) = server.clone() {
            return Intent::ListSessions { server };
        }
    }
    if has("open") || has("go") || has("switch") {
        if let (Some(server), Some(session)) = (server, session) {
            return Intent::OpenSession { server, session };
        }
    }
    Intent::Unknown { text: text.to_string() }
}

/// Map an [`Intent`] to API actions plus the approval for the plan.
/// `Unknown` maps to no actions and a `Safe` approval (nothing to do).
pub fn intent_to_actions(intent: &Intent) -> (Vec<ApiAction>, Approval) {
    match intent {
        Intent::OpenSession { server, session } => (
            vec![ApiAction::OpenSession {
                server: server.clone(),
                session: session.clone(),
            }],
            Approval::new(format!("Open session {session} on {server}"), Risk::Safe)
                .with_server(server.clone())
                .with_session(session.clone()),
        ),
        Intent::CreateSession { server, name, command } => (
            vec![ApiAction::CreateSession {
                server: server.clone(),
                body: NewSession {
                    name: name.clone(),
                    cwd: None,
                    command: command.clone(),
                },
            }],
            Approval::new(format!("Create session {name} on {server}"), Risk::NeedsConfirmation)
                .with_server(server.clone())
                .with_session(name.clone()),
        ),
        Intent::ListSessions { server } => (
            vec![ApiAction::ListSessions { server: server.clone() }],
            Approval::new(format!("List sessions on {server}"), Risk::Safe).with_server(server.clone()),
        ),
        Intent::KillSession { server, session } => (
            vec![ApiAction::KillSession {
                server: server.clone(),
                session: session.clone(),
            }],
            Approval::new(format!("Kill session {session} on {server}"), Risk::Destructive)
                .with_server(server.clone())
                .with_session(session.clone()),
        ),
        Intent::RenameSession {
            server,
            session,
            new_name,
        } => (
            vec![ApiAction::RenameSession {
                server: server.clone(),
                session: session.clone(),
                body: Rename { name: new_name.clone() },
            }],
            Approval::new(
                format!("Rename session {session} to {new_name} on {server}"),
                Risk::NeedsConfirmation,
            )
            .with_server(server.clone())
            .with_session(session.clone()),
        ),
        Intent::Unknown { text } => (
            Vec::new(),
            Approval::new(format!("Could not understand: {text}"), Risk::Safe),
        ),
    }
}

/// Natural-language service: rule-based parsing first, provider
/// restatement as a fallback when AI is enabled.
pub struct NlService {
    config: AiConfig,
    provider: Arc<dyn AiProvider>,
}

impl NlService {
    pub fn new(config: AiConfig, provider: Arc<dyn AiProvider>) -> Self {
        Self { config, provider }
    }

    /// Parse with the rules; if they return `Unknown` and AI is enabled,
    /// ask the provider to restate the request as a canonical command
    /// (e.g. `open session deploy on prod`) and parse that.
    pub fn parse(&self, text: &str) -> Result<Intent, AiError> {
        let intent = parse_intent(text);
        if !matches!(intent, Intent::Unknown { .. }) || !self.config.enabled {
            return Ok(intent);
        }
        let context = PromptContext::default();
        let question = format!(
            "Restate this request as one canonical command using the words open, create, list, rename or kill, a session name and a server name after \"on\": {text}"
        );
        let prompt = build_prompt(&context, "", &question, self.config.max_capture_chars);
        let restated = self.provider.complete(&prompt)?;
        Ok(parse_intent(&restated))
    }
}

/// Lower-cased word tokens, punctuation stripped.
fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::LocalStubProvider;

    #[test]
    fn parses_open_session() {
        assert_eq!(
            parse_intent("open a session called deploy on prod"),
            Intent::OpenSession {
                server: "prod".into(),
                session: "deploy".into(),
            }
        );
    }

    #[test]
    fn parses_create_session() {
        assert_eq!(
            parse_intent("create a new session called build on staging"),
            Intent::CreateSession {
                server: "staging".into(),
                name: "build".into(),
                command: None,
            }
        );
    }

    #[test]
    fn parses_list_sessions() {
        assert_eq!(
            parse_intent("list sessions on prod"),
            Intent::ListSessions { server: "prod".into() }
        );
    }

    #[test]
    fn parses_rename_session() {
        assert_eq!(
            parse_intent("rename session deploy to release on prod"),
            Intent::RenameSession {
                server: "prod".into(),
                session: "deploy".into(),
                new_name: "release".into(),
            }
        );
    }

    #[test]
    fn kill_is_destructive_and_unapproved() {
        let intent = parse_intent("kill the deploy session on prod");
        assert_eq!(
            intent,
            Intent::KillSession {
                server: "prod".into(),
                session: "deploy".into(),
            }
        );
        let (actions, approval) = intent_to_actions(&intent);
        assert_eq!(actions.len(), 1);
        assert_eq!(approval.risk, Risk::Destructive);
        assert!(!approval.is_approved());
        assert_eq!(approval.server.as_deref(), Some("prod"));
        assert_eq!(approval.session.as_deref(), Some("deploy"));
    }

    #[test]
    fn open_is_safe_and_has_one_action() {
        let intent = parse_intent("open session deploy on prod");
        let (actions, approval) = intent_to_actions(&intent);
        assert_eq!(actions.len(), 1);
        assert_eq!(approval.risk, Risk::Safe);
        assert!(approval.is_approved());
        assert!(matches!(actions[0], ApiAction::OpenSession { .. }));
    }

    #[test]
    fn unknown_phrasing_produces_no_actions() {
        let intent = parse_intent("make me a sandwich");
        assert!(matches!(intent, Intent::Unknown { .. }));
        let (actions, _) = intent_to_actions(&intent);
        assert!(actions.is_empty());
    }

    #[test]
    fn create_session_action_carries_proto_body() {
        let intent = parse_intent("create session build on staging");
        let (actions, _) = intent_to_actions(&intent);
        assert!(matches!(
            &actions[0],
            ApiAction::CreateSession {
                body: NewSession { name, .. },
                ..
            } if name == "build"
        ));
    }

    #[test]
    fn provider_fallback_restates_unknown() {
        struct Canned;
        impl AiProvider for Canned {
            fn name(&self) -> &str {
                "canned-test"
            }
            fn is_local(&self) -> bool {
                true
            }
            fn complete(&self, _prompt: &str) -> Result<String, AiError> {
                Ok("open session deploy on prod".to_string())
            }
        }
        let config = AiConfig {
            enabled: true,
            ..AiConfig::default()
        };
        let svc = NlService::new(config, Arc::new(Canned));
        assert_eq!(
            svc.parse("please show me deploy").unwrap(),
            Intent::OpenSession {
                server: "prod".into(),
                session: "deploy".into(),
            }
        );
        // Disabled AI: no fallback, stays Unknown.
        let svc = NlService::new(AiConfig::default(), Arc::new(LocalStubProvider));
        assert!(matches!(
            svc.parse("please show me deploy").unwrap(),
            Intent::Unknown { .. }
        ));
    }
}
