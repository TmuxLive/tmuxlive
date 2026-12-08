//! Semantic search across servers: find a session by meaning, not just
//! by name.
//!
//! Snapshots are built from `GET /api/tree` plus
//! `GET /api/panes/{id}/capture`, redacted on construction, and indexed
//! in memory in the app. The default embedder is a dependency-free
//! keyword embedder (bag-of-words hashing, no network, no model). A real
//! embedding provider can implement [`Embedder`] later without changing
//! the index.

use std::sync::Arc;

use crate::privacy::redact;

/// One pane's snapshot: where it runs and what it shows.
#[derive(Debug, Clone)]
pub struct SessionSnapshot {
    pub server: String,
    pub session: String,
    pub pane_id: u32,
    pub pane_command: String,
    /// Capture text, redacted at construction.
    pub text: String,
}

impl SessionSnapshot {
    pub fn new(
        server: impl Into<String>,
        session: impl Into<String>,
        pane_id: u32,
        pane_command: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self {
            server: server.into(),
            session: session.into(),
            pane_id,
            pane_command: pane_command.into(),
            text: redact(&text.into()),
        }
    }
}

/// A pluggable text embedder. The default implementation needs no model
/// and makes no network calls.
pub trait Embedder: Send + Sync {
    fn name(&self) -> &str;
    /// Fixed-length embedding for `text`.
    fn embed(&self, text: &str) -> Vec<f32>;
}

/// Number of buckets in the keyword embedding.
pub const EMBEDDING_DIM: usize = 128;

/// Dependency-free bag-of-words embedder: each token hashes into one of
/// 128 buckets and increments it. Cosine similarity between two such
/// vectors measures token overlap.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeywordEmbedder;

impl Embedder for KeywordEmbedder {
    fn name(&self) -> &str {
        "keyword"
    }

    fn embed(&self, text: &str) -> Vec<f32> {
        let mut v = vec![0f32; EMBEDDING_DIM];
        for token in tokenize(text) {
            let bucket = hash_token(token) % EMBEDDING_DIM;
            v[bucket] += 1.0;
        }
        v
    }
}

fn hash_token(token: &str) -> usize {
    // FNV-1a, dependency-free.
    let mut hash: usize = 0xcbf2_9ce4_8422_2325;
    for b in token.as_bytes() {
        hash ^= *b as usize;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

/// Lower-cased word tokens, with a small stop-word list removed.
/// Tokens borrow from `text`.
pub fn tokenize(text: &str) -> Vec<&str> {
    const STOPWORDS: &[&str] = &[
        "the", "a", "an", "is", "are", "was", "were", "in", "on", "at", "to", "for", "of", "and", "or", "not", "with",
        "by", "from", "it", "its", "this", "that",
    ];
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .filter(|t| {
            let lower = t.to_ascii_lowercase();
            !STOPWORDS.contains(&lower.as_str())
        })
        .collect()
}

/// Owned, lower-cased tokens (used for scoring, where lifetimes matter).
fn tokenize_owned(text: &str) -> Vec<String> {
    const STOPWORDS: &[&str] = &[
        "the", "a", "an", "is", "are", "was", "were", "in", "on", "at", "to", "for", "of", "and", "or", "not", "with",
        "by", "from", "it", "its", "this", "that",
    ];
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .filter(|t| !STOPWORDS.contains(&t.as_str()))
        .collect()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        0.0
    } else {
        dot / (norm_a * norm_b)
    }
}

/// One search hit, with the matching lines for context in the UI.
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub server: String,
    pub session: String,
    pub pane_id: u32,
    pub score: f32,
    pub matching_lines: Vec<String>,
}

/// In-memory index over pane snapshots.
pub struct SearchIndex {
    snapshots: Vec<SessionSnapshot>,
    embedder: Arc<dyn Embedder>,
}

impl SearchIndex {
    pub fn new(embedder: Arc<dyn Embedder>) -> Self {
        Self {
            snapshots: Vec::new(),
            embedder,
        }
    }

    pub fn with_keyword_embedder() -> Self {
        Self::new(Arc::new(KeywordEmbedder))
    }

    pub fn len(&self) -> usize {
        self.snapshots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.snapshots.is_empty()
    }

    pub fn index_snapshot(&mut self, snapshot: SessionSnapshot) {
        // Replace a previous snapshot of the same pane on the same server.
        if let Some(existing) = self
            .snapshots
            .iter_mut()
            .find(|s| s.server == snapshot.server && s.pane_id == snapshot.pane_id)
        {
            *existing = snapshot;
        } else {
            self.snapshots.push(snapshot);
        }
    }

    /// Search by meaning (token overlap + embedding similarity).
    /// Command matches rank above session-name matches, which rank above
    /// body matches. Returns at most `limit` results, best first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchResult> {
        let query_tokens = tokenize_owned(query);
        if query_tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        let query_vec = self.embedder.embed(query);
        let mut results: Vec<SearchResult> = self
            .snapshots
            .iter()
            .filter_map(|snap| self.score(snap, &query_tokens, &query_vec))
            .collect();
        results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        results.truncate(limit);
        results
    }

    fn score(&self, snap: &SessionSnapshot, query_tokens: &[String], query_vec: &[f32]) -> Option<SearchResult> {
        let command_tokens = tokenize_owned(&snap.pane_command);
        let session_tokens = tokenize_owned(&snap.session);
        let text_tokens = tokenize_owned(&snap.text);
        let mut keyword_score = 0f32;
        for token in query_tokens {
            if command_tokens.iter().any(|t| t == token) {
                keyword_score += 3.0;
            } else if session_tokens.iter().any(|t| t == token) {
                keyword_score += 2.0;
            } else if text_tokens.iter().any(|t| t == token) {
                keyword_score += 1.0;
            }
        }
        if keyword_score == 0.0 {
            return None;
        }
        let snap_vec = self.embedder.embed(&snap.text);
        let similarity = cosine(query_vec, &snap_vec);
        let score = keyword_score + similarity;
        let query_lower: Vec<&str> = query_tokens.iter().map(String::as_str).collect();
        let matching_lines: Vec<String> = snap
            .text
            .lines()
            .filter(|line| {
                let lower = line.to_ascii_lowercase();
                query_lower.iter().any(|t| lower.contains(t))
            })
            .take(3)
            .map(str::to_string)
            .collect();
        Some(SearchResult {
            server: snap.server.clone(),
            session: snap.session.clone(),
            pane_id: snap.pane_id,
            score,
            matching_lines,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> SearchIndex {
        let mut idx = SearchIndex::with_keyword_embedder();
        idx.index_snapshot(SessionSnapshot::new(
            "prod",
            "deploy",
            1,
            "cargo test",
            "test result: ok. 18 passed\n",
        ));
        idx.index_snapshot(SessionSnapshot::new(
            "prod",
            "worker",
            2,
            "queue-worker",
            "queue worker started, listening for jobs\nprocessing job 42\n",
        ));
        idx.index_snapshot(SessionSnapshot::new(
            "staging",
            "logs",
            3,
            "tail -f app.log",
            "queue mentioned once in a config comment\n",
        ));
        idx
    }

    #[test]
    fn command_match_ranks_first() {
        let idx = index();
        let results = idx.search("queue worker", 10);
        assert!(!results.is_empty());
        assert_eq!(results[0].session, "worker");
        assert_eq!(results[0].server, "prod");
        assert!(results[0].score > results[1].score);
    }

    #[test]
    fn no_match_returns_empty() {
        let idx = index();
        assert!(idx.search("zebra quokka", 10).is_empty());
        assert!(idx.search("", 10).is_empty());
        assert!(idx.search("queue", 0).is_empty());
    }

    #[test]
    fn matching_lines_give_context() {
        let idx = index();
        let results = idx.search("processing job", 10);
        assert_eq!(results.len(), 1);
        assert!(
            results[0]
                .matching_lines
                .iter()
                .any(|l| l.contains("processing job 42"))
        );
    }

    #[test]
    fn reindexing_a_pane_replaces_it() {
        let mut idx = index();
        assert_eq!(idx.len(), 3);
        idx.index_snapshot(SessionSnapshot::new("prod", "worker", 2, "queue-worker", "new text\n"));
        assert_eq!(idx.len(), 3);
        assert!(idx.search("new text", 10).len() == 1);
    }

    #[test]
    fn snapshots_redact_secrets() {
        let snap = SessionSnapshot::new("prod", "s", 1, "sh", "Authorization: Bearer hunter2\n");
        assert!(!snap.text.contains("hunter2"));
    }

    #[test]
    fn keyword_embedder_is_deterministic() {
        let e = KeywordEmbedder;
        assert_eq!(e.embed("hello world"), e.embed("hello world"));
        assert_eq!(e.embed("hello world").len(), EMBEDDING_DIM);
    }
}
