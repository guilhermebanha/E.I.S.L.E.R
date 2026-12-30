//! # `eisler` — Single-Binary E.I.S.L.E.R. CLI, Local Web UI Server & Embedded MCP Server
//!
//! > **E**very **I**nterconnection **S**tarts as **L**ogic, **E**volves into **R**eliability
//! > *Named in tribute to **Paul Eisler** (1907–1992), inventor of the modern etched PCB.*
//!
//! Provides three crisp local modes from one zero-telemetry binary:
//! - `eisler open  [PATH] [--host 127.0.0.1] [--port 4173] [--no-browser]`
//!   Starts the local Web UI + WebSocket + Streamable HTTP `/mcp` server and opens
//!   the viewer in the system default browser (unless `--no-browser` is passed).
//! - `eisler serve [PATH] [--host 127.0.0.1] [--port 4173]`
//!   Starts the exact same local Web UI + WebSocket + `/mcp` server without launching a browser.
//! - `eisler mcp   [PATH]`
//!   Runs the headless newline-delimited JSON-RPC 2.0 Stdio MCP server on `stdin`/`stdout`,
//!   keeping all diagnostic logs strictly on `stderr`.

mod http;
mod state;

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use tokio::net::TcpListener;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

use crate::state::{load_path_into_state, AppState};

/// Top-level command-line parser for the `eisler` binary.
#[derive(Debug, Parser)]
#[command(
    name = "eisler",
    version,
    about = "E.I.S.L.E.R. — Independent, local, read-only PCB layout viewer and embedded MCP server."
)]
struct Cli {
    /// Subcommand selecting interactive browser mode, headless HTTP/MCP server mode, or Stdio MCP mode.
    #[command(subcommand)]
    command: Commands,
}

/// Supported CLI subcommands.
#[derive(Debug, Subcommand)]
enum Commands {
    /// Start the local Web UI + WebSocket + `/mcp` server and auto-open it in the default browser.
    Open {
        /// Optional path to a `.brd` file, `.zip` archive, or local project directory to preload.
        path: Option<PathBuf>,

        /// Local interface IP address to bind (defaults to loopback `127.0.0.1`).
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Local TCP port to bind (defaults to `4173`).
        #[arg(long, default_value_t = 4173)]
        port: u16,

        /// Skip launching the system browser automatically after the server starts listening.
        #[arg(long, default_value_t = false)]
        no_browser: bool,
    },

    /// Start the local Web UI + WebSocket + `/mcp` server without auto-opening a browser window.
    Serve {
        /// Optional path to a `.brd` file, `.zip` archive, or local project directory to preload.
        path: Option<PathBuf>,

        /// Local interface IP address to bind (defaults to loopback `127.0.0.1`).
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Local TCP port to bind (defaults to `4173`).
        #[arg(long, default_value_t = 4173)]
        port: u16,
    },

    /// Run the headless Stdio JSON-RPC 2.0 MCP server (`stdin`/`stdout`), logging strictly to `stderr`.
    Mcp {
        /// Optional path to a `.brd` file, `.zip` archive, or local project directory to preload.
        path: Option<PathBuf>,
    },
}

/// Configures `tracing` to emit structured logs strictly to `stderr`.
///
/// Routing logs to `stderr` across all modes guarantees `eisler mcp` never corrupts
/// the newline-delimited JSON-RPC stream on `stdout`.
fn init_logging(default_level: &str) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();
}

/// Preloads an optional startup `.brd`, `.zip`, or directory into shared [`AppState`].
async fn preload_optional_project(state: &AppState, path: Option<PathBuf>) -> Result<()> {
    let Some(path) = path else {
        return Ok(());
    };

    info!(path = %path.display(), "Preloading PCB project on startup");
    let summary = load_path_into_state(state, path.clone())
        .await
        .with_context(|| format!("failed to load initial PCB project '{}'", path.display()))?;

    info!(
        board = %summary.board_name,
        layers = summary.layers.len(),
        components = summary.component_count,
        pads = summary.pad_count,
        nets = summary.net_count,
        "PCB project loaded cleanly (100% read-only in memory)"
    );
    Ok(())
}

/// Starts the Axum HTTP + WebSocket + `/mcp` server and optionally opens the default browser.
async fn run_http_server(
    path: Option<PathBuf>,
    host: String,
    port: u16,
    open_browser: bool,
) -> Result<()> {
    let state = AppState::new();
    preload_optional_project(&state, path).await?;

    let ip: IpAddr = host
        .parse()
        .with_context(|| format!("invalid --host IP address '{host}' (expected e.g. 127.0.0.1)"))?;
    let bind_addr = SocketAddr::new(ip, port);

    let listener = TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("failed to bind local HTTP server on {bind_addr}"))?;
    let local_addr = listener
        .local_addr()
        .context("failed to read bound socket address")?;

    // If bound to a wildcard address (0.0.0.0 or ::), point the browser URL at localhost
    // so desktop browsers can open it cleanly on every operating system.
    let display_host = if local_addr.ip().is_unspecified() {
        "127.0.0.1".to_string()
    } else if local_addr.ip().is_ipv6() {
        format!("[{}]", local_addr.ip())
    } else {
        local_addr.ip().to_string()
    };
    let web_url = format!("http://{display_host}:{}", local_addr.port());
    let mcp_url = format!("{web_url}/mcp");
    let ws_url = format!("ws://{display_host}:{}/ws", local_addr.port());

    info!("E.I.S.L.E.R. local server listening:");
    info!("  Web UI:     {web_url}");
    info!("  MCP (HTTP): {mcp_url}");
    info!("  WebSocket:  {ws_url}");
    info!("  Press Ctrl+C to stop.");

    if open_browser {
        // Use `open::that_detached` so launching the browser never blocks the Tokio runtime.
        if let Err(err) = open::that_detached(&web_url) {
            warn!(
                url = %web_url,
                error = %err,
                "Could not auto-open system browser; open the Web UI URL manually"
            );
        }
    }

    let router = http::build_router(state);
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("local HTTP server exited unexpectedly")?;

    info!("E.I.S.L.E.R. server shut down cleanly");
    Ok(())
}

/// Resolves when the user presses `Ctrl+C` (SIGINT) so Axum can drain active sockets cleanly.
async fn shutdown_signal() {
    if let Err(err) = tokio::signal::ctrl_c().await {
        error!(error = %err, "Failed to install Ctrl+C shutdown signal handler");
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Open {
            path,
            host,
            port,
            no_browser,
        } => {
            init_logging("info");
            run_http_server(path, host, port, !no_browser).await
        }
        Commands::Serve { path, host, port } => {
            init_logging("info");
            run_http_server(path, host, port, false).await
        }
        Commands::Mcp { path } => {
            // Default to `warn` in headless Stdio MCP mode so stderr stays quiet unless RUST_LOG is set.
            init_logging("warn");
            let state = AppState::new();
            preload_optional_project(&state, path).await?;
            eisler_mcp::run_stdio_server(state)
                .await
                .context("Stdio MCP server exited with an I/O error")
        }
    }
}
