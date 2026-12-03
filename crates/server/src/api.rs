//! Rotas REST + WebSocket.

use axum::{
    Json, Router,
    extract::{Path, Query, State, WebSocketUpgrade},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;

use tmuxlive_proto::{Created, ErrorBody, Info, Keys, NewSession, NewWindow, Rename, Scroll, Split};

use crate::{AppState, auth, terminal, tmux::TmuxError};

pub struct ApiError(TmuxError);

impl From<TmuxError> for ApiError {
    fn from(e: TmuxError) -> Self {
        Self(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            TmuxError::Invalid(_) => StatusCode::BAD_REQUEST,
            TmuxError::NotFound(_) => StatusCode::NOT_FOUND,
            TmuxError::Command(_) => StatusCode::UNPROCESSABLE_ENTITY,
            TmuxError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (
            status,
            Json(ErrorBody {
                error: self.0.to_string(),
            }),
        )
            .into_response()
    }
}

type ApiResult = Result<Response, ApiError>;

fn ok<T: serde::Serialize>(v: T) -> ApiResult {
    Ok(Json(v).into_response())
}

fn done() -> ApiResult {
    ok(json!({ "ok": true }))
}

pub fn router(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/info", get(info))
        .route("/api/tree", get(tree))
        .route("/api/sessions", get(list_sessions).post(create_session))
        .route(
            "/api/sessions/{sid}",
            axum::routing::patch(rename_session).delete(kill_session),
        )
        .route("/api/sessions/{sid}/windows", get(list_windows).post(create_window))
        .route(
            "/api/windows/{wid}",
            axum::routing::patch(rename_window).delete(kill_window),
        )
        .route("/api/windows/{wid}/select", post(select_window))
        .route("/api/windows/{wid}/panes", get(list_panes))
        .route("/api/panes/{pid}", axum::routing::delete(kill_pane))
        .route("/api/panes/{pid}/split", post(split_pane))
        .route("/api/panes/{pid}/select", post(select_pane))
        .route("/api/panes/{pid}/zoom", post(zoom_pane))
        .route("/api/panes/{pid}/scroll", post(scroll_pane))
        .route("/api/panes/{pid}/keys", post(send_keys))
        .route("/api/panes/{pid}/capture", get(capture_pane))
        .route("/ws/attach/{sid}", get(attach))
        .route_layer(axum::middleware::from_fn_with_state(state, auth::require_auth))
}

// ---------- Geral ----------

async fn info(State(st): State<AppState>) -> ApiResult {
    let version = st
        .tmux
        .version()
        .await
        .unwrap_or_else(|e| format!("indisponível ({e})"));
    ok(Info {
        tmux: version,
        server: env!("CARGO_PKG_VERSION").into(),
    })
}

async fn tree(State(st): State<AppState>) -> ApiResult {
    ok(st.tmux.tree().await?)
}

// ---------- Sessões ----------

async fn list_sessions(State(st): State<AppState>) -> ApiResult {
    ok(st.tmux.list_sessions().await?)
}

async fn create_session(State(st): State<AppState>, Json(b): Json<NewSession>) -> ApiResult {
    let id = st
        .tmux
        .new_session(b.name.trim(), b.cwd.as_deref(), b.command.as_deref())
        .await?;
    Ok((StatusCode::CREATED, Json(Created { id })).into_response())
}

async fn rename_session(State(st): State<AppState>, Path(sid): Path<u32>, Json(b): Json<Rename>) -> ApiResult {
    st.tmux.rename_session(sid, b.name.trim()).await?;
    done()
}

async fn kill_session(State(st): State<AppState>, Path(sid): Path<u32>) -> ApiResult {
    st.tmux.kill_session(sid).await?;
    done()
}

// ---------- Janelas ----------

async fn list_windows(State(st): State<AppState>, Path(sid): Path<u32>) -> ApiResult {
    ok(st.tmux.list_windows(Some(sid)).await?)
}

async fn create_window(State(st): State<AppState>, Path(sid): Path<u32>, Json(b): Json<NewWindow>) -> ApiResult {
    let name = b.name.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let id = st
        .tmux
        .new_window(sid, name, b.cwd.as_deref(), b.command.as_deref())
        .await?;
    Ok((StatusCode::CREATED, Json(Created { id })).into_response())
}

async fn rename_window(State(st): State<AppState>, Path(wid): Path<u32>, Json(b): Json<Rename>) -> ApiResult {
    st.tmux.rename_window(wid, b.name.trim()).await?;
    done()
}

async fn select_window(State(st): State<AppState>, Path(wid): Path<u32>) -> ApiResult {
    st.tmux.select_window(wid).await?;
    done()
}

async fn kill_window(State(st): State<AppState>, Path(wid): Path<u32>) -> ApiResult {
    st.tmux.kill_window(wid).await?;
    done()
}

// ---------- Painéis ----------

#[derive(Deserialize)]
struct CaptureQuery {
    lines: Option<u32>,
    #[serde(default)]
    escapes: bool,
}

async fn list_panes(State(st): State<AppState>, Path(wid): Path<u32>) -> ApiResult {
    ok(st.tmux.list_panes(Some(wid)).await?)
}

async fn split_pane(State(st): State<AppState>, Path(pid): Path<u32>, Json(b): Json<Split>) -> ApiResult {
    let id = st
        .tmux
        .split_pane(pid, b.horizontal, b.cwd.as_deref(), b.command.as_deref())
        .await?;
    Ok((StatusCode::CREATED, Json(Created { id })).into_response())
}

async fn select_pane(State(st): State<AppState>, Path(pid): Path<u32>) -> ApiResult {
    st.tmux.select_pane(pid).await?;
    done()
}

async fn zoom_pane(State(st): State<AppState>, Path(pid): Path<u32>) -> ApiResult {
    st.tmux.zoom_pane(pid).await?;
    done()
}

async fn scroll_pane(State(st): State<AppState>, Path(pid): Path<u32>, Json(b): Json<Scroll>) -> ApiResult {
    st.tmux.scroll_pane(pid, b.lines).await?;
    done()
}

async fn kill_pane(State(st): State<AppState>, Path(pid): Path<u32>) -> ApiResult {
    st.tmux.kill_pane(pid).await?;
    done()
}

async fn send_keys(State(st): State<AppState>, Path(pid): Path<u32>, Json(b): Json<Keys>) -> ApiResult {
    st.tmux.send_keys(pid, &b.keys, b.literal, b.enter).await?;
    done()
}

async fn capture_pane(State(st): State<AppState>, Path(pid): Path<u32>, Query(q): Query<CaptureQuery>) -> ApiResult {
    let text = st.tmux.capture_pane(pid, q.lines.unwrap_or(200), q.escapes).await?;
    Ok(([("content-type", "text/plain; charset=utf-8")], text).into_response())
}

// ---------- Terminal ao vivo ----------

#[derive(Deserialize)]
struct AttachQuery {
    cols: Option<u16>,
    rows: Option<u16>,
}

async fn attach(
    State(st): State<AppState>,
    Path(sid): Path<u32>,
    Query(q): Query<AttachQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    st.tmux.ensure_exit_guard(true).await;
    if !st.tmux.has_session(sid).await {
        return ApiError(TmuxError::NotFound(format!("sessão ${sid}"))).into_response();
    }
    let tmux = st.tmux.clone();
    let active = st.activity.enter();
    let (cols, rows) = (q.cols.unwrap_or(120), q.rows.unwrap_or(32));
    ws.on_upgrade(move |socket| async move {
        let _active = active; // conta este terminal enquanto ele estiver aberto
        tracing::info!(session = sid, "cliente anexado");
        if let Err(e) = terminal::bridge(socket, tmux, sid, cols, rows).await {
            tracing::warn!(session = sid, "erro no terminal: {e:#}");
        }
        tracing::info!(session = sid, "cliente desanexado");
    })
}
