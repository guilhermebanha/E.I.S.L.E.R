//! # `eisler-mcp` — Embedded Rust Model Context Protocol (MCP) Server
//!
//! Provides a 100% local, zero-telemetry, read-only PCB inspection MCP server
//! embedded directly inside the E.I.S.L.E.R. Rust application.
//!
//! ## Architecture
//! - **Shared State ([`AppState`]):** Holds the active [`LoadedProject`] inside an
//!   async `Arc<RwLock<Option<LoadedProject>>>` shared by both the local Web UI
//!   HTTP/WebSocket server (`eisler-cli`) and this MCP server (`eisler-mcp`), plus
//!   a `tokio::sync::broadcast` channel ([`ViewerEvent`]) that pushes live
//!   `board_loaded` and `viewer_focus` events directly to connected browser tabs.
//! - **Dual Transport Support:**
//!   1. **Streamable HTTP (`POST /mcp`):** Driven by [`handle_mcp_request`], which
//!      accepts a parsed JSON-RPC 2.0 payload and returns `Some(response)` for
//!      requests or `None` for notifications (translated to HTTP `202 Accepted`).
//!   2. **Headless Stdio (`eisler mcp`):** Driven by [`run_stdio_server`], reading
//!      newline-delimited JSON-RPC 2.0 frames from `stdin` and writing responses
//!      exclusively to `stdout` (while diagnostic logs stay strictly on `stderr`).
//! - **Zero Outbound Network Calls:** Every tool operates strictly against local
//!   files supplied by the user and in-memory geometry indexed by `eisler-core`.

pub mod tools;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use eisler_core::{BoardSummary, LoadedProject};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{broadcast, RwLock};
use tracing::{debug, info, warn};

/// MCP server identifier advertised during `initialize`.
pub const SERVER_NAME: &str = "eisler-mcp";

/// Package version read directly from `Cargo.toml` (`"0.1.0"`).
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Default MCP protocol revision negotiated when the client omits or requests an unknown version.
pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";

/// MCP protocol revisions supported natively by this server.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-03-26", "2024-11-05"];

/// Default bounded capacity for the live WebSocket broadcast channel.
///
/// 64 buffered events easily absorbs bursts of automated `viewer_focus` or
/// `board_loaded` updates without stalling producers when a browser tab pauses.
const EVENT_CHANNEL_CAPACITY: usize = 64;

/// Standard JSON-RPC 2.0 error code: invalid JSON received by the server.
const JSONRPC_PARSE_ERROR: i64 = -32700;

/// Standard JSON-RPC 2.0 error code: JSON is not a valid Request object.
const JSONRPC_INVALID_REQUEST: i64 = -32600;

/// Standard JSON-RPC 2.0 error code: requested method does not exist.
const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;

/// Standard JSON-RPC 2.0 error code: invalid method parameters.
const JSONRPC_INVALID_PARAMS: i64 = -32602;

/// Live events pushed from the backend (HTTP actions or MCP tool calls) to every
/// connected Web UI WebSocket client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ViewerEvent {
    /// Emitted whenever a new `.brd`, `.zip`, demo board, or project directory is loaded.
    BoardLoaded {
        /// Summary metadata for the newly active board.
        summary: BoardSummary,
    },

    /// Emitted when an MCP client calls `viewer_focus` to steer the open Web UI live.
    ViewerFocus {
        /// Optional component reference designator to pan, zoom, and select (e.g. `"U1"`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refdes: Option<String>,
        /// Optional electrical net name to highlight across all visible layers (e.g. `"+3V3_ALW"`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        net_name: Option<String>,
        /// Optional board viewing mode (`"TOP"`, `"BOTTOM"`, or `"SPLIT"`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        side: Option<String>,
        /// Optional visibility override object (copper layer flags, pads, vias, pours, presets).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visibility: Option<Value>,
    },
}

/// Snapshot of runtime health shared by `GET /api/health` and the MCP `health` tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthStatus {
    /// Static operational status (`"ok"`).
    pub status: String,
    /// Human-readable application name (`"E.I.S.L.E.R."`).
    pub service: String,
    /// Application semantic version (`"0.1.0"`).
    pub version: String,
    /// `true` when a PCB layout is currently loaded in memory.
    pub project_loaded: bool,
    /// Friendly name of the currently loaded board, if any.
    pub board_name: Option<String>,
    /// Original file path, upload label, or archive path of the loaded board, if any.
    pub source_path: Option<String>,
    /// Monotonic counter of MCP tool invocations handled during this process lifetime.
    pub mcp_activity: usize,
    /// Number of currently connected live Web UI WebSocket subscribers.
    pub ws_subscribers: usize,
}

/// Thread-safe application state shared between the local HTTP/WebSocket server
/// (`eisler-cli`) and the embedded MCP server (`eisler-mcp`).
///
/// Cloning [`AppState`] is cheap because every internal handle is reference-counted.
#[derive(Clone)]
pub struct AppState {
    /// Active read-only PCB project (`BoardModel` + prebuilt R-tree `SpatialIndex`).
    pub project: Arc<RwLock<Option<LoadedProject>>>,
    /// Broadcast channel for pushing [`ViewerEvent`] frames to all WebSocket clients.
    pub events_tx: broadcast::Sender<ViewerEvent>,
    /// Atomic counter tracking MCP tool calls so the Web UI can display live MCP activity.
    pub mcp_activity: Arc<AtomicUsize>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Creates an empty [`AppState`] with no board loaded yet.
    pub fn new() -> Self {
        let (events_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        Self {
            project: Arc::new(RwLock::new(None)),
            events_tx,
            mcp_activity: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Creates an [`AppState`] pre-populated with an already-parsed [`LoadedProject`].
    pub fn with_project(project: LoadedProject) -> Self {
        let (events_tx, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        Self {
            project: Arc::new(RwLock::new(Some(project))),
            events_tx,
            mcp_activity: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Replaces the currently loaded PCB project atomically and broadcasts
    /// [`ViewerEvent::BoardLoaded`] to every connected Web UI WebSocket client.
    pub async fn set_project(&self, project: LoadedProject) -> BoardSummary {
        let summary = project.board.summary();
        {
            let mut guard = self.project.write().await;
            *guard = Some(project);
        }
        // Ignore SendError when zero WebSocket clients are currently listening.
        let _ = self.events_tx.send(ViewerEvent::BoardLoaded {
            summary: summary.clone(),
        });
        summary
    }

    /// Returns the [`BoardSummary`] of the currently loaded project, if one is loaded.
    pub async fn summary(&self) -> Option<BoardSummary> {
        let guard = self.project.read().await;
        guard.as_ref().map(|p| p.board.summary())
    }

    /// Opens a new subscription to live [`ViewerEvent`] broadcasts for a WebSocket client.
    pub fn subscribe_events(&self) -> broadcast::Receiver<ViewerEvent> {
        self.events_tx.subscribe()
    }

    /// Broadcasts a [`ViewerEvent::ViewerFocus`] command to all connected Web UI clients
    /// and returns the number of active subscribers that received the event.
    pub fn broadcast_focus(
        &self,
        refdes: Option<String>,
        net_name: Option<String>,
        side: Option<String>,
        visibility: Option<Value>,
    ) -> usize {
        let event = ViewerEvent::ViewerFocus {
            refdes,
            net_name,
            side,
            visibility,
        };
        // `broadcast::Sender::send` returns `Ok(receiver_count)` when at least one
        // subscriber exists, or `Err` when zero subscribers are currently attached.
        self.events_tx.send(event).unwrap_or(0)
    }

    /// Increments the MCP activity counter and returns the new total.
    pub fn record_mcp_activity(&self) -> usize {
        self.mcp_activity.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Reads the current MCP activity counter without modifying it.
    pub fn mcp_activity_count(&self) -> usize {
        self.mcp_activity.load(Ordering::Relaxed)
    }

    /// Captures a consistent [`HealthStatus`] snapshot for HTTP `/api/health` and MCP `health`.
    pub async fn health_snapshot(&self) -> HealthStatus {
        let guard = self.project.read().await;
        let (project_loaded, board_name, source_path) = match guard.as_ref() {
            Some(loaded) => (
                true,
                Some(loaded.board.board_name.clone()),
                Some(loaded.board.source_path.clone()),
            ),
            None => (false, None, None),
        };

        HealthStatus {
            status: "ok".to_string(),
            service: "E.I.S.L.E.R.".to_string(),
            version: SERVER_VERSION.to_string(),
            project_loaded,
            board_name,
            source_path,
            mcp_activity: self.mcp_activity_count(),
            ws_subscribers: self.events_tx.receiver_count(),
        }
    }
}

/// Constructs a JSON-RPC 2.0 success response object.
fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

/// Constructs a JSON-RPC 2.0 error response object.
fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        },
    })
}

/// Builds a JSON-RPC 2.0 `-32700` Parse Error response for malformed raw JSON frames.
pub fn parse_error_response(detail: impl std::fmt::Display) -> Value {
    jsonrpc_error(
        Value::Null,
        JSONRPC_PARSE_ERROR,
        format!("Parse error: {detail}"),
    )
}

/// Handles a single JSON-RPC 2.0 MCP message (or JSON-RPC batch array) against [`AppState`].
///
/// Returns:
/// - `Some(Value)` containing the JSON-RPC 2.0 response for requests with an `id`
///   (or protocol-level errors).
/// - `None` for JSON-RPC notifications (messages without an `id`, such as
///   `notifications/initialized`), signaling to Streamable HTTP `POST /mcp` to
///   respond with `202 Accepted` and to Stdio mode to emit nothing on `stdout`.
pub async fn handle_mcp_request(state: &AppState, request: Value) -> Option<Value> {
    // Support JSON-RPC 2.0 batch arrays gracefully if an MCP client batches calls.
    if let Value::Array(items) = request {
        if items.is_empty() {
            return Some(jsonrpc_error(
                Value::Null,
                JSONRPC_INVALID_REQUEST,
                "Invalid Request: empty JSON-RPC batch",
            ));
        }
        let mut responses = Vec::with_capacity(items.len());
        for item in items {
            if let Some(resp) = handle_single_request(state, item).await {
                responses.push(resp);
            }
        }
        return if responses.is_empty() {
            None
        } else {
            Some(Value::Array(responses))
        };
    }

    handle_single_request(state, request).await
}

/// Dispatches a single JSON-RPC 2.0 object to the appropriate MCP lifecycle or tool handler.
async fn handle_single_request(state: &AppState, request: Value) -> Option<Value> {
    let Some(obj) = request.as_object() else {
        return Some(jsonrpc_error(
            Value::Null,
            JSONRPC_INVALID_REQUEST,
            "Invalid Request: JSON-RPC message must be an object",
        ));
    };

    // Extract optional JSON-RPC request `id`. Absence of `id` marks a notification.
    let id = obj.get("id").cloned();

    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(jsonrpc_error(
            id.unwrap_or(Value::Null),
            JSONRPC_INVALID_REQUEST,
            "Invalid Request: missing string 'method' field",
        ));
    };

    let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));
    debug!(method = method, has_id = id.is_some(), "Handling MCP JSON-RPC message");

    // Notifications (no `id`) MUST NOT produce a JSON-RPC response per JSON-RPC 2.0 & MCP spec.
    if id.is_none() {
        if method == "notifications/initialized" {
            info!("MCP client completed handshake (notifications/initialized)");
        } else {
            debug!(method = method, "Ignoring MCP notification");
        }
        return None;
    }

    let req_id = id.expect("checked is_some above");

    match method {
        "initialize" => Some(handle_initialize(req_id, &params)),
        "notifications/initialized" => {
            // If a non-conforming client attached an `id`, return an empty acknowledgement.
            info!("MCP client sent notifications/initialized with an id");
            Some(jsonrpc_ok(req_id, json!({})))
        }
        "ping" => Some(jsonrpc_ok(req_id, json!({}))),
        "tools/list" => Some(jsonrpc_ok(
            req_id,
            json!({
                "tools": tools::list_tool_definitions(),
            }),
        )),
        "tools/call" => Some(handle_tools_call(state, req_id, params).await),
        other => Some(jsonrpc_error(
            req_id,
            JSONRPC_METHOD_NOT_FOUND,
            format!("Method not found: {other}"),
        )),
    }
}

/// Handles the MCP `initialize` handshake, negotiating a mutually supported protocol version.
fn handle_initialize(id: Value, params: &Value) -> Value {
    let requested_version = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_PROTOCOL_VERSION);

    // Echo the client's requested protocol version when supported; otherwise advertise
    // our default protocol version per the MCP version negotiation specification.
    let negotiated_version = if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested_version) {
        requested_version
    } else {
        DEFAULT_PROTOCOL_VERSION
    };

    jsonrpc_ok(
        id,
        json!({
            "protocolVersion": negotiated_version,
            "capabilities": {
                "tools": {
                    "listChanged": false
                }
            },
            "serverInfo": {
                "name": SERVER_NAME,
                "version": SERVER_VERSION
            },
            "instructions": "E.I.S.L.E.R. read-only PCB inspection server. Call health or get_board_summary to inspect session state, load_project to open a .brd/.zip/directory, query components/nets/proximity/power landmarks, and call viewer_focus to highlight targets live in the browser UI."
        }),
    )
}

/// Handles MCP `tools/call`, mapping unknown tools to JSON-RPC `-32602` and
/// tool-level execution errors to MCP `CallToolResult { isError: true }`.
async fn handle_tools_call(state: &AppState, id: Value, params: Value) -> Value {
    let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
        return jsonrpc_error(
            id,
            JSONRPC_INVALID_PARAMS,
            "Invalid params: 'tools/call' requires string field 'name'",
        );
    };

    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    if !arguments.is_object() {
        return jsonrpc_error(
            id,
            JSONRPC_INVALID_PARAMS,
            "Invalid params: 'arguments' must be a JSON object when provided",
        );
    }

    // Track every tool invocation so the local Web UI can show a live MCP activity pulse.
    state.record_mcp_activity();

    match tools::execute_tool(state, tool_name, arguments).await {
        Ok(payload) => {
            let pretty_text =
                serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string());
            jsonrpc_ok(
                id,
                json!({
                    "content": [
                        {
                            "type": "text",
                            "text": pretty_text
                        }
                    ],
                    "isError": false
                }),
            )
        }
        Err(tools::ToolError::UnknownTool(name)) => jsonrpc_error(
            id,
            JSONRPC_INVALID_PARAMS,
            format!("Unknown tool: {name}"),
        ),
        Err(err) => jsonrpc_ok(
            id,
            json!({
                "content": [
                    {
                        "type": "text",
                        "text": err.to_string()
                    }
                ],
                "isError": true
            }),
        ),
    }
}

/// Runs the embedded MCP server over newline-delimited JSON-RPC 2.0 on `stdin` / `stdout`.
///
/// ## Stream Hygiene
/// Callers (`eisler mcp`) MUST configure `tracing_subscriber` to write logs strictly
/// to `stderr` so `stdout` carries 100% pure JSON-RPC frames with zero extraneous output.
pub async fn run_stdio_server(state: AppState) -> std::io::Result<()> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut lines = BufReader::new(stdin).lines();

    info!("E.I.S.L.E.R. Stdio MCP server ready (reading newline-delimited JSON-RPC on stdin)");

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let response_opt = match serde_json::from_str::<Value>(trimmed) {
            Ok(msg) => handle_mcp_request(&state, msg).await,
            Err(err) => {
                warn!(error = %err, "Failed to parse JSON-RPC line from stdin");
                Some(parse_error_response(err))
            }
        };

        if let Some(response) = response_opt {
            // Each JSON-RPC message MUST be serialized on a single line terminated by `\n`.
            let mut encoded = serde_json::to_string(&response)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            encoded.push('\n');
            stdout.write_all(encoded.as_bytes()).await?;
            stdout.flush().await?;
        }
    }

    info!("Stdio MCP input stream closed; shutting down cleanly");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eisler_core::formats::brd_writer::{
        encode_synthetic_brd, SynthComponentSpec, SynthPinSpec, SynthPourSpec, SynthTextSpec,
        SynthTrackSpec, SynthViaSpec, SyntheticBoardSpec,
    };
    use eisler_core::{load_project_from_bytes, BoardSide, PadShape};

    /// Builds a clean-room synthetic PCB in memory with power landmarks, multi-side
    /// components, pads, nets, vias, tracks, and pours for exhaustive MCP testing.
    fn build_test_project() -> LoadedProject {
        let spec = SyntheticBoardSpec {
            layers: vec![
                "TOP".into(),
                "GND".into(),
                "PWR".into(),
                "BOTTOM".into(),
            ],
            outline_polygon_mm: vec![(0.0, 0.0), (60.0, 0.0), (60.0, 45.0), (0.0, 45.0)],
            components: vec![
                SynthComponentSpec {
                    refdes: "U1".into(),
                    part_value: "REG_3V3_BUCK".into(),
                    device_name: "IC_BUCK_QFN20".into(),
                    footprint: "QFN-20".into(),
                    side: BoardSide::Top,
                    x_mm: 20.0,
                    y_mm: 20.0,
                    rotation_deg: 0.0,
                    body_w_mm: 4.0,
                    body_h_mm: 4.0,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -1.5,
                            local_y_mm: 0.0,
                            width_mm: 0.6,
                            height_mm: 0.35,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 1.5,
                            local_y_mm: 0.0,
                            width_mm: 0.6,
                            height_mm: 0.35,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("GND".into()),
                        },
                    ],
                },
                SynthComponentSpec {
                    refdes: "L1".into(),
                    part_value: "3.3uH".into(),
                    device_name: "IND_POWER_3R3".into(),
                    footprint: "IND_6540".into(),
                    side: BoardSide::Top,
                    x_mm: 28.0,
                    y_mm: 20.0,
                    rotation_deg: 0.0,
                    body_w_mm: 6.5,
                    body_h_mm: 6.5,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -2.5,
                            local_y_mm: 0.0,
                            width_mm: 1.5,
                            height_mm: 2.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 2.5,
                            local_y_mm: 0.0,
                            width_mm: 1.5,
                            height_mm: 2.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_SW".into()),
                        },
                    ],
                },
                SynthComponentSpec {
                    refdes: "R1".into(),
                    part_value: "10mOhm".into(),
                    device_name: "RES_SENSE_1206".into(),
                    footprint: "R1206".into(),
                    side: BoardSide::Top,
                    x_mm: 36.0,
                    y_mm: 20.0,
                    rotation_deg: 0.0,
                    body_w_mm: 3.2,
                    body_h_mm: 1.6,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -1.2,
                            local_y_mm: 0.0,
                            width_mm: 0.9,
                            height_mm: 1.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 1.2,
                            local_y_mm: 0.0,
                            width_mm: 0.9,
                            height_mm: 1.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("GND".into()),
                        },
                    ],
                },
                SynthComponentSpec {
                    refdes: "JP1".into(),
                    part_value: "0R".into(),
                    device_name: "JUMPER_ISOLATION".into(),
                    footprint: "JP_2PIN".into(),
                    side: BoardSide::Top,
                    x_mm: 42.0,
                    y_mm: 20.0,
                    rotation_deg: 0.0,
                    body_w_mm: 2.0,
                    body_h_mm: 1.0,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -0.7,
                            local_y_mm: 0.0,
                            width_mm: 0.6,
                            height_mm: 0.8,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 0.7,
                            local_y_mm: 0.0,
                            width_mm: 0.6,
                            height_mm: 0.8,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("GND".into()),
                        },
                    ],
                },
                SynthComponentSpec {
                    refdes: "C1".into(),
                    part_value: "100nF 16V".into(),
                    device_name: "CAP_C0402_100NF".into(),
                    footprint: "C0402".into(),
                    side: BoardSide::Bottom,
                    x_mm: 20.0,
                    y_mm: 20.0,
                    rotation_deg: 90.0,
                    body_w_mm: 1.0,
                    body_h_mm: 0.5,
                    pins: vec![
                        SynthPinSpec {
                            pin_number: "1".into(),
                            local_x_mm: -0.45,
                            local_y_mm: 0.0,
                            width_mm: 0.5,
                            height_mm: 0.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("+3V3_ALW".into()),
                        },
                        SynthPinSpec {
                            pin_number: "2".into(),
                            local_x_mm: 0.45,
                            local_y_mm: 0.0,
                            width_mm: 0.5,
                            height_mm: 0.5,
                            shape: PadShape::Rect,
                            drill_mm: 0.0,
                            net_name: Some("GND".into()),
                        },
                    ],
                },
            ],
            vias: vec![SynthViaSpec {
                net_name: "GND".into(),
                x_mm: 23.0,
                y_mm: 20.0,
                outer_mm: 0.6,
                drill_mm: 0.3,
            }],
            tracks: vec![SynthTrackSpec {
                layer_index: 0,
                net_name: "+3V3_ALW".into(),
                width_mm: 0.4,
                points_mm: vec![(18.5, 20.0), (25.5, 20.0)],
            }],
            pours: vec![SynthPourSpec {
                layer_index: 1,
                net_name: "GND".into(),
                polygon_mm: vec![(2.0, 2.0), (58.0, 2.0), (58.0, 43.0), (2.0, 43.0)],
            }],
            texts: vec![SynthTextSpec {
                text: "EISLER MCP TEST".into(),
                side: BoardSide::Top,
                x_mm: 5.0,
                y_mm: 5.0,
            }],
        };

        let bytes = encode_synthetic_brd(&spec);
        load_project_from_bytes(&bytes, "mcp_synth.brd", "memory://mcp_synth.brd")
            .expect("synthetic board must load cleanly")
    }

    /// Helper that invokes an MCP tool via JSON-RPC `tools/call` and parses its text JSON body.
    async fn call_tool_json(state: &AppState, name: &str, arguments: Value) -> (bool, Value) {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": name,
                "arguments": arguments
            }
        });
        let resp = handle_mcp_request(state, req)
            .await
            .expect("tools/call must return a JSON-RPC response");
        let result = &resp["result"];
        let is_error = result["isError"].as_bool().unwrap_or(false);
        let text = result["content"][0]["text"]
            .as_str()
            .expect("tool content[0].text must be a string");
        let parsed = serde_json::from_str::<Value>(text).unwrap_or_else(|_| Value::String(text.into()));
        (is_error, parsed)
    }

    #[tokio::test]
    async fn mcp_lifecycle_initialize_notification_ping_and_tools_list() {
        let state = AppState::new();

        // 1. initialize echoes compatible protocol version
        let init_resp = handle_mcp_request(
            &state,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "clientInfo": { "name": "test-client", "version": "1.0.0" }
                }
            }),
        )
        .await
        .expect("initialize must respond");
        assert_eq!(init_resp["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "eisler-mcp");
        assert_eq!(init_resp["result"]["serverInfo"]["version"], "0.1.0");

        // 2. notifications/initialized without id returns None (for HTTP 202 Accepted)
        let notif_resp = handle_mcp_request(
            &state,
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized"
            }),
        )
        .await;
        assert!(notif_resp.is_none());

        // 3. ping responds with empty object
        let ping_resp = handle_mcp_request(
            &state,
            json!({
                "jsonrpc": "2.0",
                "id": "ping-1",
                "method": "ping"
            }),
        )
        .await
        .expect("ping must respond");
        assert_eq!(ping_resp["id"], "ping-1");
        assert_eq!(ping_resp["result"], json!({}));

        // 4. tools/list exposes all 10 required MCP tools with valid JSON Schema objects
        let list_resp = handle_mcp_request(
            &state,
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/list"
            }),
        )
        .await
        .expect("tools/list must respond");
        let tools_arr = list_resp["result"]["tools"]
            .as_array()
            .expect("tools must be an array");
        assert_eq!(tools_arr.len(), 10);

        let names: Vec<&str> = tools_arr
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for expected in [
            "health",
            "load_project",
            "get_board_summary",
            "search_components",
            "get_component",
            "search_nets",
            "get_net",
            "find_nearby_components",
            "list_power_landmarks",
            "viewer_focus",
        ] {
            assert!(names.contains(&expected), "missing MCP tool: {expected}");
        }
        for tool in tools_arr {
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
    }

    #[tokio::test]
    async fn mcp_inspection_tools_and_viewer_focus_broadcast() {
        let state = AppState::with_project(build_test_project());
        let mut rx = state.subscribe_events();

        // 1. health
        let (is_err, health) = call_tool_json(&state, "health", json!({})).await;
        assert!(!is_err);
        assert_eq!(health["version"], "0.1.0");
        assert_eq!(health["project_loaded"], true);
        assert_eq!(health["board_name"], "mcp_synth");
        assert_eq!(health["source_path"], "memory://mcp_synth.brd");

        // 2. get_board_summary
        let (is_err, summary) = call_tool_json(&state, "get_board_summary", json!({})).await;
        assert!(!is_err);
        assert_eq!(summary["board_name"], "mcp_synth");
        assert_eq!(summary["component_count"], 5);
        assert_eq!(summary["layers"].as_array().unwrap().len(), 4);

        // 3. search_components
        let (is_err, search) = call_tool_json(
            &state,
            "search_components",
            json!({ "query": "C1", "side": "BOTTOM", "limit": 10 }),
        )
        .await;
        assert!(!is_err);
        assert_eq!(search["count"], 1);
        assert_eq!(search["components"][0]["refdes"], "C1");

        // 4. get_component
        let (is_err, comp) = call_tool_json(&state, "get_component", json!({ "refdes": "u1" })).await;
        assert!(!is_err);
        assert_eq!(comp["refdes"], "U1");
        assert_eq!(comp["part_value"], "REG_3V3_BUCK");
        assert_eq!(comp["pins"].as_array().unwrap().len(), 2);

        // 5. search_nets
        let (is_err, nets) = call_tool_json(
            &state,
            "search_nets",
            json!({ "query": "3V3", "min_pads": 2, "limit": 10 }),
        )
        .await;
        assert!(!is_err);
        assert_eq!(nets["count"], 1);
        assert_eq!(nets["nets"][0]["name"], "+3V3_ALW");

        // 6. get_net
        let (is_err, net) = call_tool_json(
            &state,
            "get_net",
            json!({ "net_name": "+3v3_alw", "group_by_type": true }),
        )
        .await;
        assert!(!is_err);
        assert_eq!(net["name"], "+3V3_ALW");
        assert_eq!(net["pad_count"], 5);
        assert!(net["grouped"].as_array().unwrap().len() >= 4);

        // 7. find_nearby_components
        let (is_err, nearby) = call_tool_json(
            &state,
            "find_nearby_components",
            json!({ "refdes": "U1", "radius_mm": 10.0 }),
        )
        .await;
        assert!(!is_err);
        assert_eq!(nearby["count"], 2); // C1 directly beneath U1 + L1 8mm away

        // 8. list_power_landmarks
        let (is_err, landmarks) = call_tool_json(&state, "list_power_landmarks", json!({})).await;
        assert!(!is_err);
        assert_eq!(landmarks["inductors"].as_array().unwrap().len(), 1);
        assert_eq!(landmarks["sense_resistors"].as_array().unwrap().len(), 1);
        assert_eq!(landmarks["jumpers_and_zero_ohm"].as_array().unwrap().len(), 1);
        assert!(landmarks["high_fanout_power_nets"].as_array().unwrap().len() >= 2);

        // 9. viewer_focus broadcasts live ViewerEvent::ViewerFocus to WebSocket subscribers
        let (is_err, focus_resp) = call_tool_json(
            &state,
            "viewer_focus",
            json!({
                "refdes": "u1",
                "net_name": "+3v3_alw",
                "side": "top",
                "visibility": { "tracks": true, "pours": false }
            }),
        )
        .await;
        assert!(!is_err);
        assert_eq!(focus_resp["status"], "focused");
        assert_eq!(focus_resp["active_subscribers"], 1);
        assert_eq!(focus_resp["refdes"], "U1");
        assert_eq!(focus_resp["net_name"], "+3V3_ALW");
        assert_eq!(focus_resp["side"], "TOP");

        let received = rx.recv().await.expect("subscriber must receive ViewerFocus event");
        match received {
            ViewerEvent::ViewerFocus {
                refdes,
                net_name,
                side,
                visibility,
            } => {
                assert_eq!(refdes.as_deref(), Some("U1"));
                assert_eq!(net_name.as_deref(), Some("+3V3_ALW"));
                assert_eq!(side.as_deref(), Some("TOP"));
                assert_eq!(visibility, Some(json!({ "tracks": true, "pours": false })));
            }
            other => panic!("expected ViewerFocus event, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn mcp_load_project_from_temp_file_broadcasts_board_loaded() {
        let state = AppState::new();
        let mut rx = state.subscribe_events();

        // Confirm get_board_summary reports an actionable tool error before any board is loaded.
        let (is_err, _) = call_tool_json(&state, "get_board_summary", json!({})).await;
        assert!(is_err);

        // Write a tiny synthetic .brd file to the OS temp directory and load via `load_project`.
        let spec = SyntheticBoardSpec {
            layers: vec!["TOP".into(), "BOTTOM".into()],
            outline_polygon_mm: vec![(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)],
            components: vec![],
            vias: vec![],
            tracks: vec![],
            pours: vec![],
            texts: vec![],
        };
        let bytes = encode_synthetic_brd(&spec);
        let temp_path = std::env::temp_dir().join(format!(
            "eisler_mcp_load_test_{}.brd",
            std::process::id()
        ));
        std::fs::write(&temp_path, &bytes).expect("write temp synthetic brd");

        let (is_err, summary) = call_tool_json(
            &state,
            "load_project",
            json!({ "path": temp_path.display().to_string() }),
        )
        .await;
        let _ = std::fs::remove_file(&temp_path);

        assert!(!is_err);
        assert_eq!(summary["layers"].as_array().unwrap().len(), 2);

        let ev = rx.recv().await.expect("subscriber must receive BoardLoaded event");
        match ev {
            ViewerEvent::BoardLoaded { summary: ev_sum } => {
                assert_eq!(ev_sum.layers.len(), 2);
            }
            other => panic!("expected BoardLoaded event, got {other:?}"),
        }
    }
}
