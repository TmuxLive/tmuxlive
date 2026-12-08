# AI overview

AI in TmuxLive runs in the desktop app, never in `tmuxlive-server`.
The server stays minimal, listens only on loopback, and knows nothing
about AI.

## Principles

- **Opt-in, off by default.** `AiConfig.enabled` is `false` unless the
  user enables AI. With AI disabled, no provider is ever called. The
  settings live in `client.toml` under `[ai]` (AI settings dialog in the
  app's status bar); a config without `[ai]` loads with AI disabled.
- **Local first.** The default provider is `LocalStubProvider`: a
  deterministic, offline stub with no network I/O. An external provider
  is only used when the user configures one.
- **Secrets are redacted.** `privacy::redact` runs before any text
  reaches a provider: bearer tokens, Cloudflare Access secrets,
  `client.toml` tokens, GitHub tokens, `AKIA...` keys and private-key
  blocks become `[REDACTED]`. Redaction of secrets cannot be turned off.
- **Explicit approval.** `approval::Approval` classifies every proposed
  action as `Safe`, `NeedsConfirmation` or `Destructive`. Sending keys
  and killing a session, window or pane always require confirmation;
  destructive actions name the server and session.
- **Sessions never die because of AI.** AI never kills anything on its
  own and never closes a tab.

## Crate layout

`crates/ai` (`tmuxlive-ai`):

| Module | Responsibility |
|---|---|
| `provider` | `AiProvider` trait, `LocalStubProvider`, `AiError` |
| `config` | `AiConfig`, `ProviderKind` (opt-in, off by default) |
| `privacy` | `redact` — secret redaction before any provider call |
| `approval` | `Approval`, `Risk`, `classify_command` |
| `prompt` | `build_prompt` from redacted capture text, capped in size |
| `copilot` | Copilot service (explain / suggest, approval-gated) |
| `diagnosis` | Pattern detectors and session summaries |
| `search` | In-memory semantic search index over snapshots |
| `watchdog` | Background monitoring rules, grouped alerts |
| `nl_commands` | Natural-language intents mapped to API actions |
| `setup` | Connection-error diagnosis checklists |
| `runbooks` | Runbooks generated from recorded actions, saved locally |

Feature modules (`copilot`, `diagnosis`, `search`, `watchdog`,
`nl_commands`, `setup`, `runbooks`) are added by their own issues and
PRs, each building on this foundation.

## Data flow

```
pane capture (client::Client::capture)
  -> privacy::redact
  -> prompt::build_prompt (capped)
  -> AiProvider::complete (local stub by default)
  -> Approval (if the answer proposes an action)
  -> user confirms in the UI
  -> client::Client::send_keys / sessions API
```

The server API used by AI features is the existing public API
(`GET /api/tree`, `GET /api/panes/{id}/capture`,
`POST /api/panes/{id}/keys`, `POST /api/sessions`, ...). No new
server endpoint is needed for the AI features.
