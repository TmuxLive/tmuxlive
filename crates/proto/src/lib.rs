//! Types exchanged between `tmuxlive-server` and the `tmuxlive` app.
//!
//! IDs are the numbers of tmux's unique IDs: session `$3` → `3`,
//! window `@5` → `5`, pane `%7` → `7`.

use serde::{Deserialize, Serialize};

// ---------------- Modelo ----------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: u32,
    pub name: String,
    pub windows: u32,
    pub attached: u32,
    pub created: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Window {
    pub id: u32,
    pub session_id: u32,
    pub index: u32,
    pub name: String,
    pub panes: u32,
    pub active: bool,
    pub layout: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pane {
    pub id: u32,
    pub window_id: u32,
    pub session_id: u32,
    pub index: u32,
    pub active: bool,
    pub width: u32,
    pub height: u32,
    pub pid: u32,
    pub dead: bool,
    pub current_path: String,
    pub current_command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeSession {
    #[serde(flatten)]
    pub session: Session,
    pub window_list: Vec<TreeWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeWindow {
    #[serde(flatten)]
    pub window: Window,
    pub pane_list: Vec<Pane>,
}

impl TreeSession {
    /// Active pane of the active window.
    pub fn active_pane(&self) -> Option<&Pane> {
        self.window_list
            .iter()
            .find(|w| w.window.active)
            .and_then(TreeWindow::active_pane)
    }
}

impl TreeWindow {
    pub fn active_pane(&self) -> Option<&Pane> {
        self.pane_list.iter().find(|p| p.active).or(self.pane_list.first())
    }
}

// ---------------- Requests / responses ----------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub tmux: String,
    pub server: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Created {
    pub id: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewSession {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewWindow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rename {
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Split {
    /// `true` = side by side (`split-window -h`); `false` = top/bottom.
    #[serde(default)]
    pub horizontal: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

/// Scrolls a pane's history: `lines > 0` goes back (enters tmux copy-mode),
/// `lines < 0` goes forward (and leaves copy-mode at the end).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Scroll {
    pub lines: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keys {
    #[serde(default)]
    pub keys: String,
    /// `true`: types the text as is; `false`: tmux key names (e.g. `C-c`).
    #[serde(default = "yes")]
    pub literal: bool,
    #[serde(default)]
    pub enter: bool,
}

fn yes() -> bool {
    true
}

// ---------------- Terminal (WebSocket) ----------------

/// Client text messages on the `/ws/attach/{sid}` WebSocket.
/// Typed bytes go in binary messages; terminal output comes back as binary.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ClientMsg {
    Resize { cols: u16, rows: u16 },
    Input { data: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_roundtrip_flatten() {
        let json = r#"[{"id":1,"name":"dev","windows":1,"attached":0,"created":0,
            "window_list":[{"id":2,"session_id":1,"index":0,"name":"sh","panes":1,"active":true,"layout":"x",
            "pane_list":[{"id":3,"window_id":2,"session_id":1,"index":0,"active":true,"width":80,"height":24,
            "pid":9,"dead":false,"current_path":"/","current_command":"zsh"}]}]}]"#;
        let t: Vec<TreeSession> = serde_json::from_str(json).unwrap();
        assert_eq!(t[0].session.name, "dev");
        assert_eq!(t[0].active_pane().unwrap().id, 3);
    }

    #[test]
    fn keys_defaults() {
        let k: Keys = serde_json::from_str(r#"{"keys":"ls"}"#).unwrap();
        assert!(k.literal && !k.enter);
    }
}
