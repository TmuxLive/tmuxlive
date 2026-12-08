//! Intelligent watchdog: background monitoring that groups repeated
//! errors and alerts only on what is new.
//!
//! The watchdog runs locally in the app. It observes redacted capture
//! text, groups identical findings into events, and only produces an
//! [`Alert`] when an event is new, reaches its rule's occurrence
//! threshold, or re-appears after the deduplication window. It never
//! executes anything; alerts are text for the user.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::privacy::redact;

/// A monitoring rule: which lines to watch for, and where.
#[derive(Debug, Clone)]
pub struct WatchRule {
    /// Human-readable rule name, e.g. `"out-of-memory"`.
    pub name: String,
    /// Substring to match in a capture line (case-insensitive).
    pub pattern: String,
    /// Only watch this server, if set.
    pub server: Option<String>,
    /// Only watch this session, if set.
    pub session: Option<String>,
    /// Alert only after this many occurrences (default 1).
    pub min_occurrences: u32,
    /// Occurrences within this many seconds group into one event.
    pub window_secs: u64,
}

impl WatchRule {
    pub fn new(name: impl Into<String>, pattern: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            pattern: pattern.into(),
            server: None,
            session: None,
            min_occurrences: 1,
            window_secs: 3_600,
        }
    }

    pub fn on_server(mut self, server: impl Into<String>) -> Self {
        self.server = Some(server.into());
        self
    }

    pub fn on_session(mut self, session: impl Into<String>) -> Self {
        self.session = Some(session.into());
        self
    }
}

/// Grouped occurrences of one finding.
#[derive(Debug, Clone)]
pub struct WatchEvent {
    pub rule_name: String,
    pub server: String,
    pub session: String,
    /// The (redacted) matching line.
    pub line: String,
    pub first_seen_secs: u64,
    pub last_seen_secs: u64,
    pub count: u32,
    pub last_alerted_secs: Option<u64>,
}

/// An alert for the user, with context ready.
#[derive(Debug, Clone)]
pub struct Alert {
    pub rule_name: String,
    pub server: String,
    pub session: String,
    pub summary: String,
    /// The first matching (redacted) line.
    pub first_line: String,
    pub occurrences: u32,
    /// Unix timestamp of the first occurrence.
    pub since_secs: u64,
}

/// In-memory watchdog. Events live only in memory in the app.
#[derive(Debug, Default)]
pub struct Watchdog {
    rules: Vec<WatchRule>,
    events: Vec<WatchEvent>,
    /// Do not re-alert the same event within this many seconds.
    pub dedupe_secs: u64,
}

impl Watchdog {
    pub fn new(dedupe_secs: u64) -> Self {
        Self {
            rules: Vec::new(),
            events: Vec::new(),
            dedupe_secs,
        }
    }

    pub fn add_rule(&mut self, rule: WatchRule) {
        self.rules.push(rule);
    }

    pub fn events(&self) -> &[WatchEvent] {
        &self.events
    }

    /// Observe new capture text now (wall-clock time).
    pub fn observe(&mut self, server: &str, session: &str, capture: &str) {
        self.observe_at(server, session, capture, now_secs());
    }

    /// Observe new capture text at a given time (used by tests).
    pub fn observe_at(&mut self, server: &str, session: &str, capture: &str, now: u64) {
        for rule in &self.rules {
            if let Some(want_server) = &rule.server {
                if want_server != server {
                    continue;
                }
            }
            if let Some(want_session) = &rule.session {
                if want_session != session {
                    continue;
                }
            }
            let pattern = rule.pattern.to_ascii_lowercase();
            for raw_line in capture.lines() {
                let line = redact(raw_line).trim().to_string();
                if line.is_empty() || !line.to_ascii_lowercase().contains(&pattern) {
                    continue;
                }
                // Group identical lines (same rule, server, session, line)
                // inside the rule's window; otherwise start a new event.
                let existing = self.events.iter_mut().find(|e| {
                    e.rule_name == rule.name
                        && e.server == server
                        && e.session == session
                        && e.line == line
                        && now.saturating_sub(e.last_seen_secs) <= rule.window_secs
                });
                match existing {
                    Some(event) => {
                        event.count += 1;
                        event.last_seen_secs = now;
                    }
                    None => {
                        self.events.push(WatchEvent {
                            rule_name: rule.name.clone(),
                            server: server.to_string(),
                            session: session.to_string(),
                            line,
                            first_seen_secs: now,
                            last_seen_secs: now,
                            count: 1,
                            last_alerted_secs: None,
                        });
                    }
                }
            }
        }
    }

    /// Alerts due now (wall-clock time).
    pub fn alerts(&mut self) -> Vec<Alert> {
        self.alerts_at(now_secs())
    }

    /// Alerts due at a given time (used by tests).
    pub fn alerts_at(&mut self, now: u64) -> Vec<Alert> {
        let dedupe = self.dedupe_secs;
        let mut out = Vec::new();
        for event in self.events.iter_mut() {
            let rule = self.rules.iter().find(|r| r.name == event.rule_name);
            let min = rule.map(|r| r.min_occurrences).unwrap_or(1);
            if event.count < min {
                continue;
            }
            if let Some(last) = event.last_alerted_secs {
                if now.saturating_sub(last) < dedupe {
                    continue;
                }
            }
            event.last_alerted_secs = Some(now);
            out.push(Alert {
                rule_name: event.rule_name.clone(),
                server: event.server.clone(),
                session: event.session.clone(),
                summary: format!(
                    "{}: {} ({} occurrence{} on {} / {})",
                    event.rule_name,
                    event.line,
                    event.count,
                    if event.count == 1 { "" } else { "s" },
                    event.server,
                    event.session
                ),
                first_line: event.line.clone(),
                occurrences: event.count,
                since_secs: event.first_seen_secs,
            });
        }
        out
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watchdog() -> Watchdog {
        let mut w = Watchdog::new(3_600);
        w.add_rule(WatchRule::new("out-of-memory", "out of memory"));
        w.add_rule(WatchRule::new("disk-full", "no space left on device"));
        w
    }

    #[test]
    fn repeated_errors_produce_one_alert() {
        let mut w = watchdog();
        w.observe_at(
            "prod",
            "deploy",
            "Out of memory: Killed process 1\nOut of memory: Killed process 1\nOut of memory: Killed process 1\n",
            1_000,
        );
        let alerts = w.alerts_at(1_000);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].occurrences, 3);
        assert_eq!(alerts[0].rule_name, "out-of-memory");
    }

    #[test]
    fn different_errors_produce_separate_alerts() {
        let mut w = watchdog();
        w.observe_at("prod", "deploy", "Out of memory: Killed process 1\n", 1_000);
        w.observe_at("prod", "deploy", "tar: No space left on device\n", 1_000);
        let alerts = w.alerts_at(1_000);
        assert_eq!(alerts.len(), 2);
    }

    #[test]
    fn no_realert_inside_dedupe_window() {
        let mut w = watchdog();
        w.observe_at("prod", "deploy", "Out of memory: Killed process 1\n", 1_000);
        assert_eq!(w.alerts_at(1_000).len(), 1);
        // More of the same inside the window: grouped, no new alert.
        w.observe_at("prod", "deploy", "Out of memory: Killed process 1\n", 1_100);
        assert!(w.alerts_at(1_100).is_empty());
        // After the dedupe window, it alerts again.
        assert_eq!(w.alerts_at(1_000 + 3_600).len(), 1);
    }

    #[test]
    fn clean_output_produces_no_alerts() {
        let mut w = watchdog();
        w.observe_at("prod", "deploy", "test result: ok. 18 passed\n", 1_000);
        assert!(w.alerts_at(1_000).is_empty());
        assert!(w.events().is_empty());
    }

    #[test]
    fn min_occurrences_threshold() {
        let mut w = Watchdog::new(3_600);
        let mut rule = WatchRule::new("flaky", "connection reset");
        rule.min_occurrences = 2;
        w.add_rule(rule);
        w.observe_at("prod", "deploy", "connection reset by peer\n", 1_000);
        assert!(w.alerts_at(1_000).is_empty());
        w.observe_at("prod", "deploy", "connection reset by peer\n", 1_001);
        assert_eq!(w.alerts_at(1_001).len(), 1);
    }

    #[test]
    fn events_redact_secrets() {
        let mut w = watchdog();
        w.observe_at("prod", "deploy", "Out of memory: Bearer hunter2\n", 1_000);
        assert!(!w.events()[0].line.contains("hunter2"));
    }
}
