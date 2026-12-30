//! # Local HTTP REST API, WebSocket Live Sync, Streamable HTTP MCP & Embedded Web UI
//!
//! Powered by `axum` 0.8 and `rust-embed`, this module serves the entire local
//! E.I.S.L.E.R. experience from a single Rust binary with zero external runtime
//! dependencies and zero outbound network requests:
//!
//! ## REST API Routes
//! - `GET  /api/health`             — Runtime status, active board metadata, MCP activity count
//! - `GET  /api/summary`            — Active board dimensions, dynamic layers, counts
//! - `GET  /api/board`              — Full `RenderPayload` for the Canvas2D Web UI renderer
//! - `POST /api/load`               — Load a local `.brd`, `.zip`, or project folder by path
//! - `POST /api/upload`             — Multipart in-memory upload up to 250 MB (`.brd` or `.zip`)
//! - `POST /api/load-demo`          — Load bundled synthetic demo board (`examples/eisler-atlas-m1.brd`)
//! - `GET  /api/search/components`  — Fuzzy component search (`?q=...&side=...&limit=...`)
//! - `GET  /api/component/{refdes}` — Full component geometry and pin-to-net dossier
//! - `GET  /api/search/nets`        — Ranked net search (`?q=...&min_pads=...&limit=...`)
//! - `GET  /api/net/{*net_name}`    — Full net pin list with optional category grouping (`?group_by_type=true`)
//! - `GET  /api/nearby`             — R-tree radial proximity lookup (`?refdes=...&radius_mm=...&side=...`)
//! - `GET  /api/power-landmarks`    — Generic heuristic power inductors, shunts, jumpers & rails
//! - `GET  /api/hit-test`           — O(log N) pad/via/component hit-test (`?x=...&y=...&side=...&tolerance=...`)
//! - `GET  /api/disclaimers`        — Independent read-only PCB reader disclaimers markdown
//!
//! ## Embedded MCP & Live WebSocket Routes
//! - `POST /mcp`                    — Streamable HTTP JSON-RPC 2.0 MCP endpoint (`202 Accepted` on notifications)
//! - `GET  /ws`                     — Live WebSocket forwarding `hello`, `board_loaded`, `viewer_focus`, and `pong`
//!
//! ## Embedded Static Web UI
//! - `GET  /` & SPA fallback        — Serves compiled assets embedded from `../../web/dist` via `rust-embed`

use std::path::PathBuf;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use eisler_core::{load_project_from_bytes, query, BoardSide, ProjectError};
use futures_util::{SinkExt, StreamExt};
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;
use tracing::{debug, info, warn};

use crate::state::{
    find_demo_board_path, load_disclaimers_markdown, load_path_into_state, AppState,
    SERVER_VERSION,
};

/// Maximum upload size accepted by `POST /api/upload` (250 MiB) to comfortably support
/// large high-layer motherboard `.brd` files and nested `.zip` boardview archives.
const MAX_UPLOAD_BYTES: usize = 250 * 1024 * 1024;

/// Compiled static Web UI assets embedded directly inside the `eisler` binary at build time.
///
/// Path is resolved relative to `crates/eisler-cli/Cargo.toml` -> `<workspace>/web/dist`.
#[derive(RustEmbed)]
#[folder = "../../web/dist"]
struct WebAssets;

/// Structured JSON error response returned by REST API handlers.
struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    /// Creates an [`ApiError`] with an HTTP status code and human-readable message.
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    /// Standard `404 Not Found` error when a board has not been loaded yet.
    fn no_board() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "No PCB project is currently loaded. Open a .brd, .zip, or project folder first.",
        )
    }

    /// Maps a [`ProjectError`] from `eisler-core` into an appropriate HTTP status code.
    fn from_project_error(err: ProjectError) -> Self {
        let status = match &err {
            ProjectError::NotFound(_) => StatusCode::NOT_FOUND,
            ProjectError::NoBoardFileFound(_)
            | ProjectError::Zip { .. }
            | ProjectError::Parse(_) => StatusCode::BAD_REQUEST,
            ProjectError::Io { .. } => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self::new(status, err.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({
                "error": self.message
            })),
        )
            .into_response()
    }
}

/// JSON request body for `POST /api/load`.
#[derive(Debug, Deserialize)]
struct LoadPathBody {
    /// Filesystem path to a `.brd` file, `.zip` archive, or local board project folder.
    path: String,
}

/// Query parameters for `GET /api/search/components`.
#[derive(Debug, Deserialize)]
struct SearchComponentsQuery {
    /// Optional fuzzy query string (defaults to `""` to return top components).
    #[serde(default)]
    q: String,
    /// Optional board side filter (`"TOP"` or `"BOTTOM"`).
    side: Option<String>,
    /// Maximum number of results to return (defaults to `50`).
    limit: Option<usize>,
}

/// Query parameters for `GET /api/search/nets`.
#[derive(Debug, Deserialize)]
struct SearchNetsQuery {
    /// Optional net name pattern / substring (defaults to `""`).
    #[serde(default)]
    q: String,
    /// Minimum connected pad count (defaults to `1`).
    min_pads: Option<usize>,
    /// Maximum number of nets to return (defaults to `50`).
    limit: Option<usize>,
}

/// Query parameters for `GET /api/net/{*net_name}`.
#[derive(Debug, Deserialize)]
struct GetNetQuery {
    /// When `true` (default), group connected endpoints by generic component category.
    group_by_type: Option<bool>,
}

/// Query parameters for `GET /api/nearby`.
#[derive(Debug, Deserialize)]
struct NearbyQuery {
    /// Origin component reference designator.
    refdes: String,
    /// Radial search distance in millimeters (defaults to `10.0` mm).
    radius_mm: Option<f64>,
    /// Optional board side filter (`"TOP"` or `"BOTTOM"`).
    side: Option<String>,
}

/// Query parameters for `GET /api/hit-test`.
#[derive(Debug, Deserialize)]
struct HitTestQuery {
    /// World-space cursor X coordinate in millimeters.
    x: f64,
    /// World-space cursor Y coordinate in millimeters.
    y: f64,
    /// Optional active viewing side (`"TOP"` or `"BOTTOM"`).
    side: Option<String>,
    /// Optional click/hover pick radius tolerance in millimeters (defaults to `0.5` mm).
    tolerance: Option<f64>,
}

/// Builds the complete `axum::Router` combining REST APIs, Streamable HTTP `/mcp`,
/// live `/ws` WebSocket sync, and embedded static Web UI assets.
pub fn build_router(state: AppState) -> Router {
    // Isolate the 250 MiB body limit exclusively on `/api/upload` so ordinary JSON
    // endpoints continue to enjoy Axum's default 2 MiB body protection.
    let upload_route = Router::new()
        .route("/api/upload", post(api_upload))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES));

    Router::new()
        // --- REST Inspection & Loading APIs ---
        .route("/api/health", get(api_health))
        .route("/api/summary", get(api_summary))
        .route("/api/board", get(api_board))
        .route("/api/load", post(api_load))
        .route("/api/load-demo", post(api_load_demo))
        .route("/api/search/components", get(api_search_components))
        .route("/api/component/{refdes}", get(api_get_component))
        .route("/api/search/nets", get(api_search_nets))
        // Wildcard capture `{*net_name}` handles both ordinary nets (`+3V3_ALW`) and
        // real-world schematic net names containing slashes (e.g. `SPI/CS_N`).
        .route("/api/net/{*net_name}", get(api_get_net))
        .route("/api/nearby", get(api_nearby))
        .route("/api/power-landmarks", get(api_power_landmarks))
        .route("/api/hit-test", get(api_hit_test))
        .route("/api/disclaimers", get(api_disclaimers))
        .merge(upload_route)
        // --- Embedded Streamable HTTP MCP Server ---
        .route("/mcp", post(mcp_http_handler))
        // --- Live WebSocket Viewer Sync ---
        .route("/ws", get(ws_upgrade_handler))
        // --- Embedded Static Web UI (Root + SPA Fallback) ---
        .route("/", get(serve_embedded_index))
        .fallback(get(serve_embedded_asset))
        // Permissive local CORS enables smooth Vite frontend dev server integration
        // while keeping the server bound strictly to local loopback by default.
        .layer(CorsLayer::permissive())
        .with_state(state)
}

/// Parses an optional side query parameter (`"TOP"` / `"BOTTOM"`), rejecting invalid tokens.
fn parse_side_param(raw: Option<&str>) -> Result<Option<BoardSide>, ApiError> {
    let Some(token) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    BoardSide::parse_loose(token)
        .map(Some)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                format!("Invalid side '{token}'; expected 'TOP' or 'BOTTOM'."),
            )
        })
}

// ============================================================================
// REST API Handlers
// ============================================================================

/// `GET /api/health` — Returns runtime health, version, loaded board status, and live counters.
async fn api_health(State(state): State<AppState>) -> Json<crate::state::HealthStatus> {
    Json(state.health_snapshot().await)
}

/// `GET /api/summary` — Returns [`eisler_core::BoardSummary`] for the currently loaded board.
async fn api_summary(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let summary = state.summary().await.ok_or_else(ApiError::no_board)?;
    Ok(Json(
        serde_json::to_value(summary).expect("BoardSummary serialization is infallible"),
    ))
}

/// `GET /api/board` — Returns the complete [`eisler_core::RenderPayload`] for the Web UI Canvas2D renderer.
async fn api_board(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let payload = {
        let guard = state.project.read().await;
        let project = guard.as_ref().ok_or_else(ApiError::no_board)?;
        project.board.to_render_payload()
    };
    Ok(Json(
        serde_json::to_value(payload).expect("RenderPayload serialization is infallible"),
    ))
}

/// `POST /api/load` — Loads any `.brd`, `.zip`, or local project folder supplied in `{ "path": "..." }`.
async fn api_load(
    State(state): State<AppState>,
    Json(body): Json<LoadPathBody>,
) -> Result<Json<Value>, ApiError> {
    let trimmed = body.path.trim();
    if trimmed.is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Field 'path' must not be empty.",
        ));
    }

    info!(path = trimmed, "Loading PCB project via POST /api/load");
    let summary = load_path_into_state(&state, PathBuf::from(trimmed))
        .await
        .map_err(ApiError::from_project_error)?;

    Ok(Json(
        serde_json::to_value(summary).expect("BoardSummary serialization is infallible"),
    ))
}

/// `POST /api/upload` — Accepts a multipart file upload (up to 250 MB) of a `.brd` or `.zip`
/// archive, parses it strictly **in memory** without writing temporary files to disk, updates
/// shared state, broadcasts `board_loaded`, and returns [`eisler_core::BoardSummary`].
async fn api_upload(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<Value>, ApiError> {
    let mut uploaded: Option<(String, Vec<u8>)> = None;

    while let Some(field) = multipart.next_field().await.map_err(|err| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            format!("Failed to read multipart upload: {err}"),
        )
    })? {
        // Accept the first file field (named "file" or any part with a filename/bytes).
        let file_name = field
            .file_name()
            .map(str::to_string)
            .unwrap_or_else(|| "uploaded.brd".to_string());
        let data = field.bytes().await.map_err(|err| {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                format!("Failed to buffer uploaded file '{file_name}': {err}"),
            )
        })?;
        if !data.is_empty() {
            uploaded = Some((file_name, data.to_vec()));
            break;
        }
    }

    let Some((file_name, bytes)) = uploaded else {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Multipart request did not include a non-empty .brd or .zip file.",
        ));
    };

    info!(
        file_name = %file_name,
        size_bytes = bytes.len(),
        "Parsing uploaded PCB file strictly in memory"
    );

    let source_label = format!("upload://{file_name}");
    let loaded = tokio::task::spawn_blocking(move || {
        load_project_from_bytes(&bytes, &file_name, &source_label)
    })
    .await
    .map_err(|join_err| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Upload parser worker failed: {join_err}"),
        )
    })?
    .map_err(ApiError::from_project_error)?;

    let summary = state.set_project(loaded).await;
    Ok(Json(
        serde_json::to_value(summary).expect("BoardSummary serialization is infallible"),
    ))
}

/// `POST /api/load-demo` — Loads the bundled synthetic reference board
/// (`examples/eisler-atlas-m1.brd`) if available on disk.
async fn api_load_demo(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let demo_path = find_demo_board_path().ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "Bundled demo board 'examples/eisler-atlas-m1.brd' was not found relative to the current directory or binary.",
        )
    })?;

    info!(path = %demo_path.display(), "Loading synthetic demonstration board");
    let summary = load_path_into_state(&state, demo_path)
        .await
        .map_err(ApiError::from_project_error)?;

    Ok(Json(
        serde_json::to_value(summary).expect("BoardSummary serialization is infallible"),
    ))
}

/// `GET /api/search/components` — Fuzzy search over components (`q`, `side`, `limit`).
async fn api_search_components(
    State(state): State<AppState>,
    Query(params): Query<SearchComponentsQuery>,
) -> Result<Json<Value>, ApiError> {
    let side = parse_side_param(params.side.as_deref())?;
    let limit = params.limit.unwrap_or(50);

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or_else(ApiError::no_board)?;

    let hits = query::search_components(&project.board, &params.q, side, limit);
    Ok(Json(json!({
        "query": params.q,
        "side": side.map(|s| s.as_str()),
        "count": hits.len(),
        "components": hits,
    })))
}

/// `GET /api/component/{refdes}` — Returns full [`eisler_core::ComponentDetails`] for one RefDes.
async fn api_get_component(
    State(state): State<AppState>,
    Path(refdes): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or_else(ApiError::no_board)?;

    let details = query::get_component(&project.board, &refdes).ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            format!("Component '{refdes}' was not found on the loaded board."),
        )
    })?;

    Ok(Json(
        serde_json::to_value(details).expect("ComponentDetails serialization is infallible"),
    ))
}

/// `GET /api/search/nets` — Ranked net lookup (`q`, `min_pads`, `limit`).
async fn api_search_nets(
    State(state): State<AppState>,
    Query(params): Query<SearchNetsQuery>,
) -> Result<Json<Value>, ApiError> {
    let min_pads = params.min_pads.unwrap_or(1);
    let limit = params.limit.unwrap_or(50);

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or_else(ApiError::no_board)?;

    let nets = query::search_nets(&project.board, &params.q, min_pads, limit);
    Ok(Json(json!({
        "query": params.q,
        "min_pads": min_pads,
        "count": nets.len(),
        "nets": nets,
    })))
}

/// `GET /api/net/{*net_name}` — Returns [`eisler_core::NetDetails`] with optional category grouping.
async fn api_get_net(
    State(state): State<AppState>,
    Path(net_name): Path<String>,
    Query(params): Query<GetNetQuery>,
) -> Result<Json<Value>, ApiError> {
    let group_by_type = params.group_by_type.unwrap_or(true);

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or_else(ApiError::no_board)?;

    let details = query::get_net(&project.board, &net_name, group_by_type).ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            format!("Net '{net_name}' was not found on the loaded board."),
        )
    })?;

    Ok(Json(
        serde_json::to_value(details).expect("NetDetails serialization is infallible"),
    ))
}

/// `GET /api/nearby` — Spatial R-tree proximity search around a reference component.
async fn api_nearby(
    State(state): State<AppState>,
    Query(params): Query<NearbyQuery>,
) -> Result<Json<Value>, ApiError> {
    let radius_mm = params.radius_mm.unwrap_or(10.0);
    if !radius_mm.is_finite() || radius_mm < 0.0 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Query parameter 'radius_mm' must be a finite non-negative number.",
        ));
    }
    let side = parse_side_param(params.side.as_deref())?;

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or_else(ApiError::no_board)?;

    let canonical_refdes = project
        .board
        .find_component(&params.refdes)
        .map(|c| c.refdes.clone())
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                format!("Component '{}' was not found on the loaded board.", params.refdes),
            )
        })?;

    let hits = query::find_nearby_components(
        &project.board,
        &project.spatial,
        &canonical_refdes,
        radius_mm,
        side,
    )
    .ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            format!("Component '{}' was not found on the loaded board.", params.refdes),
        )
    })?;

    Ok(Json(json!({
        "refdes": canonical_refdes,
        "radius_mm": radius_mm,
        "side": side.map(|s| s.as_str()),
        "count": hits.len(),
        "components": hits,
    })))
}

/// `GET /api/power-landmarks` — Returns heuristic power inductors, sense resistors, jumpers & rails.
async fn api_power_landmarks(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or_else(ApiError::no_board)?;

    let report = query::list_power_landmarks(&project.board);
    Ok(Json(
        serde_json::to_value(report).expect("PowerLandmarksReport serialization is infallible"),
    ))
}

/// `GET /api/hit-test` — Performs `O(log N)` R-tree hit-testing at `(x, y)` millimeters.
async fn api_hit_test(
    State(state): State<AppState>,
    Query(params): Query<HitTestQuery>,
) -> Result<Json<Value>, ApiError> {
    if !params.x.is_finite() || !params.y.is_finite() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Query parameters 'x' and 'y' must be finite numbers in millimeters.",
        ));
    }

    let tolerance = params.tolerance.unwrap_or(0.5);
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "Query parameter 'tolerance' must be a finite non-negative number.",
        ));
    }

    let side = parse_side_param(params.side.as_deref())?;

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or_else(ApiError::no_board)?;

    let hit = project
        .spatial
        .hit_test(&project.board, params.x, params.y, side, tolerance);

    Ok(Json(json!({ "hit": hit })))
}

/// `GET /api/disclaimers` — Serves the four independent read-only PCB reader disclaimers.
async fn api_disclaimers() -> Json<Value> {
    let markdown = load_disclaimers_markdown();
    Json(json!({
        "title": "E.I.S.L.E.R. — Independent Read-Only PCB Reader Disclaimers",
        "markdown": markdown,
    }))
}

// ============================================================================
// Streamable HTTP MCP Endpoint (`POST /mcp`)
// ============================================================================

/// `POST /mcp` — Streamable HTTP JSON-RPC 2.0 MCP transport handler.
///
/// - Parses raw request bytes manually so malformed JSON returns a compliant JSON-RPC
///   `-32700` Parse Error JSON response rather than a plain-text HTTP 422.
/// - Returns `202 Accepted` with an empty body whenever [`eisler_mcp::handle_mcp_request`]
///   returns `None` (e.g. `notifications/initialized`), per the MCP Streamable HTTP spec.
/// - Returns `200 OK` with JSON body for all requests that produce a JSON-RPC response.
async fn mcp_http_handler(State(state): State<AppState>, body: Bytes) -> Response {
    let parsed: Value = match serde_json::from_slice(&body) {
        Ok(val) => val,
        Err(err) => {
            warn!(error = %err, "Malformed JSON payload sent to POST /mcp");
            return (
                StatusCode::OK,
                Json(eisler_mcp::parse_error_response(err)),
            )
                .into_response();
        }
    };

    match eisler_mcp::handle_mcp_request(&state, parsed).await {
        Some(response) => (StatusCode::OK, Json(response)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

// ============================================================================
// Live WebSocket Sync (`GET /ws`)
// ============================================================================

/// `GET /ws` — Upgrades an HTTP connection into a live viewer-sync WebSocket.
async fn ws_upgrade_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws_connection(socket, state))
}

/// Manages one live WebSocket connection from handshake through disconnect:
/// 1. Subscribes to [`AppState::events_tx`] before reading current state so no concurrent
///    `board_loaded` event can slip between hello and subscription.
/// 2. Immediately sends `{"type":"hello","version":"0.1.0","project_loaded":...,"board_name":...}`.
/// 3. Forwards every broadcast [`eisler_mcp::ViewerEvent`] to the browser tab.
/// 4. Replies to client JSON `{"type":"ping"}` messages with `{"type":"pong"}`.
async fn handle_ws_connection(socket: WebSocket, state: AppState) {
    // Subscribe BEFORE snapshotting health so no broadcast event is lost during connect.
    let mut events_rx = state.subscribe_events();
    let (mut ws_tx, mut ws_rx) = socket.split();

    let health = state.health_snapshot().await;
    let hello = json!({
        "type": "hello",
        "version": SERVER_VERSION,
        "project_loaded": health.project_loaded,
        "board_name": health.board_name,
    });

    if ws_tx.send(Message::Text(hello.to_string().into())).await.is_err() {
        return;
    }

    debug!("Web UI WebSocket client connected");

    loop {
        tokio::select! {
            // Forward live backend events (`board_loaded`, `viewer_focus`) to this browser tab.
            broadcast_msg = events_rx.recv() => {
                match broadcast_msg {
                    Ok(event) => {
                        match serde_json::to_string(&event) {
                            Ok(serialized) => {
                                if ws_tx.send(Message::Text(serialized.into())).await.is_err() {
                                    break;
                                }
                            }
                            Err(err) => {
                                warn!(error = %err, "Failed to serialize ViewerEvent for WebSocket");
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        // Never drop a live browser tab just because it was background-throttled.
                        debug!(skipped = skipped, "WebSocket client lagged behind event broadcast");
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }

            // Handle incoming WebSocket frames from the browser (`{"type":"ping"}` heartbeats, close).
            client_msg = ws_rx.next() => {
                match client_msg {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(parsed) = serde_json::from_str::<Value>(text.as_str()) {
                            if parsed.get("type").and_then(Value::as_str) == Some("ping") {
                                let pong = r#"{"type":"pong"}"#;
                                if ws_tx.send(Message::Text(pong.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if ws_tx.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(Message::Pong(_))) | Some(Ok(Message::Binary(_))) => {}
                }
            }
        }
    }

    debug!("Web UI WebSocket client disconnected");
}

// ============================================================================
// Embedded Static Web UI Asset Server (`rust-embed`)
// ============================================================================

/// Serves the embedded `index.html` entrypoint for `GET /`.
async fn serve_embedded_index() -> Response {
    serve_embedded_path("index.html")
}

/// Serves any embedded static asset under `web/dist`, falling back to `index.html`
/// for client-side SPA routes while returning strict JSON `404` for unknown `/api/*` paths.
async fn serve_embedded_asset(uri: Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');

    // Never mask missing backend endpoints behind `index.html`.
    if raw_path == "api"
        || raw_path.starts_with("api/")
        || raw_path == "mcp"
        || raw_path == "ws"
    {
        return ApiError::new(
            StatusCode::NOT_FOUND,
            format!("Endpoint '/{raw_path}' not found."),
        )
        .into_response();
    }

    if raw_path.is_empty() {
        return serve_embedded_path("index.html");
    }

    if let Some(asset) = WebAssets::get(raw_path) {
        return build_asset_response(raw_path, asset.data.into_owned());
    }

    // If the missing path has an explicit file extension (e.g. `.js`, `.css`, `.png`),
    // return a genuine 404 instead of serving HTML with a broken MIME type.
    let last_segment = raw_path.rsplit('/').next().unwrap_or(raw_path);
    if last_segment.contains('.') {
        return (StatusCode::NOT_FOUND, "Static asset not found").into_response();
    }

    // SPA fallback for extensionless browser routes.
    serve_embedded_path("index.html")
}

/// Looks up `path` inside [`WebAssets`] and returns an HTTP response with inferred MIME type.
fn serve_embedded_path(path: &str) -> Response {
    match WebAssets::get(path) {
        Some(asset) => build_asset_response(path, asset.data.into_owned()),
        None => (
            StatusCode::NOT_FOUND,
            "Embedded Web UI index.html not found; build web/dist before compiling eisler-cli.",
        )
            .into_response(),
    }
}

/// Wraps raw embedded asset bytes with the appropriate `Content-Type` header via `mime_guess`.
fn build_asset_response(path: &str, bytes: Vec<u8>) -> Response {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, mime.as_ref().to_string())],
        bytes,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eisler_core::formats::brd_writer::{
        encode_synthetic_brd, SynthComponentSpec, SynthPinSpec, SynthViaSpec, SyntheticBoardSpec,
    };
    use eisler_core::{load_project_from_bytes, PadShape};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    /// Spins up the real Axum HTTP router on an ephemeral localhost port (`127.0.0.1:0`)
    /// so tests verify full routing, headers, status codes, and serialization end-to-end.
    async fn spawn_test_server(state: AppState) -> std::net::SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind ephemeral loopback port");
        let addr = listener.local_addr().expect("read local addr");
        let router = build_router(state);
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        addr
    }

    /// Sends a minimal HTTP/1.1 request over loopback and returns `(status_code, headers_lower, body)`.
    async fn send_raw_http(
        addr: std::net::SocketAddr,
        method: &str,
        path: &str,
        content_type: Option<&str>,
        body: &[u8],
    ) -> (u16, String, String) {
        let mut stream = TcpStream::connect(addr).await.expect("connect test server");
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        if let Some(ct) = content_type {
            req.push_str(&format!("Content-Type: {ct}\r\n"));
        }
        req.push_str("\r\n");

        stream.write_all(req.as_bytes()).await.expect("write request head");
        if !body.is_empty() {
            stream.write_all(body).await.expect("write request body");
        }
        stream.flush().await.expect("flush request");

        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.expect("read response");
        let text = String::from_utf8_lossy(&raw).to_string();
        let (head, resp_body) = text
            .split_once("\r\n\r\n")
            .expect("valid HTTP response delimiter");
        let status_code: u16 = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .expect("valid HTTP status code");
        (status_code, head.to_ascii_lowercase(), resp_body.to_string())
    }

    /// Creates a minimal synthetic board with a slash-containing net name (`SPI/CS_N`) and `+3V3_ALW`.
    fn synthetic_board_bytes() -> Vec<u8> {
        let spec = SyntheticBoardSpec {
            layers: vec!["TOP".into(), "BOTTOM".into()],
            outline_polygon_mm: vec![(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)],
            components: vec![
                SynthComponentSpec {
                    refdes: "U1".into(),
                    part_value: "MCU_32BIT".into(),
                    device_name: "IC_MCU".into(),
                    footprint: "QFN-16".into(),
                    side: BoardSide::Top,
                    x_mm: 15.0,
                    y_mm: 15.0,
                    rotation_deg: 0.0,
                    body_w_mm: 4.0,
                    body_h_mm: 4.0,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -1.5,
                            local_y_mm: 0.0,
                            width_mm: 0.6,
                            height_mm: 0.4,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 1.5,
                            local_y_mm: 0.0,
                            width_mm: 0.6,
                            height_mm: 0.4,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("SPI/CS_N".into()),
                        },
                    ],
                },
                SynthComponentSpec {
                    refdes: "R1".into(),
                    part_value: "10K".into(),
                    device_name: "RES_0402".into(),
                    footprint: "R0402".into(),
                    side: BoardSide::Top,
                    x_mm: 20.0,
                    y_mm: 15.0,
                    rotation_deg: 0.0,
                    body_w_mm: 1.0,
                    body_h_mm: 0.5,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -0.4,
                            local_y_mm: 0.0,
                            width_mm: 0.4,
                            height_mm: 0.4,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("SPI/CS_N".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 0.4,
                            local_y_mm: 0.0,
                            width_mm: 0.4,
                            height_mm: 0.4,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                    ],
                },
            ],
            vias: vec![SynthViaSpec {
                net_name: "+3V3_ALW".into(),
                x_mm: 17.5,
                y_mm: 15.0,
                outer_mm: 0.6,
                drill_mm: 0.3,
            }],
            tracks: vec![],
            pours: vec![],
            texts: vec![],
        };
        encode_synthetic_brd(&spec)
    }

    #[tokio::test]
    async fn rest_mcp_embedded_assets_and_multipart_upload_work() {
        let bytes = synthetic_board_bytes();
        let project = load_project_from_bytes(&bytes, "cli_test.brd", "memory://cli_test.brd")
            .expect("parse synthetic brd");
        let state = AppState::with_project(project);
        let addr = spawn_test_server(state.clone()).await;

        // 1. Embedded index.html served at `/` with text/html MIME type
        let (code, headers, body) = send_raw_http(addr, "GET", "/", None, b"").await;
        assert_eq!(code, 200);
        assert!(headers.contains("content-type: text/html"));
        assert!(body.contains("E.I.S.L.E.R."));

        // 2. GET /api/health
        let (code, _, body) = send_raw_http(addr, "GET", "/api/health", None, b"").await;
        assert_eq!(code, 200);
        let health: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(health["version"], "0.1.0");
        assert_eq!(health["project_loaded"], true);
        assert_eq!(health["board_name"], "cli_test");

        // 3. GET /api/component/U1
        let (code, _, body) = send_raw_http(addr, "GET", "/api/component/U1", None, b"").await;
        assert_eq!(code, 200);
        let comp: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(comp["refdes"], "U1");
        assert_eq!(comp["pins"].as_array().unwrap().len(), 2);

        // 4. GET /api/net/{*net_name} supports both standard and slash-containing net names
        let (code, _, body) =
            send_raw_http(addr, "GET", "/api/net/%2B3V3_ALW?group_by_type=true", None, b"").await;
        assert_eq!(code, 200);
        let net: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(net["name"], "+3V3_ALW");
        assert_eq!(net["pad_count"], 2);

        let (code, _, body) =
            send_raw_http(addr, "GET", "/api/net/SPI/CS_N?group_by_type=false", None, b"").await;
        assert_eq!(code, 200);
        let slash_net: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(slash_net["name"], "SPI/CS_N");
        assert!(slash_net.get("grouped").is_none());

        // 5. GET /api/hit-test
        let (code, _, body) =
            send_raw_http(addr, "GET", "/api/hit-test?x=13.5&y=15.0&side=TOP&tolerance=0.5", None, b"")
                .await;
        assert_eq!(code, 200);
        let hit: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(hit["hit"]["kind"], "pad");
        assert_eq!(hit["hit"]["component_refdes"], "U1");

        // 6. GET /api/disclaimers returns all four sections offline
        let (code, _, body) = send_raw_http(addr, "GET", "/api/disclaimers", None, b"").await;
        assert_eq!(code, 200);
        let disc: Value = serde_json::from_str(&body).expect("valid json");
        let md = disc["markdown"].as_str().unwrap();
        assert!(md.contains("Independent Project"));
        assert!(md.contains("Read-Only"));
        assert!(md.contains("AS IS"));
        assert!(md.contains("Zero Data Collection"));

        // 7. POST /mcp notification returns HTTP 202 Accepted with empty body
        let notif = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let (code, _, body) =
            send_raw_http(addr, "POST", "/mcp", Some("application/json"), notif).await;
        assert_eq!(code, 202);
        assert!(body.is_empty());

        // 8. POST /mcp request returns HTTP 200 OK JSON-RPC response
        let init = br#"{"jsonrpc":"2.0","id":7,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
        let (code, _, body) =
            send_raw_http(addr, "POST", "/mcp", Some("application/json"), init).await;
        assert_eq!(code, 200);
        let init_json: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(init_json["id"], 7);
        assert_eq!(init_json["result"]["protocolVersion"], "2025-03-26");

        // 9. POST /api/upload loads a board strictly in memory via multipart/form-data
        let boundary = "----EislerTestBoundary123";
        let mut mp = Vec::new();
        mp.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"uploaded_board.brd\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        mp.extend_from_slice(&bytes);
        mp.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let ct = format!("multipart/form-data; boundary={boundary}");
        let (code, _, body) =
            send_raw_http(addr, "POST", "/api/upload", Some(&ct), &mp).await;
        assert_eq!(code, 200);
        let uploaded_sum: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(uploaded_sum["board_name"], "uploaded_board");
        assert_eq!(uploaded_sum["source_path"], "upload://uploaded_board.brd");

        // 10. Remaining REST routes: /api/summary, /api/board, /api/search/*, /api/nearby, /api/power-landmarks
        let (code, _, body) = send_raw_http(addr, "GET", "/api/summary", None, b"").await;
        assert_eq!(code, 200);
        let summary: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(summary["component_count"], 2);

        let (code, _, body) = send_raw_http(addr, "GET", "/api/board", None, b"").await;
        assert_eq!(code, 200);
        let board_payload: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(board_payload["components"].as_array().unwrap().len(), 2);

        let (code, _, body) =
            send_raw_http(addr, "GET", "/api/search/components?q=U1&side=TOP&limit=10", None, b"")
                .await;
        assert_eq!(code, 200);
        let search_c: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(search_c["count"], 1);

        let (code, _, body) =
            send_raw_http(addr, "GET", "/api/search/nets?q=3V3&min_pads=1&limit=10", None, b"")
                .await;
        assert_eq!(code, 200);
        let search_n: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(search_n["count"], 1);

        let (code, _, body) =
            send_raw_http(addr, "GET", "/api/nearby?refdes=U1&radius_mm=10.0", None, b"").await;
        assert_eq!(code, 200);
        let nearby: Value = serde_json::from_str(&body).expect("valid json");
        assert_eq!(nearby["count"], 1);
        assert_eq!(nearby["components"][0]["refdes"], "R1");

        let (code, _, body) = send_raw_http(addr, "GET", "/api/power-landmarks", None, b"").await;
        assert_eq!(code, 200);
        let lm: Value = serde_json::from_str(&body).expect("valid json");
        assert!(lm["inductors"].is_array());
    }

    /// Reads one unmasked RFC 6455 server text frame from a live WebSocket stream.
    async fn read_ws_text_frame(stream: &mut TcpStream) -> String {
        let mut header = [0u8; 2];
        stream.read_exact(&mut header).await.expect("read ws header");
        assert_eq!(header[0] & 0x0F, 0x1, "expected WebSocket text frame");
        let len_byte = header[1] & 0x7F;
        let payload_len = match len_byte {
            0..=125 => len_byte as usize,
            126 => {
                let mut ext = [0u8; 2];
                stream.read_exact(&mut ext).await.expect("read 16-bit ws len");
                u16::from_be_bytes(ext) as usize
            }
            _ => {
                let mut ext = [0u8; 8];
                stream.read_exact(&mut ext).await.expect("read 64-bit ws len");
                u64::from_be_bytes(ext) as usize
            }
        };
        let mut payload = vec![0u8; payload_len];
        stream.read_exact(&mut payload).await.expect("read ws payload");
        String::from_utf8(payload).expect("valid utf8 ws frame")
    }

    /// Sends one masked RFC 6455 client text frame over a live WebSocket stream.
    async fn write_ws_masked_text_frame(stream: &mut TcpStream, text: &str) {
        let bytes = text.as_bytes();
        assert!(bytes.len() <= 125);
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        let mut frame = Vec::with_capacity(6 + bytes.len());
        frame.push(0x81); // FIN + Text opcode
        frame.push(0x80 | (bytes.len() as u8)); // MASK bit + payload len
        frame.extend_from_slice(&mask);
        for (i, &b) in bytes.iter().enumerate() {
            frame.push(b ^ mask[i % 4]);
        }
        stream.write_all(&frame).await.expect("write ws frame");
        stream.flush().await.expect("flush ws frame");
    }

    #[tokio::test]
    async fn websocket_sends_hello_pong_and_live_mcp_viewer_focus() {
        let bytes = synthetic_board_bytes();
        let project = load_project_from_bytes(&bytes, "ws_test.brd", "memory://ws_test.brd")
            .expect("parse synthetic brd");
        let state = AppState::with_project(project);
        let addr = spawn_test_server(state).await;

        // 1. Perform RFC 6455 WebSocket upgrade handshake against `GET /ws`.
        let mut ws = TcpStream::connect(addr).await.expect("connect ws");
        let handshake = "GET /ws HTTP/1.1\r\n\
            Host: 127.0.0.1\r\n\
            Upgrade: websocket\r\n\
            Connection: Upgrade\r\n\
            Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
            Sec-WebSocket-Version: 13\r\n\r\n";
        ws.write_all(handshake.as_bytes()).await.expect("send upgrade");
        ws.flush().await.expect("flush upgrade");

        // Read HTTP 101 Switching Protocols headers up to `\r\n\r\n`.
        let mut resp_head = Vec::new();
        let mut byte = [0u8; 1];
        while !resp_head.ends_with(b"\r\n\r\n") {
            ws.read_exact(&mut byte).await.expect("read upgrade header");
            resp_head.push(byte[0]);
        }
        let head_str = String::from_utf8_lossy(&resp_head);
        assert!(head_str.starts_with("HTTP/1.1 101"), "expected 101 Switching Protocols, got {head_str}");

        // 2. First WebSocket message must be `hello` with version and loaded board metadata.
        let hello_raw = read_ws_text_frame(&mut ws).await;
        let hello: Value = serde_json::from_str(&hello_raw).expect("valid hello json");
        assert_eq!(hello["type"], "hello");
        assert_eq!(hello["version"], "0.1.0");
        assert_eq!(hello["project_loaded"], true);
        assert_eq!(hello["board_name"], "ws_test");

        // 3. Client JSON ping receives `{"type":"pong"}`.
        write_ws_masked_text_frame(&mut ws, r#"{"type":"ping"}"#).await;
        let pong_raw = read_ws_text_frame(&mut ws).await;
        let pong: Value = serde_json::from_str(&pong_raw).expect("valid pong json");
        assert_eq!(pong["type"], "pong");

        // 4. Calling MCP `viewer_focus` over HTTP `POST /mcp` pushes a live `viewer_focus`
        //    event straight down the open WebSocket connection!
        let focus_req = br#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"viewer_focus","arguments":{"refdes":"U1","net_name":"+3V3_ALW","side":"SPLIT"}}}"#;
        let (code, _, mcp_body) =
            send_raw_http(addr, "POST", "/mcp", Some("application/json"), focus_req).await;
        assert_eq!(code, 200);
        let mcp_json: Value = serde_json::from_str(&mcp_body).expect("valid mcp json");
        let focus_text = mcp_json["result"]["content"][0]["text"].as_str().unwrap();
        let focus_payload: Value = serde_json::from_str(focus_text).unwrap();
        assert_eq!(focus_payload["active_subscribers"], 1);

        let ws_event_raw = read_ws_text_frame(&mut ws).await;
        let ws_event: Value = serde_json::from_str(&ws_event_raw).expect("valid ws event");
        assert_eq!(ws_event["type"], "viewer_focus");
        assert_eq!(ws_event["refdes"], "U1");
        assert_eq!(ws_event["net_name"], "+3V3_ALW");
        assert_eq!(ws_event["side"], "SPLIT");
    }
}
