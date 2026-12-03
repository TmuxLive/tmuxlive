//! TmuxLive client library, used by the desktop app: server API, saved
//! servers (`client.toml`), live terminal and auto-update.

pub mod api;
pub mod attach;
pub mod config;
pub mod errors;
pub mod i18n;
pub mod live;
pub mod update;
