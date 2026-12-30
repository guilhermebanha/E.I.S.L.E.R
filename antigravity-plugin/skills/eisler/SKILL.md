---
name: eisler
description: >-
  Communicate with a running E.I.S.L.E.R. read-only PCB layout reader over MCP
  to load .brd/.zip/folder board projects, inspect components, pinouts, nets,
  spatial neighbors, and power landmarks, and synchronize the live browser
  viewport. Use whenever the user asks to open, explore, trace, troubleshoot,
  or highlight components, pins, rails, or layers on a PCB layout with E.I.S.L.E.R.
---

<!--
  E.I.S.L.E.R. MCP Communicator Skill
  Zero binary parsing happens in this skill — it orchestrates the live Rust
  `eisler` application strictly through its 10 MCP tools.
-->

# E.I.S.L.E.R. — MCP Communicator Runbook

This skill operates **strictly as an MCP communicator** to the local **E.I.S.L.E.R.** Rust binary (`eisler`). Do **not** parse `.brd` or `.zip` files yourself; let the running E.I.S.L.E.R. backend handle all binary decoding, R-tree spatial queries, and live browser synchronization.

## Step 1 — Check Connection (`health`)

1. Call the MCP tool `health` (no arguments) on the `eisler` server (`http://127.0.0.1:4173/mcp`).
2. Inspect the response to confirm:
   - The E.I.S.L.E.R. server is reachable and report its version.
   - Whether a board project is already loaded in the active session (`loaded: true/false`, `board_name`, `source_path`).
3. **If `health` fails (connection refused / server not running):**
   - Start the local E.I.S.L.E.R. server in the background (or instruct the user to run it):
     - To open both the local browser Web UI (`http://127.0.0.1:4173`) and embedded MCP endpoint (`http://127.0.0.1:4173/mcp`) with a board:
       ```bash
       eisler open <path-to-board-or-zip-or-folder>
       ```
     - To start the local Web UI + `/mcp` HTTP server without auto-opening a browser window:
       ```bash
       eisler serve
       ```
     - *(Headless Stdio fallback)*: If running in a headless environment without HTTP, point `mcp_config.json` at Stdio mode (`"command": "eisler", "args": ["mcp"]`)—see [`references/mcp-tools.md`](./references/mcp-tools.md#transport-configuration-http-vs-stdio).
   - Call `health` again to verify the server is up before proceeding.

## Step 2 — Load a Board Project (`load_project`)

1. When the user supplies a path to a `.brd` file, `.zip` project archive, or local project directory—or asks to inspect the bundled synthetic reference motherboard (`examples/eisler-atlas-m1.brd`)—call:
   ```json
   { "path": "./examples/eisler-atlas-m1.brd" }
   ```
   using `load_project`.
2. Immediately follow with `get_board_summary` to establish the board's exact physical dimensions (`width_mm` × `height_mm`), dynamic copper stackup (`layers`), component/pad/net counts, and discovered companion files.

## Step 3 — Inspect Strictly via MCP Tools

Never guess designators, pin assignments, or electrical nets from memory. Use the dedicated inspection tools:

| Goal | MCP Tool(s) to Call |
| :--- | :--- |
| Understand board size, stackup & entity counts | `get_board_summary` |
| Find parts by RefDes, value, or footprint | `search_components(query, side?, limit?)` |
| Read exact X/Y, side, rotation & full pinout | `get_component(refdes)` |
| Find rails or signal nets by name/pattern | `search_nets(query, min_pads?, limit?)` |
| List all pins on a net (grouped by part type) | `get_net(net_name, group_by_type: true)` |
| Find surrounding components within a radius | `find_nearby_components(refdes, radius_mm, side?)` |
| Discover inductors, shunts, jumpers & main rails | `list_power_landmarks` |

### Common Inspection Flows

- **Power-Rail / Short-to-Ground Triage:**
  1. Call `list_power_landmarks` to discover inductors, current-sense resistors, isolation jumpers/0Ω links, and high-fanout power nets.
  2. Call `get_net(net_name, group_by_type: true)` on the target rail to separate ICs, MOSFETs, inductors, jumpers, and decoupling capacitors cleanly.
  3. Call `viewer_focus(net_name: "<RAIL>", visibility: { "preset": "probe", "solo_net": true })` so the user can visually trace the rail immediately.
- **Component Pinout & Neighborhood Inspection:**
  1. Call `get_component(refdes)` to obtain the exact mounting `side`, coordinates, and full pin-to-net table.
  2. Call `find_nearby_components(refdes, radius_mm)` (for example `radius_mm: 8.0`) to locate adjacent test points, pull-ups, or decoupling caps on `TOP` and/or `BOTTOM`.
  3. Call `viewer_focus(refdes: "<REFDES>", side: "<SIDE>")` to center the part live in the browser.

## Step 4 — Always Sync the Browser Viewport (`viewer_focus`)

Whenever your explanation highlights a specific component, pin, electrical net, power landmark, board side, or copper layer, call `viewer_focus(...)` **in the same turn** so the user's open browser UI tracks your explanation in real time:

- Center on a component and flip to its side:
  ```json
  { "refdes": "U1", "side": "TOP" }
  ```
- Solo-highlight an electrical net with bench-probe visibility:
  ```json
  {
    "net_name": "+3V3_ALW",
    "visibility": {
      "preset": "probe",
      "solo_net": true
    }
  }
  ```
- Inspect TOP and BOTTOM simultaneously around a through-hole or via area:
  ```json
  { "refdes": "U1", "side": "SPLIT" }
  ```

## Step 5 — Verify & Cite Grounded Data

- Quote exact `refdes`, `pin_number`, `part_value`, `side`, `net_name`, and millimeter coordinates returned by the MCP tools.
- Remind the user during physical hardware troubleshooting that E.I.S.L.E.R. is a read-only viewer provided "AS IS"—always confirm pin-1 orientation, continuity, and voltages directly with test instruments before powering or soldering.

---

## Reference Documentation

For complete JSON input schemas, example request/response payloads for all **10 MCP tools**, exact `visibility` flag definitions, built-in visibility presets, and the Stdio MCP fallback config, read:

- [`references/mcp-tools.md`](./references/mcp-tools.md)
