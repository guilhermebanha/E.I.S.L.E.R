<div align="center">

<br />

<img src="assets/eisler-wordmark.svg" alt="E.I.S.L.E.R. — Open-Source Read-Only PCB Layout Reader" width="660" />

<h3><em>Every Interconnection Starts as Logic, Evolves into Reliability</em></h3>

<p>
  <strong>A fast, single-binary Rust read-only PCB layout reader with a precision Canvas2D bench UI and embedded MCP server.</strong><br />
  100% local · Zero telemetry · Zero accounts · Built clean-room from scratch.
</p>

<p>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-GPLv3-D9822B?style=flat-square&logo=gnu&logoColor=white" alt="License: GPLv3" /></a>
  <img src="https://img.shields.io/badge/Rust-Single_Binary-161B22?style=flat-square&logo=rust&logoColor=D9822B" alt="Rust Single Binary" />
  <img src="https://img.shields.io/badge/Web_UI-Svelte_5_%2B_Canvas2D-161B22?style=flat-square&logo=svelte&logoColor=D9822B" alt="Svelte 5 + Canvas2D" />
  <img src="https://img.shields.io/badge/MCP-HTTP_%2B_Stdio-161B22?style=flat-square&labelColor=161B22&color=2A333D" alt="MCP HTTP + Stdio" />
  <img src="https://img.shields.io/badge/Telemetry-Zero-238636?style=flat-square" alt="Zero Telemetry" />
  <img src="https://img.shields.io/badge/Runtime-100%25_Offline-161B22?style=flat-square" alt="100% Offline" />
</p>

<p>
  <a href="#highlights">Highlights</a> &nbsp;·&nbsp;
  <a href="#preview">Preview</a> &nbsp;·&nbsp;
  <a href="#quickstart">Quickstart</a> &nbsp;·&nbsp;
  <a href="#reference-motherboard">Reference Board</a> &nbsp;·&nbsp;
  <a href="#mcp--antigravity-skill">MCP &amp; AI Skill</a> &nbsp;·&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;·&nbsp;
  <a href="./DISCLAIMERS.md">Disclaimers</a>
</p>

</div>

![E.I.S.L.E.R. Workbench — Atlas-M1 Reference Motherboard with +1V05_CORE Net Highlighted](assets/screenshot-workbench.png)

<p align="center">
  <sub><em>Tracing <code>+1V05_CORE</code> on the bundled synthetic <strong>Atlas-M1</strong> Mini-ITX motherboard — from <code>U2</code> (TPS53355) through <code>L3</code>, <code>R13</code> (5 mΩ shunt), and <code>C15</code>/<code>C16</code> into the <code>U6</code> BGA, with inner <code>PWR</code> planes, categorized net membership, and dynamic copper layer controls.</em></sub>
</p>

<br />

> [!NOTE]
> **Named in tribute to Paul Eisler (1907–1992)** — the Austrian-born electrical engineer who invented the modern etched copper printed circuit board in London in **1936**, turning fragile hand-wired harnesses into durable planar interconnections.

---

## Highlights

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Clean-Room Rust Core</h3>
      Binary <code>.brd</code> parser (v16.0–v17.5+), in-memory <code>.zip</code> archive extraction, recursive project folder loading, and an <code>O(log N)</code> R-tree spatial index (<code>rstar</code>) compiled into one fast native executable.
    </td>
    <td width="50%" valign="top">
      <h3>60 fps Precision Bench UI</h3>
      Matte dark CAD drafting interface served straight from the binary via <code>rust-embed</code> with self-hosted fonts, cursor-anchored zoom, TOP / auto-mirrored BOTTOM / Split View, and a pad-snapping mm caliper.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Full Layer Visibility Matrix</h3>
      Dynamically discovers any board's copper stackup and exposes per-layer enable/disable toggles (<code>1</code>–<code>9</code>), opacity sliders, copper pours, tracks, vias, package outlines, RefDes, part values, pin numbers, Pin-1 dots, and 6 bench presets.
    </td>
    <td width="50%" valign="top">
      <h3>Net Tracing &amp; Power Landmarks</h3>
      Click any pad or trace to illuminate the full electrical net across layers, isolate it with <strong>Solo Net (<code>H</code>)</strong>, browse grouped net members, or jump straight to coils, sense shunts, jumpers, and high-fanout rails.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Embedded MCP + Live Sync</h3>
      Ships an embedded Rust <strong>Model Context Protocol</strong> server (Streamable HTTP <code>/mcp</code> + headless Stdio <code>eisler mcp</code>) with 10 read-only inspection tools and live WebSocket <code>viewer_focus</code> viewport control.
    </td>
    <td width="50%" valign="top">
      <h3>Offline-First &amp; Copyleft Free</h3>
      Zero logins, zero cloud, zero analytics, zero external CDNs. Every module, binary offset, and coordinate transform is thoroughly commented and licensed under <strong>GNU GPLv3</strong>.
    </td>
  </tr>
</table>

---

## Preview

![E.I.S.L.E.R. Synchronized Split View — TOP and Auto-Mirrored BOTTOM with PWR Plane and U6 BGA Pinout](assets/screenshot-split.png)

<p align="center">
  <sub><em><strong>Synchronized Split View (<code>S</code>):</strong> TOP side on the left and auto-mirrored BOTTOM side on the right (matching a physical flip on the bench), exposing the under-BGA decoupling farm (<code>C30</code>–<code>C45</code>), inner <code>PWR</code> plane islands, and the searchable 100-pin BGA pinout table for <code>U6</code>.</em></sub>
</p>

---

## Quickstart

**Prerequisites:** [Rust toolchain](https://www.rust-lang.org/tools/install) (edition 2021+) and [Node.js](https://nodejs.org/) (for building the embedded Web UI bundle once).

### 1. Build the Web UI & Single Rust Binary

```bash
# Linux / macOS
cd web && npm install && npm run build && cd .. && cargo build --release
```

```powershell
# Windows (PowerShell)
cd web; npm install; npm run build; cd ..; cargo build --release
```

### 2. Open the Included Reference Board (or Any `.brd` / `.zip` / Folder)

```bash
# Try immediately with the bundled synthetic Mini-ITX motherboard:
./target/release/eisler open ./examples/eisler-atlas-m1.brd

# Or open any user-supplied .brd file, .zip archive, or project directory:
./target/release/eisler open ./MyBoardProject.zip
```

### 3. Inspect Locally & Connect MCP Clients

`eisler open` launches your browser automatically on loopback with zero external connections:

| Service | Local Endpoint | Notes |
| :--- | :--- | :--- |
| **CAD Web UI** | `http://127.0.0.1:4173` | Drag-and-drop `.brd` or `.zip` directly into the window anytime |
| **Embedded MCP (HTTP)** | `http://127.0.0.1:4173/mcp` | Streamable HTTP JSON-RPC 2.0 + live browser `viewer_focus` sync |
| **Live Viewport Sync** | `ws://127.0.0.1:4173/ws` | Real-time board load and focus events between MCP and browser |

> **CLI Modes:** Use `eisler serve [PATH]` to start the local server without auto-opening a browser, or `eisler mcp [PATH]` to run the headless Stdio MCP server directly.

---

## Reference Motherboard

No proprietary board files are needed to try E.I.S.L.E.R. The repository ships with **[`examples/eisler-atlas-m1.brd`](./examples/eisler-atlas-m1.brd)** (**Atlas-M1 Rev 1.0**) — a 100% invented, clean-room, yet electrically coherent Mini-ITX embedded motherboard built with real electronic components:

| Metric | Specification |
| :--- | :--- |
| **Board Outline & Stackup** | `170.0 × 170.0 mm` chamfered Mini-ITX · 4 copper layers (`TOP`, `GND`, `PWR`, `BOTTOM`) |
| **Geometry & Connectivity** | `133` components (`114` TOP / `19` BOT) · `637` pads · `135` nets (`132` connected) · `44` vias · `79` tracks · `7` copper pours |
| **Real Component Highlights** | `TPS51225C` (5V/3.3V buck), `TPS53355` (1.05V core), `MPQ8636` + `TPS51200` (1.2V DDR4 + 0.6V VTT), `STM32G071RBT6` (EC sequencer), `MIMX8ML8DVNLZAB` (i.MX8M Plus BGA), `MT40A512M16LY` (DDR4 + 240 Ω ZQ), `W25Q128JVSIQ` (QSPI flash), `RTL8211FI-CG` (GbE PHY + 2.49 kΩ RSET), `TPD4E05U06` + `TPS25947` (USB-C + 5.1 kΩ CC1/CC2), `9FGV0241` + M.2 NVMe (`100 nF` PCIe TX AC caps) |

See **[`examples/README.md`](./examples/README.md)** for the full subsystem breakdown, datasheet feedback divider math, and regeneration command.

---

## MCP & Antigravity Skill

The [`antigravity-plugin/`](./antigravity-plugin) directory packages the **Antigravity MCP Communicator** plugin. By design, the plugin performs **zero binary parsing itself**—all parsing, spatial indexing, and queries run strictly inside the compiled Rust `eisler` application, while AI assistants communicate over MCP and synchronize your open browser window live via `viewer_focus`.

```json
{
  "mcpServers": {
    "eisler": {
      "url": "http://127.0.0.1:4173/mcp"
    }
  }
}
```

<details>
<summary><strong>Headless Stdio Fallback &amp; All 10 Embedded MCP Tools</strong></summary>

<br />

For headless MCP clients without HTTP, configure Stdio transport directly:

```json
{
  "mcpServers": {
    "eisler": {
      "command": "eisler",
      "args": ["mcp"]
    }
  }
}
```

| Tool | Arguments | Purpose |
| :--- | :--- | :--- |
| `health` | *(none)* | Confirm E.I.S.L.E.R. is running, return version & active board status |
| `load_project` | `path` | Load any `.brd`, `.zip`, or project folder into the live session |
| `get_board_summary` | *(none)* | Board size (mm), dynamic layer stackup, entity counts, discovered files |
| `search_components` | `query`, `side?`, `limit?` | Fuzzy search by RefDes, part value, or footprint |
| `get_component` | `refdes` | Coordinates, rotation, package, value, and complete pin-to-net table |
| `search_nets` | `query`, `min_pads?`, `limit?` | Ranked electrical net search filtered by minimum pad count |
| `get_net` | `net_name`, `group_by_type?` | All pins on a net, grouped by type (ICs, MOSFETs, Inductors, Jumpers, etc.) |
| `find_nearby_components` | `refdes`, `radius_mm`, `side?` | R-tree spatial proximity scan around any RefDes on TOP and/or BOTTOM |
| `list_power_landmarks` | *(none)* | Heuristic discovery of inductors, sense shunts, jumpers/0Ω links & power rails |
| `viewer_focus` | `refdes?`, `net_name?`, `side?`, `visibility?` | Live WebSocket command to pan/zoom, flip side, highlight a net, or toggle layers |

Full parameter schemas and agent runbooks live in [`antigravity-plugin/skills/eisler/SKILL.md`](./antigravity-plugin/skills/eisler/SKILL.md) and [`references/mcp-tools.md`](./antigravity-plugin/skills/eisler/references/mcp-tools.md).

</details>

---

## Keyboard Controls & Visibility Presets

<details>
<summary><strong>Bench Hotkeys &amp; Built-In Visibility Presets</strong></summary>

<br />

### Controls

| Shortcut | Action |
| :--- | :--- |
| `F` | Flip between **TOP** and **BOTTOM** (automatically X-mirrors BOTTOM) |
| `S` | Toggle **Split View** (synchronized TOP &amp; Mirrored BOTTOM side-by-side) |
| `Ctrl+K` | Open **Fuzzy Search Palette** across RefDes, part values, footprints, and nets |
| `M` | Toggle **Distance Caliper** (pad/via-snapping Euclidean &amp; ΔX/ΔY measurement in mm) |
| `H` | **Solo Net** — highlight the selected net and dim unrelated copper/pads |
| `R` | **Fit View** — frame the entire board outline in the viewport |
| `1`–`9` | Toggle **Copper Layers 1–9** dynamically |
| `[` / `]` | Collapse or expand the Visibility and Inspector panes |

### Built-In Visibility Presets

| Preset | Purpose |
| :--- | :--- |
| **Bench** | Balanced general diagnostics (outline, outer copper, pads, vias, package outlines, RefDes, values, Pin-1 dots) |
| **Top Only** | Isolate TOP copper and TOP-mounted components |
| **Bottom Only** | Isolate BOTTOM copper and BOTTOM-mounted components |
| **Power &amp; Vias** | Highlight power planes, vias, pads, and RefDes while decluttering signal traces |
| **Copper Trace** | Inspect all copper layers, tracks, pours, pads, and vias without silkscreen noise |
| **Minimal** | Clean mechanical outline, pads, and RefDes for fast probing |

</details>

---

## Architecture

```mermaid
flowchart LR
    Input[".brd / .zip / Project Folder"] --> Core["eisler-core (Clean-Room Rust Parser + Spatial R-Tree)"]
    Core --> State["Shared In-Memory BoardModel (Read-Only)"]
    State --> WebSrv["eisler-cli (axum HTTP + WebSocket + rust-embed)"]
    WebSrv <-->|"Render Payload + Live Viewport Sync"| Browser["Browser Web UI (Svelte 5 + Canvas2D)"]
    State --> MCP["eisler-mcp (Embedded MCP Server: /mcp + Stdio)"]
    MCP <-->|"MCP Protocol (Streamable HTTP or Stdio)"| Skill["Antigravity Plugin (MCP Communicator)"]
    MCP -.->|"Live viewer_focus & Visibility Updates"| WebSrv
```

<details>
<summary><strong>Cargo Workspace &amp; Repository Tree</strong></summary>

```text
E.I.S.L.E.R/
├── Cargo.toml                           # Cargo workspace manifest (GPL-3.0-or-later)
├── LICENSE                              # GNU General Public License v3.0
├── DISCLAIMERS.md                       # Independence, read-only scope, safety & privacy notices
├── README.md                            # Project overview & visual showcase
├── assets/
│   ├── eisler-wordmark.svg              # Minimalist PCB-trace SVG wordmark
│   ├── screenshot-workbench.png         # Workbench hero capture (Atlas-M1 + net highlight)
│   └── screenshot-split.png             # Synchronized Split View capture (TOP + BOT mirrored)
├── examples/
│   ├── README.md                        # Atlas-M1 electrical architecture & BOM
│   └── eisler-atlas-m1.brd              # Synthetic Mini-ITX reference motherboard
├── crates/
│   ├── eisler-core/                     # Clean-room binary .brd parser, writer, loader, R-tree & queries
│   ├── eisler-mcp/                      # Embedded Rust MCP server (Streamable HTTP /mcp + Stdio)
│   └── eisler-cli/                      # Single-binary CLI (`open`, `serve`, `mcp`), axum & WS sync
├── web/                                 # Local Canvas2D Web UI (Vite + Svelte 5 + TypeScript, zero CDNs)
└── antigravity-plugin/                  # Antigravity Skill + Rules + MCP Communicator config
```

</details>

---

## Disclaimers

E.I.S.L.E.R. is a **100% independent, clean-room, open-source read-only PCB layout reader** with **zero correlation, affiliation, sponsorship, endorsement, or shared code** with any other PCB viewer, boardview tool, EDA suite (such as OpenBoardView, KiCad, or commercial PCB viewers), or motherboard manufacturer. It collects zero data, makes zero outbound network requests, and is provided **"AS IS"** without warranty.

Please read **[`DISCLAIMERS.md`](./DISCLAIMERS.md)** in full before referencing layout views during electronics diagnostics or hardware rework.

---

## Contributing & License

<div align="center">

Licensed under the **[GNU General Public License v3.0 (`GPL-3.0-or-later`)](./LICENSE)**.

</div>

Every fork and derivative distribution remains free and open-source under GPLv3 so hardware repair knowledge stays open for everyone. When contributing:

1. **Never commit proprietary or real-world motherboard files** (`.brd`, `.jrl`, `.bdv`, `.fz`, `.cad`, `.zip`). Only synthetic, clean-room fixtures belong in Git.
2. **Keep every module well-commented** so readers can learn from every binary offset, rendering transform, and query algorithm.
3. **Preserve strict clean-room & zero-telemetry discipline**—no accounts, no external CDNs, and no proprietary EDA vendor references.
