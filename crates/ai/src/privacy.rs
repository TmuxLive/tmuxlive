//! Secret redaction. Runs before any text reaches an AI provider.
//!
//! Redaction is deliberately dependency-free and conservative: anything
//! that looks like a credential is replaced with `[REDACTED]`. It always
//! applies to tokens and secrets, even when the user turns off general
//! redaction in [`crate::AiConfig`].

/// Placeholder substituted for redacted secrets.
pub const REDACTED: &str = "[REDACTED]";

/// Redact secrets in `text`.
///
/// Covered, at minimum:
/// - `Authorization: Bearer <token>` and bare `Bearer <token>`
/// - Cloudflare Access client secret (`CF-Access-Client-Secret`)
/// - `token` / `api_key` / `apikey` / `password` / `secret` assignments
///   (`token=...`, `token: ...`, `"token": "..."`)
/// - GitHub tokens (`ghp_...`, `github_pat_...`), `AKIA...` keys,
///   `sk-...` keys, and `-----BEGIN ... PRIVATE KEY-----` blocks
/// - `client.toml`-style `token = "..."` lines
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&redact_line(line));
    }
    // Preserve a trailing newline, if the input had one.
    if text.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn redact_line(line: &str) -> String {
    // A whole line that is a private key block.
    if line.contains("PRIVATE KEY-----") {
        return REDACTED.to_string();
    }
    let mut s = redact_bearer(line);
    s = redact_assignment(&s, &["token", "api_key", "apikey", "password", "secret"]);
    s = redact_prefixed(&s, "CF-Access-Client-Secret");
    s = redact_prefixed(&s, "CF-Access-Client-Id");
    s = redact_token_prefix(&s, "ghp_");
    s = redact_token_prefix(&s, "github_pat_");
    s = redact_token_prefix(&s, "AKIA");
    s = redact_token_prefix(&s, "sk-");
    s
}

/// `Bearer <token>` -> `Bearer [REDACTED]`, case-insensitive on `Bearer`.
fn redact_bearer(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    let mut rest_lower = lower.as_str();
    loop {
        let Some(idx) = rest_lower.find("bearer ") else {
            result.push_str(rest);
            break;
        };
        let after = idx + "bearer ".len();
        let token_end = rest[after..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .map(|i| after + i)
            .unwrap_or(rest.len());
        result.push_str(&rest[..after]);
        result.push_str(REDACTED);
        rest = &rest[token_end..];
        rest_lower = &rest_lower[token_end..];
    }
    result
}

/// `key = "value"`, `key: value`, `key=value` -> `key = [REDACTED]`.
/// A quoted value keeps its quotes; only the content is redacted.
fn redact_assignment(line: &str, keys: &[&str]) -> String {
    let lower = line.to_ascii_lowercase();
    for key in keys {
        if let Some(idx) = lower.find(key) {
            let after_key = &line[idx + key.len()..];
            let after_trimmed = after_key.trim_start();
            if let Some(sep) = after_trimmed.chars().next() {
                if sep == '=' || sep == ':' {
                    let value_start = after_trimmed[1..].trim_start();
                    if !value_start.is_empty() && value_start != REDACTED {
                        let prefix_len = line.len() - value_start.len();
                        let mut out = String::with_capacity(line.len());
                        out.push_str(&line[..prefix_len]);
                        out.push_str(&redact_value(value_start));
                        return out;
                    }
                }
            }
        }
    }
    line.to_string()
}

/// Redact a single value, preserving surrounding quotes.
/// `"hunter2"` -> `"[REDACTED]"`; `abc123` -> `[REDACTED]`.
fn redact_value(value_start: &str) -> String {
    let first = value_start.chars().next().unwrap_or(' ');
    if first == '"' || first == '\'' {
        let rest = &value_start[1..];
        return match rest.find(first) {
            Some(end) => format!("{first}{REDACTED}{}", &rest[end..]),
            None => format!("{first}{REDACTED}"),
        };
    }
    let value_end = value_start
        .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
        .unwrap_or(value_start.len());
    format!("{REDACTED}{}", &value_start[value_end..])
}

/// `Name: <value>` / `Name=<value>` headers -> value redacted.
fn redact_prefixed(line: &str, name: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let name_lower = name.to_ascii_lowercase();
    let Some(idx) = lower.find(&name_lower) else {
        return line.to_string();
    };
    let after = &line[idx + name.len()..];
    let trimmed = after.trim_start();
    if let Some(sep) = trimmed.chars().next() {
        if sep == ':' || sep == '=' {
            let value_start = trimmed[1..].trim_start();
            if !value_start.is_empty() {
                let prefix_len = line.len() - value_start.len();
                let mut out = String::with_capacity(line.len());
                out.push_str(&line[..prefix_len]);
                out.push_str(&redact_value(value_start));
                return out;
            }
        }
    }
    line.to_string()
}

/// A token starting with `prefix` runs to the next whitespace/quote.
fn redact_token_prefix(line: &str, prefix: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    loop {
        let Some(idx) = rest.find(prefix) else {
            result.push_str(rest);
            break;
        };
        // Only redact when the prefix starts a token (start of line, or
        // preceded by whitespace, quote, `=` or `:`).
        let at_token_start = idx == 0 || matches!(rest.as_bytes()[idx - 1], b' ' | b'\t' | b'"' | b'\'' | b'=' | b':');
        if !at_token_start {
            result.push_str(&rest[..idx + prefix.len()]);
            rest = &rest[idx + prefix.len()..];
            continue;
        }
        let after = idx + prefix.len();
        let token_end = rest[after..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .map(|i| after + i)
            .unwrap_or(rest.len());
        result.push_str(&rest[..idx]);
        result.push_str(REDACTED);
        rest = &rest[token_end..];
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_and_assignment_are_redacted() {
        let text = "Authorization: Bearer abc123secret\ntoken = \"hunter2\"\npassword: s3cret\n";
        let r = redact(text);
        assert!(!r.contains("abc123secret"));
        assert!(!r.contains("hunter2"));
        assert!(!r.contains("s3cret"));
        assert!(r.contains(REDACTED));
        assert!(r.contains("Authorization: Bearer"));
    }

    #[test]
    fn cloudflare_and_github_tokens_are_redacted() {
        let text = "CF-Access-Client-Secret: mysecret\nghp_abcdefghij1234567890\nAKIAIOSFODNN7EXAMPLE\n";
        let r = redact(text);
        assert!(!r.contains("mysecret"));
        assert!(!r.contains("ghp_abcdefghij"));
        assert!(!r.contains("AKIAIOSFODNN7EXAMPLE"));
    }

    #[test]
    fn private_key_and_plain_text() {
        let text = "-----BEGIN OPENSSH PRIVATE KEY-----\nplain log line, no secrets here\n";
        let r = redact(text);
        assert!(!r.contains("PRIVATE KEY"));
        assert!(r.contains("plain log line, no secrets here"));
    }

    #[test]
    fn plain_text_is_unchanged() {
        assert_eq!(redact("hello world\n"), "hello world\n");
    }
}
