//! Conexão com o terminal remoto e o `tmuxlive attach` em tela cheia.
//!
//! O terminal entra em modo raw e os bytes passam direto nos dois sentidos,
//! como numa conexão SSH. Para sair, use o detach do próprio tmux
//! (prefixo + `d`, por padrão `Ctrl-b d`): o servidor encerra a conexão e
//! voltamos ao terminal normal.

use std::io::Write;
#[cfg(unix)]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use tmuxlive_proto::ClientMsg;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest, http::header};

use crate::api::Client;

/// Restaura o terminal ao sair (inclusive em erro ou pânico).
struct RawMode;

impl RawMode {
    fn enable() -> Result<Self> {
        crossterm::terminal::enable_raw_mode().context("não foi possível colocar o terminal em modo raw")?;
        Ok(Self)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

/// Lê o stdin numa thread usando `poll` com timeout, para que ela termine
/// logo após o detach e não "roube" teclas de quem usar o terminal depois.
#[cfg(unix)]
fn spawn_stdin_reader(stop: Arc<AtomicBool>, tx: tokio::sync::mpsc::Sender<Vec<u8>>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while !stop.load(Ordering::Relaxed) {
            let mut pfd = libc::pollfd {
                fd: libc::STDIN_FILENO,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: pfd é um pollfd válido e vive durante a chamada.
            let ready = unsafe { libc::poll(&mut pfd, 1, 100) };
            if ready < 0 {
                if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                break;
            }
            if ready == 0 || stop.load(Ordering::Relaxed) {
                continue;
            }
            // SAFETY: buf é válido para escrita de buf.len() bytes.
            let n = unsafe { libc::read(libc::STDIN_FILENO, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            if tx.blocking_send(buf[..n as usize].to_vec()).is_err() {
                break;
            }
        }
    })
}

pub enum Ended {
    /// Detach normal ou sessão encerrada.
    Detached,
    /// Conexão caiu.
    Lost(String),
}

pub type WsStream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Abre o WebSocket do terminal remoto da sessão `sid` com o tamanho dado.
pub async fn connect(client: &Client, sid: u32, cols: u16, rows: u16) -> Result<WsStream> {
    let mut req = client.attach_url(sid, cols, rows)?.as_str().into_client_request()?;
    req.headers_mut()
        .insert(header::AUTHORIZATION, format!("Bearer {}", client.token()).parse()?);
    if let Some(access) = client.access() {
        for (name, value) in access.headers()? {
            req.headers_mut().insert(name, value.to_str()?.parse()?);
        }
    }

    match tokio_tungstenite::connect_async(req).await {
        Ok((ws, _)) => Ok(ws),
        Err(tokio_tungstenite::tungstenite::Error::Http(res)) => {
            let body = res.body().as_deref().map(String::from_utf8_lossy).unwrap_or_default();
            anyhow::bail!("o servidor recusou o attach ({}): {}", res.status(), body.trim());
        }
        Err(e) => Err(e).context("falha ao abrir o terminal remoto"),
    }
}

/// Attach em tela cheia (subcomando `tmuxlive attach`).
pub async fn run(client: &Client, sid: u32) -> Result<Ended> {
    #[cfg(windows)]
    let _ = crossterm::ansi_support::supports_ansi(); // liga as sequências VT no console do Windows
    let (cols, rows) = crossterm::terminal::size().unwrap_or((120, 32));
    let ws = connect(client, sid, cols, rows).await?;

    let raw = RawMode::enable()?;
    let ended = pump(ws).await?;
    if matches!(ended, Ended::Lost(_)) {
        // Se a conexão caiu, o tmux não teve chance de restaurar a tela:
        // sai da tela alternativa, desliga mouse e mostra o cursor.
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(b"\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1006l\x1b[?2004l\x1b[?25h\x1b[0m\r\n");
        let _ = stdout.flush();
    }
    drop(raw);
    Ok(ended)
}

fn resize_msg() -> Option<Message> {
    let (cols, rows) = crossterm::terminal::size().ok()?;
    let json = serde_json::to_string(&ClientMsg::Resize { cols, rows }).ok()?;
    Some(Message::Text(json.into()))
}

fn write_out(stdout: &mut std::io::Stdout, data: &[u8]) -> bool {
    stdout.write_all(data).and_then(|_| stdout.flush()).is_ok()
}

/// Unix: bytes crus do stdin (fiel a qualquer tecla) e SIGWINCH para redimensionar.
#[cfg(unix)]
async fn pump(ws: WsStream) -> Result<Ended> {
    use tokio::signal::unix::{SignalKind, signal};

    let (mut tx, mut rx) = ws.split();
    let stop = Arc::new(AtomicBool::new(false));
    let (in_tx, mut in_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    let reader = spawn_stdin_reader(stop.clone(), in_tx);
    let mut winch = signal(SignalKind::window_change())?;
    let mut stdout = std::io::stdout();

    let ended = loop {
        tokio::select! {
            input = in_rx.recv() => match input {
                Some(data) => {
                    if let Err(e) = tx.send(Message::Binary(data.into())).await { break Ended::Lost(e.to_string()); }
                }
                None => break Ended::Lost("stdin fechado".into()),
            },
            _ = winch.recv() => {
                if let Some(m) = resize_msg() { let _ = tx.send(m).await; }
            },
            msg = rx.next() => match msg {
                Some(Ok(Message::Binary(b))) => {
                    if !write_out(&mut stdout, &b) { break Ended::Lost("stdout fechado".into()); }
                }
                Some(Ok(Message::Close(_))) | None => break Ended::Detached,
                Some(Err(e)) => break Ended::Lost(e.to_string()),
                Some(Ok(_)) => {}
            },
        }
    };

    stop.store(true, Ordering::Relaxed);
    let _ = tx.close().await;
    let _ = tokio::task::spawn_blocking(move || reader.join()).await;
    Ok(ended)
}

/// Windows: o console não entrega bytes crus; as teclas vêm como eventos do
/// crossterm e são convertidas nas sequências de um terminal xterm.
#[cfg(windows)]
async fn pump(ws: WsStream) -> Result<Ended> {
    use crossterm::event::{Event, EventStream, KeyEventKind};

    let (mut tx, mut rx) = ws.split();
    let mut events = EventStream::new();
    let mut stdout = std::io::stdout();

    let ended = loop {
        tokio::select! {
            ev = events.next() => {
                let out = match ev {
                    Some(Ok(Event::Key(k))) if k.kind != KeyEventKind::Release => {
                        crate::live::encode_key(k, false).map(|b| Message::Binary(b.into()))
                    }
                    Some(Ok(Event::Paste(t))) => Some(Message::Binary(t.replace("\r\n", "\r").replace('\n', "\r").into_bytes().into())),
                    Some(Ok(Event::Resize(..))) => resize_msg(),
                    Some(Ok(_)) => None,
                    Some(Err(e)) => break Ended::Lost(e.to_string()),
                    None => break Ended::Lost("entrada do console fechada".into()),
                };
                if let Some(m) = out
                    && let Err(e) = tx.send(m).await
                {
                    break Ended::Lost(e.to_string());
                }
            },
            msg = rx.next() => match msg {
                Some(Ok(Message::Binary(b))) => {
                    if !write_out(&mut stdout, &b) { break Ended::Lost("stdout fechado".into()); }
                }
                Some(Ok(Message::Close(_))) | None => break Ended::Detached,
                Some(Err(e)) => break Ended::Lost(e.to_string()),
                Some(Ok(_)) => {}
            },
        }
    };

    let _ = tx.close().await;
    Ok(ended)
}
