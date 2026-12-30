---
description: Grounding, viewport-sync, privacy, and safety rules for inspecting PCBs through the E.I.S.L.E.R. MCP server.
---

<!--
  E.I.S.L.E.R. Antigravity Plugin Rules
  Automatically merged into the agent rule set whenever the `eisler` plugin is enabled.
-->

# E.I.S.L.E.R. Board Inspection Rules

When inspecting any printed circuit board (`.brd`, `.zip`, or project folder) with **E.I.S.L.E.R.**, follow these rules strictly:

1. **Communicate Exclusively Through Live MCP Tools (Zero Local Binary Parsing):**
   - Never write ad-hoc Python, shell scripts, or hex dumps to parse binary `.brd` files or extract `.zip` board archives directly.
   - All binary parsing, spatial indexing, and net/component queries are owned by the running Rust `eisler` application and accessed strictly via the `eisler` MCP tools.
2. **Never Guess Designators, Pinouts, or Net Names:**
   - Never assume or recall reference designators (`U*`, `R*`, `C*`, `L*`, `Q*`, `JP*`), pin numbers, component values, mounting sides, or rail names from memory or from a different motherboard.
   - Always verify every claim against live MCP responses (`get_board_summary`, `search_components`, `get_component`, `search_nets`, `get_net`, `find_nearby_components`, `list_power_landmarks`). If a part or net is absent from the loaded board, report that plainly.
3. **Always Synchronize the Open Browser Viewport (`viewer_focus`):**
   - Whenever you locate, inspect, or explain a specific component, pin, electrical net, power landmark, side (`TOP` / `BOTTOM`), or copper layer, call `viewer_focus(...)` so the user's local E.I.S.L.E.R. browser window automatically centers, flips side, highlights the net, or toggles visibility live.
4. **Never Commit or Leak Proprietary Board Files:**
   - Never stage, commit, push, or attach real-world proprietary `.brd`, `.jrl`, `.bdv`, `.fz`, `.cad`, or `.zip` board files to Git or external services. Only synthetic, self-generated fixtures (such as `examples/eisler-atlas-m1.brd`) may be stored in version control.
5. **Maintain Read-Only, Vendor-Neutral & Bench-Safety Discipline:**
   - E.I.S.L.E.R. is a 100% independent, read-only layout reader with zero affiliation to other PCB viewers or EDA tools and zero warranty ("AS IS").
   - When guiding physical electronics diagnostics or probing, remind the user to verify pin-1 orientation, continuity, polarity, and voltages directly on the physical board with proper test equipment before powering or reworking hardware.
