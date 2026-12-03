//! Biblioteca do cliente TmuxLive, usada pelo app gráfico: API do servidor,
//! servidores salvos (`client.toml`), terminal ao vivo e auto-update.

pub mod api;
pub mod attach;
pub mod config;
pub mod errors;
pub mod i18n;
pub mod live;
pub mod update;
