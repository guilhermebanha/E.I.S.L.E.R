//! # Shared Application State & Local Resource Discovery (`eisler-cli`)
//!
//! Re-exports the thread-safe [`AppState`] and [`HealthStatus`] types defined in
//! [`eisler_mcp`] so the HTTP/WebSocket server (`http.rs`), CLI entrypoint
//! (`main.rs`), and embedded MCP server all share a single source of truth.
//!
//! Also provides 100% offline local discovery helpers for:
//! - The optional synthetic demonstration board (`examples/eisler-atlas-m1.brd`).
//! - The standalone `DISCLAIMERS.md` document (with a built-in clean-room copy so
//!   `GET /api/disclaimers` works even when the single binary runs standalone).

use std::fs;
use std::path::{Path, PathBuf};

use eisler_core::{load_project_from_path, BoardSummary, ProjectError};

// Re-export shared state types from `eisler-mcp` for unified imports across `eisler-cli`.
pub use eisler_mcp::{AppState, HealthStatus, SERVER_VERSION};

/// Relative path to the clean-room synthetic demonstration board shipped with E.I.S.L.E.R.
const DEMO_BOARD_REL_PATH: &str = "examples/eisler-atlas-m1.brd";

/// Relative filename of the independent PCB reader disclaimers document.
const DISCLAIMERS_REL_PATH: &str = "DISCLAIMERS.md";

/// Maximum ancestor directory levels searched above CWD or the executable directory.
///
/// Depth 4 cleanly covers running from `<repo>/target/release/eisler` or from a
/// nested crate directory like `<repo>/crates/eisler-cli`.
const MAX_ANCESTOR_DEPTH: usize = 4;

/// Built-in offline copy of the four E.I.S.L.E.R. independent-reader disclaimers.
///
/// Used automatically whenever `DISCLAIMERS.md` is not present alongside the
/// standalone binary on disk, ensuring zero network access is ever required.
const BUILTIN_DISCLAIMERS_MD: &str = r#"# E.I.S.L.E.R. — Disclaimers

## 1. Independent Project & Zero Affiliation
**E.I.S.L.E.R.** (*Every Interconnection Starts as Logic, Evolves into Reliability*) is a 100% independent, clean-room, open-source **read-only PCB layout reader** written from scratch in Rust. It has **zero correlation, affiliation, sponsorship, endorsement, or shared codebase** with any other PCB viewer, boardview tool, EDA suite (such as OpenBoardView, KiCad, or commercial PCB layout viewers), or motherboard manufacturer.

## 2. Read-Only Viewer Scope
E.I.S.L.E.R. strictly reads user-supplied board layout files in memory to visualize copper layers, board outlines, components, reference designators (piece numbers), pins, and electrical connectivity. It never modifies user board files, does not edit PCB designs, and does not wrap, bundle, or bypass any third-party software or licensing mechanism.

## 3. User-Supplied Files & Hardware Safety ("AS IS")
Users are solely responsible for ensuring they have the legal right to open any board layout files or project archives they load into E.I.S.L.E.R. This software is provided **"AS IS"**, without warranty of any kind. Any electronics inspection, multimeter probing, soldering, or hardware repair performed while referencing this viewer is strictly at the user's own risk.

## 4. Privacy & Zero Data Collection
E.I.S.L.E.R. runs **100% locally and offline-first**. There are **no accounts, no logins, no analytics, no telemetry, no crash reporters, and zero outbound network connections**. Every board file, archive, and inspection query stays strictly on your own machine.
"#;

/// Searches for a relative local file starting from the current working directory
/// and then from the running executable's directory, walking up to [`MAX_ANCESTOR_DEPTH`]
/// parent directories in each tree.
fn find_local_resource(relative_path: &str) -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::with_capacity(2);

    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            roots.push(exe_dir.to_path_buf());
        }
    }

    for root in roots {
        let mut cursor: Option<&Path> = Some(root.as_path());
        for _ in 0..=MAX_ANCESTOR_DEPTH {
            let Some(dir) = cursor else {
                break;
            };
            let candidate = dir.join(relative_path);
            if candidate.is_file() {
                return Some(candidate);
            }
            cursor = dir.parent();
        }
    }

    None
}

/// Locates the bundled synthetic demonstration board (`examples/eisler-atlas-m1.brd`)
/// relative to the current working directory or the executable's ancestor directories.
pub fn find_demo_board_path() -> Option<PathBuf> {
    find_local_resource(DEMO_BOARD_REL_PATH)
}

/// Loads `DISCLAIMERS.md` from disk if found relative to CWD or the binary; otherwise
/// returns [`BUILTIN_DISCLAIMERS_MD`] so offline standalone deployments always work.
pub fn load_disclaimers_markdown() -> String {
    if let Some(path) = find_local_resource(DISCLAIMERS_REL_PATH) {
        if let Ok(contents) = fs::read_to_string(&path) {
            if !contents.trim().is_empty() {
                return contents;
            }
        }
    }
    BUILTIN_DISCLAIMERS_MD.to_string()
}

/// Loads any `.brd` file, `.zip` archive, or local project directory from `path` on a
/// blocking worker thread, installs it into shared [`AppState`], and broadcasts a
/// [`eisler_mcp::ViewerEvent::BoardLoaded`] event to connected WebSocket clients.
pub async fn load_path_into_state(
    state: &AppState,
    path: PathBuf,
) -> Result<BoardSummary, ProjectError> {
    let loaded = tokio::task::spawn_blocking(move || load_project_from_path(&path))
        .await
        .map_err(|join_err| ProjectError::Io {
            path: "<worker-thread>".to_string(),
            source: std::io::Error::other(join_err.to_string()),
        })??;

    Ok(state.set_project(loaded).await)
}
