//! API key storage for remote AI providers.
//!
//! Keys are **never** written to `client.toml` or to any log. Lookup order:
//! environment variable first (headless setups), then the system keyring
//! (Secret Service on Linux, Keychain on macOS, Credential Manager on
//! Windows). Saving and deleting always go to the keyring.
//!
//! The keyring may be unavailable (e.g. no secret service in headless
//! CI); every operation degrades to a plain error string, and callers
//! treat a missing key as "not configured" instead of failing hard.

/// Keyring service name for all TmuxLive AI keys.
pub const SERVICE: &str = "tmuxlive-ai";

/// Environment variable holding a provider's API key, if set.
pub fn api_key_env_var(key_id: &str) -> String {
    format!("TMUXLIVE_{}_API_KEY", key_id.to_ascii_uppercase())
}

/// Read a provider's API key: env var first, then the keyring.
/// Returns `None` when no key is configured anywhere. The key itself is
/// never logged by this function or its callers.
pub fn get_api_key(key_id: &str) -> Option<String> {
    if let Ok(key) = std::env::var(api_key_env_var(key_id)) {
        let key = key.trim().to_string();
        if !key.is_empty() {
            return Some(key);
        }
    }
    keyring::Entry::new(SERVICE, key_id)
        .ok()
        .and_then(|entry| entry.get_password().ok())
        .filter(|key| !key.trim().is_empty())
}

/// `true` when a key is configured (env var or keyring).
pub fn has_api_key(key_id: &str) -> bool {
    get_api_key(key_id).is_some()
}

/// Save a key to the system keyring. Fails with a plain message when the
/// keyring is unavailable; the key is never included in the message.
pub fn set_api_key(key_id: &str, key: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, key_id).map_err(|e| format!("keyring unavailable: {e}"))?;
    entry
        .set_password(key)
        .map_err(|e| format!("could not save API key: {e}"))
}

/// Delete a key from the system keyring. Missing keys are fine.
pub fn delete_api_key(key_id: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, key_id).map_err(|e| format!("keyring unavailable: {e}"))?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("could not delete API key: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_var_name_is_uppercase() {
        assert_eq!(api_key_env_var("openai"), "TMUXLIVE_OPENAI_API_KEY");
        assert_eq!(api_key_env_var("anthropic"), "TMUXLIVE_ANTHROPIC_API_KEY");
        assert_eq!(api_key_env_var("ollama"), "TMUXLIVE_OLLAMA_API_KEY");
    }

    #[test]
    fn env_var_key_is_returned() {
        // SAFETY: single-threaded test binary; the var is unique to tests.
        unsafe { std::env::set_var("TMUXLIVE_OPENAI_API_KEY", "sk-test-fake") };
        assert_eq!(get_api_key("openai").as_deref(), Some("sk-test-fake"));
        assert!(has_api_key("openai"));
        unsafe { std::env::remove_var("TMUXLIVE_OPENAI_API_KEY") };
    }
}
