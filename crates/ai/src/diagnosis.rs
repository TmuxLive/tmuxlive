//! Session diagnosis and summary: what ran, what failed, what is pending.
//!
//! Detectors are pure functions over (redacted) capture text, so they run
//! locally with no provider call. The provider is only used, when AI is
//! enabled, to turn the findings into prose. Nothing here executes a
//! command or changes state on a server.

use std::sync::Arc;

use crate::config::AiConfig;
use crate::prompt::{PromptContext, build_prompt};
use crate::provider::{AiError, AiProvider};

/// What kind of problem a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosisKind {
    OutOfMemory,
    DiskFull,
    ServiceFailed,
    PortInUse,
    CertificateExpired,
    GenericError,
}

impl DiagnosisKind {
    /// Short human-readable title.
    pub fn title(&self) -> &'static str {
        match self {
            Self::OutOfMemory => "Out of memory",
            Self::DiskFull => "Disk full",
            Self::ServiceFailed => "Service failed to start",
            Self::PortInUse => "Port already in use",
            Self::CertificateExpired => "Certificate expired",
            Self::GenericError => "Error in output",
        }
    }

    /// Suggested next step for the user (not executed automatically).
    pub fn suggested_next_step(&self) -> &'static str {
        match self {
            Self::OutOfMemory => {
                "Check memory usage (e.g. `free -h`, `dmesg | grep -i oom`) and restart the service with a higher memory limit."
            }
            Self::DiskFull => "Free disk space (e.g. `df -h`, remove old logs/build artifacts) and retry.",
            Self::ServiceFailed => {
                "Check the service status and its recent logs (e.g. `systemctl status <service>`, `journalctl -u <service>`)."
            }
            Self::PortInUse => "Find what holds the port (e.g. `ss -ltnp`) and stop it or pick another port.",
            Self::CertificateExpired => "Renew the certificate and restart the service that serves it.",
            Self::GenericError => "Read the error lines below and check the relevant logs.",
        }
    }
}

/// One finding in a session's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    pub kind: DiagnosisKind,
    /// The matching log line (already redacted by the caller when it
    /// comes from a capture; detectors never log raw capture text).
    pub line: String,
}

/// Summary of a session, produced when it is opened or closed.
#[derive(Debug, Clone, Default)]
pub struct SessionSummary {
    pub server: Option<String>,
    pub session: Option<String>,
    pub findings: Vec<Diagnosis>,
    /// Suggested next step, from the first error finding, if any.
    pub suggested_next_step: Option<String>,
}

impl SessionSummary {
    pub fn has_errors(&self) -> bool {
        !self.findings.is_empty()
    }

    pub fn error_count(&self) -> usize {
        self.findings.len()
    }
}

/// Detect problems in capture text. Matching is case-insensitive and
/// line-based; each line yields at most one finding (the most specific
/// kind wins, falling back to `GenericError`).
pub fn diagnose_capture(capture: &str) -> Vec<Diagnosis> {
    let mut findings = Vec::new();
    for line in capture.lines() {
        if let Some(d) = diagnose_line(line) {
            findings.push(d);
        }
    }
    findings
}

fn diagnose_line(line: &str) -> Option<Diagnosis> {
    let lower = line.to_ascii_lowercase();
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    // (needle, kind), most specific first.
    const PATTERNS: &[(&str, DiagnosisKind)] = &[
        ("out of memory", DiagnosisKind::OutOfMemory),
        ("oom killed", DiagnosisKind::OutOfMemory),
        ("oom-killed", DiagnosisKind::OutOfMemory),
        ("no space left on device", DiagnosisKind::DiskFull),
        ("disk full", DiagnosisKind::DiskFull),
        ("no space left", DiagnosisKind::DiskFull),
        ("failed to start", DiagnosisKind::ServiceFailed),
        ("service failed", DiagnosisKind::ServiceFailed),
        ("address already in use", DiagnosisKind::PortInUse),
        ("eaddrinuse", DiagnosisKind::PortInUse),
        ("port already in use", DiagnosisKind::PortInUse),
        ("certificate has expired", DiagnosisKind::CertificateExpired),
        ("certificate expired", DiagnosisKind::CertificateExpired),
        ("cert_has_expired", DiagnosisKind::CertificateExpired),
        ("x509: certificate has expired", DiagnosisKind::CertificateExpired),
    ];
    for (needle, kind) in PATTERNS {
        if lower.contains(needle) {
            return Some(Diagnosis {
                kind: *kind,
                line: trimmed.to_string(),
            });
        }
    }
    // Generic fallback: lines that look like errors.
    if lower.contains("error:")
        || lower.contains("error ")
        || lower.contains("failed:")
        || lower.contains("failed ")
        || lower.contains("fatal:")
        || lower.contains("panic:")
    {
        return Some(Diagnosis {
            kind: DiagnosisKind::GenericError,
            line: trimmed.to_string(),
        });
    }
    None
}

/// Build a [`SessionSummary`] from capture text. The summary is local
/// and provider-free; use [`DiagnosisService::explain`] for prose.
pub fn summarize_capture(context: &PromptContext, capture: &str) -> SessionSummary {
    let findings = diagnose_capture(capture);
    SessionSummary {
        server: context.server.clone(),
        session: context.session.clone(),
        suggested_next_step: findings.first().map(|d| d.kind.suggested_next_step().to_string()),
        findings,
    }
}

/// Diagnosis service: local summaries plus optional provider prose.
pub struct DiagnosisService {
    config: AiConfig,
    provider: Arc<dyn AiProvider>,
}

impl DiagnosisService {
    pub fn new(config: AiConfig, provider: Arc<dyn AiProvider>) -> Self {
        Self { config, provider }
    }

    /// Local summary; works even when AI is disabled.
    pub fn summarize(&self, context: &PromptContext, capture: &str) -> SessionSummary {
        summarize_capture(context, capture)
    }

    /// Turn a summary into prose with the provider. Requires AI enabled.
    pub fn explain(&self, context: &PromptContext, capture: &str) -> Result<String, AiError> {
        if !self.config.enabled {
            return Err(AiError::Disabled);
        }
        let summary = summarize_capture(context, capture);
        let findings_text = if summary.findings.is_empty() {
            "No errors detected.".to_string()
        } else {
            summary
                .findings
                .iter()
                .map(|d| format!("- {}: {}", d.kind.title(), d.line))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let question = format!(
            "Summarise this tmux session: what ran, what failed, and what looks pending.\nFindings:\n{findings_text}"
        );
        let prompt = build_prompt(context, capture, &question, self.config.max_capture_chars);
        self.provider.complete(&prompt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::LocalStubProvider;

    fn context() -> PromptContext {
        PromptContext {
            server: Some("prod".into()),
            session: Some("deploy".into()),
            pane_command: None,
        }
    }

    #[test]
    fn detects_oom() {
        let findings = diagnose_capture("Jan 1 kernel: Out of memory: Killed process 1234 (node)\n");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].kind, DiagnosisKind::OutOfMemory);
        assert!(findings[0].line.contains("Killed process"));
    }

    #[test]
    fn detects_disk_full() {
        let findings = diagnose_capture("tar: write error: No space left on device\n");
        assert_eq!(findings[0].kind, DiagnosisKind::DiskFull);
    }

    #[test]
    fn detects_service_failed() {
        let findings = diagnose_capture("systemd[1]: Failed to start nginx.service\n");
        assert_eq!(findings[0].kind, DiagnosisKind::ServiceFailed);
    }

    #[test]
    fn detects_port_in_use() {
        let findings = diagnose_capture("Error: listen EADDRINUSE: address already in use :::3000\n");
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].kind, DiagnosisKind::PortInUse);
    }

    #[test]
    fn detects_certificate_expired() {
        let findings = diagnose_capture("curl: (60) SSL certificate problem: certificate has expired\n");
        assert_eq!(findings[0].kind, DiagnosisKind::CertificateExpired);
    }

    #[test]
    fn generic_error_fallback() {
        let findings = diagnose_capture("ERROR: something went wrong\n");
        assert_eq!(findings[0].kind, DiagnosisKind::GenericError);
    }

    #[test]
    fn clean_output_has_no_findings() {
        let summary = summarize_capture(&context(), "test result: ok. 18 passed; 0 failed\n");
        assert!(!summary.has_errors());
        assert_eq!(summary.error_count(), 0);
        assert!(summary.suggested_next_step.is_none());
    }

    #[test]
    fn summary_suggests_next_step() {
        let summary = summarize_capture(&context(), "No space left on device\n");
        assert!(summary.has_errors());
        assert!(
            summary
                .suggested_next_step
                .as_deref()
                .unwrap()
                .contains("Free disk space")
        );
    }

    #[test]
    fn explain_requires_enabled_ai() {
        let svc = DiagnosisService::new(AiConfig::default(), Arc::new(LocalStubProvider));
        assert!(matches!(svc.explain(&context(), "ok"), Err(AiError::Disabled)));
        let enabled = AiConfig {
            enabled: true,
            ..AiConfig::default()
        };
        let svc = DiagnosisService::new(enabled, Arc::new(LocalStubProvider));
        assert!(svc.explain(&context(), "ok").is_ok());
    }

    #[test]
    fn prompt_for_explain_redacts_tokens() {
        let prompt = build_prompt(&context(), "Authorization: Bearer hunter2\n", "q?", 8_000);
        assert!(!prompt.contains("hunter2"));
    }
}
