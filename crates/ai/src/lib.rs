//! AI foundation for TmuxLive.
//!
//! AI runs in the desktop app, never in `tmuxlive-server`, and is disabled
//! by default. Terminal content never leaves the machine unless the user
//! configures an external provider, and secrets are redacted before any
//! text reaches a provider. See `docs/ai/OVERVIEW.md`.

pub mod approval;
pub mod config;
pub mod copilot;
pub mod diagnosis;
pub mod keystore;
pub mod nl_commands;
pub mod privacy;
pub mod prompt;
pub mod provider;
pub mod runbooks;
pub mod search;
pub mod setup;
pub mod watchdog;

pub use approval::{Approval, Risk};
pub use config::{AiConfig, ProviderKind};
pub use copilot::{CopilotService, SuggestedCommand, extract_command};
pub use diagnosis::{Diagnosis, DiagnosisKind, DiagnosisService, SessionSummary, diagnose_capture, summarize_capture};
pub use keystore::{delete_api_key, get_api_key, has_api_key, set_api_key};
pub use nl_commands::{ApiAction, Intent, NlService, intent_to_actions, parse_intent};
pub use privacy::redact;
pub use prompt::{PromptContext, build_prompt};
pub use provider::{
    AiError, AiProvider, AnthropicProvider, LocalStubProvider, OpenAiCompatibleProvider, parse_anthropic_completion,
    parse_anthropic_models, parse_openai_completion, parse_openai_models, provider_for,
};
pub use runbooks::{RecordedAction, Runbook, RunbookBuilder, RunbookStep, RunbookStore};
pub use search::{Embedder, KeywordEmbedder, SearchIndex, SearchResult, SessionSnapshot, tokenize};
pub use setup::{SetupCause, SetupDiagnosis, diagnose_setup_error};
pub use watchdog::{Alert, WatchEvent, WatchRule, Watchdog};
