//! `tmuxlive`: the TmuxLive app.
//!
//! Shows the servers saved in `client.toml` with their sessions, windows and
//! panes, and opens sessions in terminal tabs.

// on Windows, do not open a console window along with the app
#![cfg_attr(windows, windows_subsystem = "windows")]

mod ai_panel;
mod app;
mod fonts;
mod term;
mod theme;

use eframe::egui;
use tmuxlive_client::{i18n, t};

const ICON: &[u8] = include_bytes!("../../../packaging/desktop/tmuxlive.png");

fn main() -> eframe::Result {
    if std::env::args().skip(1).any(|a| a == "--version" || a == "-V") {
        println!("tmuxlive {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // language: the one chosen in the app (client.toml) or the system's
    let saved = tmuxlive_client::config::load().ok().and_then(|c| c.language);
    i18n::set(i18n::resolve(saved.as_deref()));

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()
        .unwrap_or_else(|e| panic!("{}: {e}", t!("error-runtime")));
    // the interface runs on this thread; `Live::open` calls tokio::spawn from here
    let _guard = rt.enter();
    let handle = rt.handle().clone();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("TmuxLive")
        .with_app_id("io.github.TmuxLive.tmuxlive")
        .with_inner_size([1200.0, 760.0])
        .with_min_inner_size([640.0, 400.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "TmuxLive",
        options,
        Box::new(move |cc| Ok(Box::new(app::DesktopApp::new(cc, handle)))),
    )
}
