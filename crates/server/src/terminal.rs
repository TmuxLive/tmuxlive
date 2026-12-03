//! Ponte WebSocket <-> PTY rodando `tmux attach-session`.
//!
//! Cada `tmuxlive attach` vira um cliente tmux real. Ao desconectar,
//! apenas esse cliente é encerrado; a sessão continua viva no servidor.
//!
//! Protocolo:
//!   cliente -> servidor: mensagens binárias = bytes digitados;
//!                        texto JSON `{"type":"resize","cols":N,"rows":N}`.
//!   servidor -> cliente: mensagens binárias = saída do terminal.
//!
//! O servidor manda um ping a cada `KEEPALIVE`: proxies como o Cloudflare
//! Tunnel encerram WebSockets sem tráfego por ~100 s, o que derrubaria um
//! terminal parado.

use std::io::{Read, Write};

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use tmuxlive_proto::ClientMsg;

use crate::tmux::Tmux;

/// Intervalo entre pings no WebSocket (abaixo do timeout ocioso de proxies).
const KEEPALIVE: std::time::Duration = std::time::Duration::from_secs(30);

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.clamp(10, 1000),
        rows: rows.clamp(5, 500),
        pixel_width: 0,
        pixel_height: 0,
    }
}

pub async fn bridge(socket: WebSocket, tmux: Tmux, session: u32, cols: u16, rows: u16) -> anyhow::Result<()> {
    let pair = native_pty_system().openpty(size(cols, rows))?;

    let (bin, base) = tmux.base_command();
    let mut cmd = CommandBuilder::new(bin);
    cmd.args(base);
    cmd.args(["attach-session", "-t", &format!("${session}")]);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env_remove("TMUX");
    if let Ok(home) = std::env::var("HOME") {
        cmd.cwd(home);
    }

    let mut child = pair.slave.spawn_command(cmd)?;
    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let master = pair.master;

    // PTY -> WebSocket (thread bloqueante)
    let (out_tx, mut out_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if out_tx.blocking_send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });

    // WebSocket -> PTY (thread bloqueante)
    let (in_tx, in_rx) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        while let Ok(data) = in_rx.recv() {
            if writer.write_all(&data).and_then(|_| writer.flush()).is_err() {
                break;
            }
        }
    });

    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut keepalive = tokio::time::interval_at(tokio::time::Instant::now() + KEEPALIVE, KEEPALIVE);
    loop {
        tokio::select! {
            _ = keepalive.tick() => {
                if ws_tx.send(Message::Ping(Default::default())).await.is_err() { break; }
            },
            out = out_rx.recv() => match out {
                Some(data) => {
                    if ws_tx.send(Message::Binary(data.into())).await.is_err() { break; }
                }
                None => break, // tmux saiu (sessão encerrada ou detach)
            },
            msg = ws_rx.next() => match msg {
                Some(Ok(Message::Binary(b))) => { let _ = in_tx.send(b.to_vec()); }
                Some(Ok(Message::Text(t))) => match serde_json::from_str::<ClientMsg>(t.as_str()) {
                    Ok(ClientMsg::Resize { cols, rows }) => { let _ = master.resize(size(cols, rows)); }
                    Ok(ClientMsg::Input { data }) => { let _ = in_tx.send(data.into_bytes()); }
                    Err(_) => {}
                },
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
        }
    }

    let _ = child.kill();
    drop(in_tx);
    let _ = tokio::task::spawn_blocking(move || child.wait()).await;
    let _ = ws_tx.send(Message::Close(None)).await;
    Ok(())
}
