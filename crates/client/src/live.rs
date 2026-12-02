//! Terminal remoto embutido na TUI.
//!
//! A saída do tmux remoto é interpretada por um emulador vt100 local e
//! desenhada dentro do painel de prévia. As teclas recebidas pela TUI são
//! convertidas de volta para as sequências que um terminal real enviaria.

use std::sync::{Arc, Mutex};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use futures_util::{SinkExt, StreamExt};
use tmuxlive_proto::ClientMsg;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::{api::Client, attach};

/// Linhas de histórico mantidas localmente (o histórico de verdade fica no tmux).
const SCROLLBACK: usize = 0;

pub enum Outgoing {
    Data(Vec<u8>),
    Resize { cols: u16, rows: u16 },
}

/// Eventos da conexão para o loop da TUI. `generation` identifica a conexão, para
/// ignorar eventos atrasados de uma conexão anterior.
pub enum LiveEvent {
    Connected { generation: u64 },
    Output,
    Closed { generation: u64, error: Option<String> },
}

pub struct Live {
    pub generation: u64,
    pub sid: u32,
    pub name: String,
    pub connected: bool,
    pub parser: Arc<Mutex<vt100::Parser>>,
    out: mpsc::UnboundedSender<Outgoing>,
    size: (u16, u16), // (cols, rows)
}

impl Live {
    /// Inicia a conexão em segundo plano. Ao descartar o `Live`, a conexão é
    /// fechada e o servidor desanexa o cliente tmux (a sessão continua).
    pub fn open(
        client: Client,
        generation: u64,
        sid: u32,
        name: String,
        cols: u16,
        rows: u16,
        events: mpsc::UnboundedSender<LiveEvent>,
    ) -> Self {
        let (cols, rows) = (cols.max(10), rows.max(3));
        let parser = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, SCROLLBACK)));
        let (out, mut out_rx) = mpsc::unbounded_channel::<Outgoing>();
        let p = parser.clone();

        tokio::spawn(async move {
            let ws = match attach::connect(&client, sid, cols, rows).await {
                Ok(ws) => ws,
                Err(e) => {
                    let _ = events.send(LiveEvent::Closed {
                        generation,
                        error: Some(format!("{e:#}")),
                    });
                    return;
                }
            };
            let _ = events.send(LiveEvent::Connected { generation });
            let (mut tx, mut rx) = ws.split();
            let error = loop {
                tokio::select! {
                    o = out_rx.recv() => {
                        let msg = match o {
                            Some(Outgoing::Data(d)) => Message::Binary(d.into()),
                            Some(Outgoing::Resize { cols, rows }) => {
                                let json = serde_json::to_string(&ClientMsg::Resize { cols, rows }).unwrap_or_default();
                                Message::Text(json.into())
                            }
                            None => { let _ = tx.close().await; return; } // fechado pela TUI
                        };
                        if let Err(e) = tx.send(msg).await { break Some(e.to_string()); }
                    }
                    m = rx.next() => match m {
                        Some(Ok(Message::Binary(b))) => {
                            if let Ok(mut parser) = p.lock() { parser.process(&b); }
                            let _ = events.send(LiveEvent::Output);
                        }
                        Some(Ok(Message::Close(_))) | None => break None,
                        Some(Err(e)) => break Some(e.to_string()),
                        Some(Ok(_)) => {}
                    },
                }
            };
            let _ = events.send(LiveEvent::Closed { generation, error });
        });

        Self {
            generation,
            sid,
            name,
            connected: false,
            parser,
            out,
            size: (cols, rows),
        }
    }

    pub fn send(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            let _ = self.out.send(Outgoing::Data(bytes));
        }
    }

    pub fn send_key(&self, k: KeyEvent) {
        let app_cursor = self
            .parser
            .lock()
            .map(|p| p.screen().application_cursor())
            .unwrap_or(false);
        if let Some(bytes) = encode_key(k, app_cursor) {
            self.send(bytes);
        }
    }

    pub fn paste(&self, text: &str) {
        let bracketed = self
            .parser
            .lock()
            .map(|p| p.screen().bracketed_paste())
            .unwrap_or(false);
        // terminais enviam quebras de linha coladas como CR
        let body = text.replace("\r\n", "\r").replace('\n', "\r");
        let data = if bracketed {
            format!("\x1b[200~{body}\x1b[201~")
        } else {
            body
        };
        self.send(data.into_bytes());
    }

    /// Ajusta o tamanho local e remoto quando a área de desenho muda.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let (cols, rows) = (cols.max(10), rows.max(3));
        if (cols, rows) == self.size {
            return;
        }
        self.size = (cols, rows);
        if let Ok(mut p) = self.parser.lock() {
            p.screen_mut().set_size(rows, cols);
        }
        let _ = self.out.send(Outgoing::Resize { cols, rows });
    }
}

/// Converte uma tecla em bytes, como um xterm faria.
pub fn encode_key(k: KeyEvent, app_cursor: bool) -> Option<Vec<u8>> {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    // parâmetro de modificadores do xterm: 1 + shift + 2*alt + 4*ctrl
    let m = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);

    // teclas de cursor: CSI <letra>, SS3 <letra> (modo aplicação) ou CSI 1;m <letra>
    let cursor = |c: char| -> Vec<u8> {
        if m > 1 {
            format!("\x1b[1;{m}{c}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        }
    };
    // teclas de edição: CSI n ~ ou CSI n;m ~
    let tilde = |n: u8| -> Vec<u8> {
        if m > 1 {
            format!("\x1b[{n};{m}~").into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };

    let mut bytes = match k.code {
        KeyCode::Char(c) => {
            if ctrl {
                vec![ctrl_byte(c)?]
            } else {
                c.to_string().into_bytes()
            }
        }
        KeyCode::Enter => vec![b'\r'],
        KeyCode::Tab => vec![b'\t'],
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Backspace => vec![if ctrl { 0x08 } else { 0x7f }],
        KeyCode::Esc => vec![0x1b],
        KeyCode::Up => return Some(cursor('A')),
        KeyCode::Down => return Some(cursor('B')),
        KeyCode::Right => return Some(cursor('C')),
        KeyCode::Left => return Some(cursor('D')),
        KeyCode::Home => return Some(cursor('H')),
        KeyCode::End => return Some(cursor('F')),
        KeyCode::Insert => return Some(tilde(2)),
        KeyCode::Delete => return Some(tilde(3)),
        KeyCode::PageUp => return Some(tilde(5)),
        KeyCode::PageDown => return Some(tilde(6)),
        KeyCode::F(n @ 1..=4) => {
            let c = (b'P' + (n - 1)) as char;
            return Some(
                if m > 1 {
                    format!("\x1b[1;{m}{c}")
                } else {
                    format!("\x1bO{c}")
                }
                .into_bytes(),
            );
        }
        KeyCode::F(n @ 5..=12) => {
            const CODES: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            return Some(tilde(CODES[(n - 5) as usize]));
        }
        _ => return None,
    };
    if alt {
        bytes.insert(0, 0x1b);
    }
    Some(bytes)
}

fn ctrl_byte(c: char) -> Option<u8> {
    Some(match c.to_ascii_lowercase() {
        c @ 'a'..='z' => c as u8 - b'a' + 1,
        '@' | ' ' | '2' => 0,
        '[' | '3' => 0x1b,
        '\\' | '4' => 0x1c,
        ']' | '5' => 0x1d,
        '^' | '6' => 0x1e,
        '_' | '7' | '/' => 0x1f,
        '8' | '?' => 0x7f,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, m: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, m)
    }
    const N: KeyModifiers = KeyModifiers::NONE;

    #[test]
    fn plain_and_ctrl() {
        assert_eq!(encode_key(key(KeyCode::Char('a'), N), false).unwrap(), b"a");
        assert_eq!(encode_key(key(KeyCode::Char('ç'), N), false).unwrap(), "ç".as_bytes());
        assert_eq!(
            encode_key(key(KeyCode::Char('A'), KeyModifiers::SHIFT), false).unwrap(),
            b"A"
        );
        assert_eq!(
            encode_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL), false).unwrap(),
            [3]
        );
        assert_eq!(
            encode_key(key(KeyCode::Char('b'), KeyModifiers::CONTROL), false).unwrap(),
            [2]
        );
        assert_eq!(
            encode_key(key(KeyCode::Char(' '), KeyModifiers::CONTROL), false).unwrap(),
            [0]
        );
        assert_eq!(
            encode_key(key(KeyCode::Char('x'), KeyModifiers::ALT), false).unwrap(),
            b"\x1bx"
        );
        assert_eq!(encode_key(key(KeyCode::Enter, N), false).unwrap(), b"\r");
        assert_eq!(encode_key(key(KeyCode::Backspace, N), false).unwrap(), [0x7f]);
    }

    #[test]
    fn cursor_and_function_keys() {
        assert_eq!(encode_key(key(KeyCode::Up, N), false).unwrap(), b"\x1b[A");
        assert_eq!(encode_key(key(KeyCode::Up, N), true).unwrap(), b"\x1bOA");
        assert_eq!(
            encode_key(key(KeyCode::Right, KeyModifiers::CONTROL), true).unwrap(),
            b"\x1b[1;5C"
        );
        assert_eq!(encode_key(key(KeyCode::Delete, N), false).unwrap(), b"\x1b[3~");
        assert_eq!(
            encode_key(key(KeyCode::PageUp, KeyModifiers::SHIFT), false).unwrap(),
            b"\x1b[5;2~"
        );
        assert_eq!(encode_key(key(KeyCode::F(1), N), false).unwrap(), b"\x1bOP");
        assert_eq!(encode_key(key(KeyCode::F(5), N), false).unwrap(), b"\x1b[15~");
        assert_eq!(encode_key(key(KeyCode::F(12), N), false).unwrap(), b"\x1b[24~");
        assert_eq!(
            encode_key(key(KeyCode::BackTab, KeyModifiers::SHIFT), false).unwrap(),
            b"\x1b[Z"
        );
    }
}
