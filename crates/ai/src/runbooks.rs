//! Automatic runbooks: generate runbooks from real actions, saved locally.
//!
//! Actions the user runs are recorded (redacted), deduplicated and
//! turned into a runbook — "how to deploy project X on VPS Y" — stored
//! as JSON in a local directory, next to `client.toml`. Runbooks are
//! text for the user; executing one still goes through the copilot
//! approval model and is not part of this module.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::AiConfig;
use crate::privacy::redact;
use crate::prompt::{PromptContext, build_prompt};
use crate::provider::{AiError, AiProvider};

/// One action the user ran, as recorded.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecordedAction {
    pub server: String,
    pub session: String,
    /// Command text, redacted at recording time.
    pub command: String,
    pub at_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One step of a runbook.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunbookStep {
    pub command: String,
    pub description: String,
}

/// A runbook: an ordered procedure for one server.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Runbook {
    pub title: String,
    pub server: String,
    pub steps: Vec<RunbookStep>,
    pub created_secs: u64,
}

impl Runbook {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// Collects actions and builds runbooks from them.
#[derive(Debug, Default)]
pub struct RunbookBuilder {
    actions: Vec<RecordedAction>,
}

impl RunbookBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an action. The command is redacted before storage.
    pub fn record(&mut self, action: RecordedAction) {
        let mut action = action;
        action.command = redact(&action.command);
        self.actions.push(action);
    }

    /// Build a runbook from the recorded actions on `server`, dropping
    /// empty commands and collapsing consecutive duplicates.
    pub fn build(&self, title: impl Into<String>, server: impl Into<String>, created_secs: u64) -> Runbook {
        let server = server.into();
        let mut steps: Vec<RunbookStep> = Vec::new();
        for action in self.actions.iter().filter(|a| a.server == server) {
            let command = action.command.trim().to_string();
            if command.is_empty() {
                continue;
            }
            if steps.last().is_some_and(|s: &RunbookStep| s.command == command) {
                continue;
            }
            steps.push(RunbookStep {
                description: command.clone(),
                command,
            });
        }
        Runbook {
            title: title.into(),
            server,
            steps,
            created_secs,
        }
    }

    /// Fill in step descriptions with a provider (one prompt for the
    /// whole runbook). Requires AI enabled; on any failure the runbook
    /// keeps the command as its description.
    pub fn describe_with_provider(
        &self,
        mut runbook: Runbook,
        provider: &dyn AiProvider,
        config: &AiConfig,
    ) -> Result<Runbook, AiError> {
        if !config.enabled {
            return Err(AiError::Disabled);
        }
        if runbook.steps.is_empty() {
            return Ok(runbook);
        }
        let commands = runbook
            .steps
            .iter()
            .enumerate()
            .map(|(i, s)| format!("{}. {}", i + 1, s.command))
            .collect::<Vec<_>>()
            .join("\n");
        let question = format!(
            "Write one short description per command, one per line, numbered like \"1. <description>\":\n{commands}"
        );
        let context = PromptContext {
            server: Some(runbook.server.clone()),
            ..PromptContext::default()
        };
        let prompt = build_prompt(&context, "", &question, config.max_capture_chars);
        let answer = provider.complete(&prompt)?;
        let descriptions = parse_descriptions(&answer);
        for (step, description) in runbook.steps.iter_mut().zip(descriptions) {
            if !description.is_empty() {
                step.description = description;
            }
        }
        Ok(runbook)
    }
}

/// Parse `1. <description>` lines from a provider answer.
fn parse_descriptions(answer: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in answer.lines() {
        let trimmed = line.trim();
        let Some((num, rest)) = trimmed.split_once('.') else {
            continue;
        };
        if num.trim().parse::<usize>().is_ok() {
            out.push(rest.trim().to_string());
        }
    }
    out
}

/// Local JSON store for runbooks: one file per runbook.
#[derive(Debug, Clone)]
pub struct RunbookStore {
    dir: PathBuf,
}

impl RunbookStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// File name for a title. Only `[A-Za-z0-9_-]` survive, so a title
    /// such as `../evil` can never escape the store directory.
    pub fn filename_for(title: &str) -> String {
        let mut name: String = title
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        while name.contains("--") {
            name = name.replace("--", "-");
        }
        let name = name.trim_matches('-');
        if name.is_empty() {
            "runbook.json".to_string()
        } else {
            format!("{name}.json")
        }
    }

    pub fn path_for(&self, title: &str) -> PathBuf {
        self.dir.join(Self::filename_for(title))
    }

    /// Save a runbook as JSON. Creates the directory if needed.
    pub fn save(&self, runbook: &Runbook) -> std::io::Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        let path = self.path_for(&runbook.title);
        fs::write(&path, runbook.to_json().map_err(std::io::Error::other)?)?;
        Ok(path)
    }

    /// Load a runbook by title.
    pub fn load(&self, title: &str) -> std::io::Result<Runbook> {
        let path = self.path_for(title);
        let json = fs::read_to_string(&path)?;
        Runbook::from_json(&json).map_err(std::io::Error::other)
    }

    /// Titles of the stored runbooks, from the file names.
    pub fn list(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut titles: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".json").map(str::to_string)
            })
            .collect();
        titles.sort();
        titles
    }
}

impl AsRef<Path> for RunbookStore {
    fn as_ref(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(server: &str, command: &str, at: u64) -> RecordedAction {
        RecordedAction {
            server: server.into(),
            session: "deploy".into(),
            command: command.into(),
            at_secs: at,
            note: None,
        }
    }

    #[test]
    fn build_deduplicates_consecutive_repeats() {
        let mut b = RunbookBuilder::new();
        b.record(action("prod", "cargo build", 1));
        b.record(action("prod", "cargo build", 2));
        b.record(action("prod", "cargo test", 3));
        b.record(action("prod", "  ", 4));
        let r = b.build("Deploy", "prod", 10);
        assert_eq!(r.steps.len(), 2);
        assert_eq!(r.steps[0].command, "cargo build");
        assert_eq!(r.steps[1].command, "cargo test");
    }

    #[test]
    fn build_only_includes_the_named_server() {
        let mut b = RunbookBuilder::new();
        b.record(action("prod", "cargo build", 1));
        b.record(action("staging", "cargo build", 2));
        let r = b.build("Deploy", "prod", 10);
        assert_eq!(r.steps.len(), 1);
    }

    #[test]
    fn json_roundtrip() {
        let mut b = RunbookBuilder::new();
        b.record(action("prod", "cargo test", 1));
        let r = b.build("Deploy", "prod", 10);
        let back = Runbook::from_json(&r.to_json().unwrap()).unwrap();
        assert_eq!(r, back);
    }

    #[test]
    fn hostile_title_cannot_escape_store() {
        assert_eq!(RunbookStore::filename_for("../evil"), "evil.json");
        assert_eq!(RunbookStore::filename_for("../../etc/passwd"), "etc-passwd.json");
        assert_eq!(RunbookStore::filename_for(""), "runbook.json");
        let store = RunbookStore::new("/tmp/tmuxlive-runbooks-test");
        assert!(!store.path_for("../evil").to_string_lossy().contains(".."));
        assert!(store.path_for("../evil").starts_with("/tmp/tmuxlive-runbooks-test"));
    }

    #[test]
    fn store_save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join("tmuxlive-ai-runbook-test");
        let _ = fs::remove_dir_all(&dir);
        let store = RunbookStore::new(&dir);
        let mut b = RunbookBuilder::new();
        b.record(action("prod", "cargo test", 1));
        let r = b.build("Deploy app", "prod", 10);
        let path = store.save(&r).unwrap();
        assert!(path.starts_with(&dir));
        assert_eq!(store.load("Deploy app").unwrap(), r);
        assert_eq!(store.list(), vec!["Deploy-app".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recorded_commands_are_redacted() {
        let mut b = RunbookBuilder::new();
        b.record(action("prod", "curl -H 'Authorization: Bearer hunter2' https://x", 1));
        let r = b.build("Deploy", "prod", 10);
        assert!(!r.steps[0].command.contains("hunter2"));
    }

    #[test]
    fn describe_with_provider_fills_descriptions() {
        struct Canned;
        impl AiProvider for Canned {
            fn name(&self) -> &str {
                "canned-test"
            }
            fn is_local(&self) -> bool {
                true
            }
            fn complete(&self, _prompt: &str) -> Result<String, AiError> {
                Ok("1. Build the project\n2. Run the tests".to_string())
            }
        }
        let config = AiConfig {
            enabled: true,
            ..AiConfig::default()
        };
        let mut b = RunbookBuilder::new();
        b.record(action("prod", "cargo build", 1));
        b.record(action("prod", "cargo test", 2));
        let r = b.build("Deploy", "prod", 10);
        let r = b.describe_with_provider(r, &Canned, &config).unwrap();
        assert_eq!(r.steps[0].description, "Build the project");
        assert_eq!(r.steps[1].description, "Run the tests");
    }
}
