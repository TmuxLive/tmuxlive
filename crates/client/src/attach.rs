//! Conexão WebSocket com o terminal remoto de uma sessão.

use anyhow::{Context, Result};
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, http::header};

use crate::{api::Client, t};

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
            anyhow::bail!(t!(
                "error-attach-refused",
                status = res.status().to_string(),
                body = body.trim()
            ));
        }
        Err(e) => Err(e).with_context(|| t!("error-attach-failed")),
    }
}
