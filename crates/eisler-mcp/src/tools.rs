//! # E.I.S.L.E.R. MCP Tool Registry & Implementations
//!
//! Defines the JSON Schema definitions (`tools/list`) and async execution handlers
//! (`tools/call`) for all 10 read-only PCB inspection and live viewer-control tools:
//! 1. `health`
//! 2. `load_project`
//! 3. `get_board_summary`
//! 4. `search_components`
//! 5. `get_component`
//! 6. `search_nets`
//! 7. `get_net`
//! 8. `find_nearby_components`
//! 9. `list_power_landmarks`
//! 10. `viewer_focus`
//!
//! All tools operate strictly locally against [`eisler_core`] with zero hardcoded
//! motherboard models, zero file writes to user board files, and zero network calls.

use eisler_core::{load_project_from_path, query, BoardSide};
use serde_json::{json, Value};
use thiserror::Error;

use crate::AppState;

/// Structured errors returned by MCP tool execution.
#[derive(Debug, Error)]
pub enum ToolError {
    /// Raised when a caller invokes a tool name not registered in [`list_tool_definitions`].
    #[error("unknown tool: {0}")]
    UnknownTool(String),

    /// Raised when an inspection or focus tool is called before any board has been loaded.
    #[error("no PCB project is currently loaded; call load_project or open a board in the Web UI first")]
    NoBoardLoaded,

    /// Raised when a required argument is missing or fails validation.
    #[error("invalid arguments: {0}")]
    InvalidArgs(String),

    /// Raised when a requested component RefDes or electrical net does not exist on the board.
    #[error("{0}")]
    NotFound(String),

    /// Raised when loading or parsing a `.brd`, `.zip`, or project directory fails.
    #[error("failed to load project: {0}")]
    LoadFailed(String),
}

/// Returns the complete MCP `tools/list` catalog (all 10 tools with JSON Schema `inputSchema`).
pub fn list_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "health",
            "description": "Confirm the E.I.S.L.E.R. application is running and return version, active project status, board name, and source path.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "load_project",
            "description": "Load any local .brd layout file, .zip boardview archive (extracted strictly in memory), or project directory into the active E.I.S.L.E.R. session and notify connected browser viewers.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Absolute or relative filesystem path to a .brd file, .zip archive, or local board project folder."
                    }
                },
                "required": ["path"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "get_board_summary",
            "description": "Return high-level board dimensions (mm), dynamic copper stackup layers, component/pad/net/via/track/pour counts, and discovered companion files.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "search_components",
            "description": "Fuzzy search placed components by reference designator (RefDes), part value, device name, or footprint, optionally filtered to TOP or BOTTOM.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Search query string (e.g. 'U1', '100nF', 'QFN'). Empty string lists top components."
                    },
                    "side": {
                        "type": "string",
                        "enum": ["TOP", "BOTTOM"],
                        "description": "Optional mounting side filter ('TOP' or 'BOTTOM')."
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 500,
                        "default": 25,
                        "description": "Maximum number of matching components to return (default 25)."
                    }
                },
                "required": ["query"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "get_component",
            "description": "Return full details for one component by reference designator (side, X/Y mm, rotation, footprint, part value, bounding box, and complete pin-to-net table).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "refdes": {
                        "type": "string",
                        "description": "Component reference designator (case-insensitive, e.g. 'U1', 'C104')."
                    }
                },
                "required": ["refdes"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "search_nets",
            "description": "Search electrical nets by name substring or pattern, filtered by minimum connected pad count.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Net name pattern or substring (e.g. '3V3', 'I2C', 'GND')."
                    },
                    "min_pads": {
                        "type": "integer",
                        "minimum": 0,
                        "default": 1,
                        "description": "Minimum connected pad count required to include a net (default 1)."
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 500,
                        "default": 25,
                        "description": "Maximum number of nets to return (default 25)."
                    }
                },
                "required": ["query"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "get_net",
            "description": "Return all component pins, via/track/pour counts connected to an electrical net, optionally grouped by component category (ICs, MOSFETs, Inductors, Jumpers, Resistors, Capacitors, etc.).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "net_name": {
                        "type": "string",
                        "description": "Exact electrical net name (case-insensitive, e.g. '+3V3_ALW', 'GND')."
                    },
                    "group_by_type": {
                        "type": "boolean",
                        "default": true,
                        "description": "When true (default), also group connected pins by generic component category."
                    }
                },
                "required": ["net_name"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "find_nearby_components",
            "description": "Find all components located within radius_mm of a reference component using the R-tree spatial index, optionally filtered to TOP or BOTTOM.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "refdes": {
                        "type": "string",
                        "description": "Origin component reference designator (case-insensitive)."
                    },
                    "radius_mm": {
                        "type": "number",
                        "minimum": 0,
                        "description": "Search radius in millimeters from the reference component center."
                    },
                    "side": {
                        "type": "string",
                        "enum": ["TOP", "BOTTOM"],
                        "description": "Optional board side filter ('TOP' or 'BOTTOM'). Omit to search both sides."
                    }
                },
                "required": ["refdes", "radius_mm"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_power_landmarks",
            "description": "Run a generic heuristic scan across the active board to list power inductors, current-sense resistors, isolation jumpers/0-ohm links, and high-fanout power nets.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "viewer_focus",
            "description": "Broadcast a live focus command over WebSocket to all connected E.I.S.L.E.R. Web UI tabs to pan/zoom to a component, highlight a net, switch TOP/BOTTOM/SPLIT side, or toggle visibility flags.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "refdes": {
                        "type": "string",
                        "description": "Optional component reference designator to center and select in the Web UI."
                    },
                    "net_name": {
                        "type": "string",
                        "description": "Optional electrical net name to highlight across layers in the Web UI."
                    },
                    "side": {
                        "type": "string",
                        "enum": ["TOP", "BOTTOM", "SPLIT"],
                        "description": "Optional viewer side mode ('TOP', 'BOTTOM', or 'SPLIT')."
                    },
                    "visibility": {
                        "type": "object",
                        "description": "Optional visibility flag overrides (layer toggles, pads, vias, pours, tracks, refdes, presets)."
                    }
                },
                "additionalProperties": false
            }
        }),
    ]
}

/// Executes one of the 10 registered MCP tools against shared [`AppState`].
pub async fn execute_tool(
    state: &AppState,
    name: &str,
    args: Value,
) -> Result<Value, ToolError> {
    match name {
        "health" => tool_health(state).await,
        "load_project" => tool_load_project(state, &args).await,
        "get_board_summary" => tool_get_board_summary(state).await,
        "search_components" => tool_search_components(state, &args).await,
        "get_component" => tool_get_component(state, &args).await,
        "search_nets" => tool_search_nets(state, &args).await,
        "get_net" => tool_get_net(state, &args).await,
        "find_nearby_components" => tool_find_nearby_components(state, &args).await,
        "list_power_landmarks" => tool_list_power_landmarks(state).await,
        "viewer_focus" => tool_viewer_focus(state, &args).await,
        other => Err(ToolError::UnknownTool(other.to_string())),
    }
}

/// Extracts a required non-empty string field from tool arguments.
fn require_string(args: &Value, field: &str) -> Result<String, ToolError> {
    let val = args
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::InvalidArgs(format!("missing required string argument '{field}'")))?;
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Err(ToolError::InvalidArgs(format!(
            "argument '{field}' must not be empty"
        )));
    }
    Ok(trimmed.to_string())
}

/// Extracts a required string field that is permitted to be empty (such as search `query`).
fn require_string_allow_empty(args: &Value, field: &str) -> Result<String, ToolError> {
    args.get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| ToolError::InvalidArgs(format!("missing required string argument '{field}'")))
}

/// Extracts an optional `BoardSide` filter (`"TOP"` or `"BOTTOM"`).
fn parse_optional_side(args: &Value, field: &str) -> Result<Option<BoardSide>, ToolError> {
    let Some(raw) = args.get(field) else {
        return Ok(None);
    };
    if raw.is_null() {
        return Ok(None);
    }
    let Some(s) = raw.as_str() else {
        return Err(ToolError::InvalidArgs(format!(
            "argument '{field}' must be 'TOP' or 'BOTTOM'"
        )));
    };
    let parsed = BoardSide::parse_loose(s).ok_or_else(|| {
        ToolError::InvalidArgs(format!(
            "invalid side '{s}'; expected 'TOP' or 'BOTTOM'"
        ))
    })?;
    Ok(Some(parsed))
}

/// Extracts an optional non-negative integer argument with a fallback default.
fn parse_optional_usize(args: &Value, field: &str, default: usize) -> Result<usize, ToolError> {
    let Some(raw) = args.get(field) else {
        return Ok(default);
    };
    if raw.is_null() {
        return Ok(default);
    }
    let n = raw.as_u64().ok_or_else(|| {
        ToolError::InvalidArgs(format!(
            "argument '{field}' must be a non-negative integer"
        ))
    })?;
    Ok(n as usize)
}

/// Tool 1: `health` — confirms E.I.S.L.E.R. runtime status and active project metadata.
async fn tool_health(state: &AppState) -> Result<Value, ToolError> {
    let snapshot = state.health_snapshot().await;
    Ok(serde_json::to_value(snapshot).expect("HealthStatus serialization is infallible"))
}

/// Tool 2: `load_project` — loads a `.brd`, `.zip`, or directory on a blocking worker thread,
/// replaces shared state, notifies WebSocket viewers, and returns [`eisler_core::BoardSummary`].
async fn tool_load_project(state: &AppState, args: &Value) -> Result<Value, ToolError> {
    let path = require_string(args, "path")?;

    // Offload file I/O, in-memory ZIP decompression, binary parsing, and R-tree construction
    // to Tokio's blocking pool so concurrent WebSocket heartbeats and HTTP requests stay fluid.
    let loaded = tokio::task::spawn_blocking(move || load_project_from_path(&path))
        .await
        .map_err(|e| ToolError::LoadFailed(format!("background loader task failed: {e}")))?
        .map_err(|e| ToolError::LoadFailed(e.to_string()))?;

    let summary = state.set_project(loaded).await;
    Ok(serde_json::to_value(summary).expect("BoardSummary serialization is infallible"))
}

/// Tool 3: `get_board_summary` — returns [`eisler_core::BoardSummary`] for the active board.
async fn tool_get_board_summary(state: &AppState) -> Result<Value, ToolError> {
    let summary = state.summary().await.ok_or(ToolError::NoBoardLoaded)?;
    Ok(serde_json::to_value(summary).expect("BoardSummary serialization is infallible"))
}

/// Tool 4: `search_components` — ranked fuzzy search across RefDes, value, device, and footprint.
async fn tool_search_components(state: &AppState, args: &Value) -> Result<Value, ToolError> {
    let q = require_string_allow_empty(args, "query")?;
    let side = parse_optional_side(args, "side")?;
    let limit = parse_optional_usize(args, "limit", 25)?;

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or(ToolError::NoBoardLoaded)?;

    let hits = query::search_components(&project.board, &q, side, limit);
    Ok(json!({
        "query": q,
        "side": side.map(|s| s.as_str()),
        "count": hits.len(),
        "components": hits,
    }))
}

/// Tool 5: `get_component` — returns [`eisler_core::ComponentDetails`] for a RefDes.
async fn tool_get_component(state: &AppState, args: &Value) -> Result<Value, ToolError> {
    let refdes = require_string(args, "refdes")?;

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or(ToolError::NoBoardLoaded)?;

    let details = query::get_component(&project.board, &refdes)
        .ok_or_else(|| ToolError::NotFound(format!("component '{refdes}' not found on loaded board")))?;
    Ok(serde_json::to_value(details).expect("ComponentDetails serialization is infallible"))
}

/// Tool 6: `search_nets` — ranked net lookup filtered by minimum pad count.
async fn tool_search_nets(state: &AppState, args: &Value) -> Result<Value, ToolError> {
    let q = require_string_allow_empty(args, "query")?;
    let min_pads = parse_optional_usize(args, "min_pads", 1)?;
    let limit = parse_optional_usize(args, "limit", 25)?;

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or(ToolError::NoBoardLoaded)?;

    let nets = query::search_nets(&project.board, &q, min_pads, limit);
    Ok(json!({
        "query": q,
        "min_pads": min_pads,
        "count": nets.len(),
        "nets": nets,
    }))
}

/// Tool 7: `get_net` — returns [`eisler_core::NetDetails`] with optional category grouping.
async fn tool_get_net(state: &AppState, args: &Value) -> Result<Value, ToolError> {
    let net_name = require_string(args, "net_name")?;
    let group_by_type = match args.get("group_by_type") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(ToolError::InvalidArgs(
                "argument 'group_by_type' must be a boolean".to_string(),
            ))
        }
    };

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or(ToolError::NoBoardLoaded)?;

    let details = query::get_net(&project.board, &net_name, group_by_type)
        .ok_or_else(|| ToolError::NotFound(format!("net '{net_name}' not found on loaded board")))?;
    Ok(serde_json::to_value(details).expect("NetDetails serialization is infallible"))
}

/// Tool 8: `find_nearby_components` — radial spatial lookup via the prebuilt R-tree index.
async fn tool_find_nearby_components(state: &AppState, args: &Value) -> Result<Value, ToolError> {
    let refdes = require_string(args, "refdes")?;
    let radius_mm = args
        .get("radius_mm")
        .and_then(Value::as_f64)
        .ok_or_else(|| ToolError::InvalidArgs("missing required numeric argument 'radius_mm'".to_string()))?;

    if !radius_mm.is_finite() || radius_mm < 0.0 {
        return Err(ToolError::InvalidArgs(
            "argument 'radius_mm' must be a finite non-negative number".to_string(),
        ));
    }

    let side = parse_optional_side(args, "side")?;

    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or(ToolError::NoBoardLoaded)?;

    let canonical_refdes = project
        .board
        .find_component(&refdes)
        .map(|c| c.refdes.clone())
        .ok_or_else(|| ToolError::NotFound(format!("component '{refdes}' not found on loaded board")))?;

    let hits = query::find_nearby_components(
        &project.board,
        &project.spatial,
        &canonical_refdes,
        radius_mm,
        side,
    )
    .ok_or_else(|| ToolError::NotFound(format!("component '{refdes}' not found on loaded board")))?;

    Ok(json!({
        "refdes": canonical_refdes,
        "radius_mm": radius_mm,
        "side": side.map(|s| s.as_str()),
        "count": hits.len(),
        "components": hits,
    }))
}

/// Tool 9: `list_power_landmarks` — generic heuristic report of inductors, sense resistors,
/// isolation jumpers/0-ohm links, and high-fanout power rails.
async fn tool_list_power_landmarks(state: &AppState) -> Result<Value, ToolError> {
    let guard = state.project.read().await;
    let project = guard.as_ref().ok_or(ToolError::NoBoardLoaded)?;

    let report = query::list_power_landmarks(&project.board);
    Ok(serde_json::to_value(report).expect("PowerLandmarksReport serialization is infallible"))
}

/// Tool 10: `viewer_focus` — validates targets against the loaded board and broadcasts
/// a live [`crate::ViewerEvent::ViewerFocus`] event to every connected Web UI WebSocket client.
async fn tool_viewer_focus(state: &AppState, args: &Value) -> Result<Value, ToolError> {
    // Parse optional string fields cleanly.
    let raw_refdes = match args.get("refdes") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(Value::String(_)) => None,
        Some(_) => {
            return Err(ToolError::InvalidArgs(
                "argument 'refdes' must be a string".to_string(),
            ))
        }
    };

    let raw_net = match args.get("net_name") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(Value::String(_)) => None,
        Some(_) => {
            return Err(ToolError::InvalidArgs(
                "argument 'net_name' must be a string".to_string(),
            ))
        }
    };

    let normalized_side = match args.get("side") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            let token = s.trim().to_ascii_uppercase();
            match token.as_str() {
                "TOP" | "T" | "FRONT" => Some("TOP".to_string()),
                "BOTTOM" | "BOT" | "B" | "BACK" => Some("BOTTOM".to_string()),
                "SPLIT" | "BOTH" | "DUAL" => Some("SPLIT".to_string()),
                _ => {
                    return Err(ToolError::InvalidArgs(format!(
                        "invalid side '{s}'; expected 'TOP', 'BOTTOM', or 'SPLIT'"
                    )))
                }
            }
        }
        Some(_) => {
            return Err(ToolError::InvalidArgs(
                "argument 'side' must be 'TOP', 'BOTTOM', or 'SPLIT'".to_string(),
            ))
        }
    };

    let visibility = match args.get("visibility") {
        None | Some(Value::Null) => None,
        Some(v) if v.is_object() => Some(v.clone()),
        Some(_) => {
            return Err(ToolError::InvalidArgs(
                "argument 'visibility' must be a JSON object".to_string(),
            ))
        }
    };

    // Validate that a board is loaded and canonicalize any specified RefDes or net name
    // so the browser UI receives exact board casing even if the caller passed lowercase.
    let (canonical_refdes, canonical_net) = {
        let guard = state.project.read().await;
        let project = guard.as_ref().ok_or(ToolError::NoBoardLoaded)?;

        let refdes = match raw_refdes {
            Some(r) => {
                let comp = project.board.find_component(&r).ok_or_else(|| {
                    ToolError::NotFound(format!("component '{r}' not found on loaded board"))
                })?;
                Some(comp.refdes.clone())
            }
            None => None,
        };

        let net_name = match raw_net {
            Some(n) => {
                let net = project.board.find_net(&n).ok_or_else(|| {
                    ToolError::NotFound(format!("net '{n}' not found on loaded board"))
                })?;
                Some(net.name.clone())
            }
            None => None,
        };

        (refdes, net_name)
    };

    let active_subscribers = state.broadcast_focus(
        canonical_refdes.clone(),
        canonical_net.clone(),
        normalized_side.clone(),
        visibility.clone(),
    );

    Ok(json!({
        "status": "focused",
        "active_subscribers": active_subscribers,
        "refdes": canonical_refdes,
        "net_name": canonical_net,
        "side": normalized_side,
        "visibility": visibility,
    }))
}
