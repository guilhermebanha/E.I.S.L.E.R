<!--
  E.I.S.L.E.R. — Complete MCP Tool Schema & Visibility Preset Reference
  Loaded on demand via progressive disclosure from skills/eisler/SKILL.md.
-->

# E.I.S.L.E.R. MCP Tools Reference

The embedded Rust MCP server (`eisler-mcp`) exposes **10 tools** over Streamable HTTP (`http://127.0.0.1:4173/mcp`) and Stdio (`eisler mcp`). All coordinates are normalized to **millimeters (mm)** in standard right-handed board coordinates (`+X` right, `+Y` up when viewing `TOP`).

---

## Tool Index

| # | Tool Name | Mutates State? | Summary |
| :-: | :--- | :---: | :--- |
| 1 | [`health`](#1-health) | No | Confirm server liveness, version, and loaded board status |
| 2 | [`load_project`](#2-load_project) | Session load | Load any `.brd`, `.zip`, or local project directory |
| 3 | [`get_board_summary`](#3-get_board_summary) | No | Dimensions (mm), stackup layers, entity counts, companion files |
| 4 | [`search_components`](#4-search_components) | No | Fuzzy search components by RefDes, value, or footprint |
| 5 | [`get_component`](#5-get_component) | No | Placement, rotation, bounding box, and full pin-to-net table |
| 6 | [`search_nets`](#6-search_nets) | No | Search electrical nets by pattern and minimum pad fanout |
| 7 | [`get_net`](#7-get_net) | No | All pins on a net, optionally grouped by component category |
| 8 | [`find_nearby_components`](#8-find_nearby_components) | No | R-tree spatial radius search around a reference component |
| 9 | [`list_power_landmarks`](#9-list_power_landmarks) | No | Heuristic discovery of inductors, shunts, jumpers, and power rails |
| 10 | [`viewer_focus`](#10-viewer_focus) | Browser UI sync | Pan/zoom, flip side, highlight net, or toggle visibility live |

---

## 1. `health`

Verifies that the E.I.S.L.E.R. backend is running and reports whether a PCB project is currently loaded.

### Arguments Schema
```json
{
  "type": "object",
  "properties": {},
  "additionalProperties": false
}
```

### Example Call & Response
```json
// Request arguments
{}

// Example response payload
{
  "status": "ok",
  "name": "eisler",
  "version": "0.1.0",
  "loaded": true,
  "board_name": "eisler-atlas-m1",
  "source_path": "./examples/eisler-atlas-m1.brd",
  "web_ui_url": "http://127.0.0.1:4173",
  "mcp_url": "http://127.0.0.1:4173/mcp"
}
```

---

## 2. `load_project`

Loads any user-supplied `.brd` file, `.zip` boardview archive (extracted strictly in memory), or local project directory into the live read-only E.I.S.L.E.R. session and notifies connected Web UI clients to refresh.

### Arguments Schema
```json
{
  "type": "object",
  "properties": {
    "path": {
      "type": "string",
      "description": "Local filesystem path to a .brd file, .zip archive, or project directory."
    }
  },
  "required": ["path"],
  "additionalProperties": false
}
```

### Example Call & Response
```json
// Request arguments
{
  "path": "./examples/eisler-atlas-m1.brd"
}

// Example response payload
{
  "loaded": true,
  "summary": {
    "board_name": "eisler-atlas-m1",
    "source_path": "./examples/eisler-atlas-m1.brd",
    "format_version": "V17.2 (0x00140400)",
    "width_mm": 170.0,
    "height_mm": 170.0,
    "component_count": 86,
    "pad_count": 642,
    "net_count": 94
  }
}
```

---

## 3. `get_board_summary`

Returns the complete `BoardSummary` for the currently loaded board, including physical dimensions, dynamically discovered copper stackup, entity counts, discovered companion files, and byte-coverage statistics.

### Arguments Schema
```json
{
  "type": "object",
  "properties": {},
  "additionalProperties": false
}
```

### Example Response
```json
{
  "board_name": "eisler-atlas-m1",
  "source_path": "./examples/eisler-atlas-m1.brd",
  "format_version": "V17.2 (0x00140400)",
  "width_mm": 170.0,
  "height_mm": 170.0,
  "bbox": { "min_x": 0.0, "min_y": 0.0, "max_x": 170.0, "max_y": 170.0 },
  "layers": [
    { "index": 0, "name": "TOP", "is_top": true, "is_bottom": false, "is_plane": false },
    { "index": 1, "name": "GND1", "is_top": false, "is_bottom": false, "is_plane": true },
    { "index": 2, "name": "IN1", "is_top": false, "is_bottom": false, "is_plane": false },
    { "index": 3, "name": "PWR", "is_top": false, "is_bottom": false, "is_plane": true },
    { "index": 4, "name": "GND2", "is_top": false, "is_bottom": false, "is_plane": true },
    { "index": 5, "name": "BOTTOM", "is_top": false, "is_bottom": true, "is_plane": false }
  ],
  "component_count": 86,
  "top_component_count": 68,
  "bottom_component_count": 18,
  "pad_count": 642,
  "total_pad_records": 642,
  "net_count": 94,
  "connected_net_count": 91,
  "via_count": 124,
  "track_count": 158,
  "track_segment_count": 412,
  "pour_count": 8,
  "outline_segment_count": 4,
  "discovered_files": ["eisler-atlas-m1.brd"],
  "bytes_parsed": 184320,
  "file_size_bytes": 184320
}
```

---

## 4. `search_components`

Ranked fuzzy search across reference designator (`refdes`), `part_value`, `footprint`, and `device_name`.

### Arguments Schema
```json
{
  "type": "object",
  "properties": {
    "query": {
      "type": "string",
      "description": "Search query matching RefDes, part value, footprint, or device name (empty string lists top components)."
    },
    "side": {
      "type": "string",
      "enum": ["TOP", "BOTTOM"],
      "description": "Optional mounting side filter."
    },
    "limit": {
      "type": "integer",
      "minimum": 1,
      "maximum": 500,
      "default": 25,
      "description": "Maximum number of component hits to return (clamped to 1..500)."
    }
  },
  "required": ["query"],
  "additionalProperties": false
}
```

### Example Call & Response
```json
// Request arguments
{
  "query": "TPS51225",
  "side": "TOP",
  "limit": 10
}

// Example response payload
[
  {
    "refdes": "PU1",
    "part_value": "TPS51225C",
    "footprint": "QFN-20",
    "side": "TOP",
    "x_mm": 34.0,
    "y_mm": 128.0,
    "rotation_deg": 0.0,
    "pin_count": 20
  }
]
```

---

## 5. `get_component`

Returns the full `ComponentDetails` dossier for one component by RefDes (case-insensitive), including placement, rotation, bounding box, and complete pin-to-net connectivity table.

### Arguments Schema
```json
{
  "type": "object",
  "properties": {
    "refdes": {
      "type": "string",
      "description": "Exact component reference designator (case-insensitive, e.g. 'PU1', 'U1', 'C104')."
    }
  },
  "required": ["refdes"],
  "additionalProperties": false
}
```

### Example Call & Response
```json
// Request arguments
{
  "refdes": "PU1"
}

// Example response payload
{
  "refdes": "PU1",
  "part_value": "TPS51225C",
  "device_name": "TPS51225CRUKR_QFN20",
  "footprint": "QFN-20",
  "side": "TOP",
  "x_mm": 34.0,
  "y_mm": 128.0,
  "rotation_deg": 0.0,
  "bbox": { "min_x": 32.0, "min_y": 126.0, "max_x": 36.0, "max_y": 130.0 },
  "pins": [
    { "pin_number": "1", "net_name": "+3V3_ALW_EN", "x_mm": 32.4, "y_mm": 129.0, "is_through_hole": false },
    { "pin_number": "12", "net_name": "+19V_VIN", "x_mm": 35.6, "y_mm": 127.4, "is_through_hole": false },
    { "pin_number": "21", "net_name": "GND", "x_mm": 34.0, "y_mm": 128.0, "is_through_hole": false }
  ]
}
```

---

## 6. `search_nets`

Searches electrical nets by name substring or subsequence pattern, optionally filtering by minimum connected pad count.

### Arguments Schema
```json
{
  "type": "object",
  "properties": {
    "query": {
      "type": "string",
      "description": "Net name substring or pattern (case-insensitive; empty string returns highest-fanout nets)."
    },
    "min_pads": {
      "type": "integer",
      "minimum": 0,
      "default": 0,
      "description": "Minimum connected pad count required to include a net."
    },
    "limit": {
      "type": "integer",
      "minimum": 1,
      "maximum": 500,
      "default": 25,
      "description": "Maximum number of net summaries to return (clamped to 1..500)."
    }
  },
  "required": ["query"],
  "additionalProperties": false
}
```

### Example Call & Response
```json
// Request arguments
{
  "query": "3V3",
  "min_pads": 2,
  "limit": 10
}

// Example response payload
[
  { "name": "+3V3_ALW", "pad_count": 28, "via_count": 14, "track_count": 11, "pour_count": 1 },
  { "name": "+3V3_SW", "pad_count": 4, "via_count": 2, "track_count": 2, "pour_count": 0 }
]
```

---

## 7. `get_net`

Returns all component pins connected to an electrical net (case-insensitive). When `group_by_type` is `true`, pins are additionally organized into bench-diagnostic categories (`ICs / Controllers`, `Transistors / MOSFETs`, `Inductors / Ferrites`, `Jumpers / Fuses`, `Jumpers / 0-Ohm Links`, `Diodes / ESD`, `Connectors / Headers`, `Crystals / Oscillators`, `Resistors`, `Capacitors`, `Test Points / Mounting`, `Other`).

### Arguments Schema
```json
{
  "type": "object",
  "properties": {
    "net_name": {
      "type": "string",
      "description": "Exact net name (case-insensitive, e.g. '+3V3_ALW', 'GND', 'I2C1_SCL')."
    },
    "group_by_type": {
      "type": "boolean",
      "default": false,
      "description": "When true, includes a `grouped` array organizing connected pins by component category."
    }
  },
  "required": ["net_name"],
  "additionalProperties": false
}
```

### Example Call & Response
```json
// Request arguments
{
  "net_name": "+3V3_ALW",
  "group_by_type": true
}

// Example response payload
{
  "name": "+3V3_ALW",
  "pad_count": 28,
  "via_count": 14,
  "track_count": 11,
  "pour_count": 1,
  "pins": [
    { "component_refdes": "PL1", "part_value": "3.3uH", "pin_number": "2", "side": "TOP", "x_mm": 43.5, "y_mm": 128.0 },
    { "component_refdes": "U2", "part_value": "STM32G071RBT6", "pin_number": "13", "side": "TOP", "x_mm": 78.2, "y_mm": 118.4 }
  ],
  "grouped": [
    {
      "category": "ICs / Controllers",
      "pins": [
        { "component_refdes": "U2", "part_value": "STM32G071RBT6", "pin_number": "13", "side": "TOP", "x_mm": 78.2, "y_mm": 118.4 }
      ]
    },
    {
      "category": "Inductors / Ferrites",
      "pins": [
        { "component_refdes": "PL1", "part_value": "3.3uH", "pin_number": "2", "side": "TOP", "x_mm": 43.5, "y_mm": 128.0 }
      ]
    }
  ]
}
```

---

## 8. `find_nearby_components`

Performs an `O(log N)` R-tree spatial proximity search returning all components whose centers lie within `radius_mm` of a reference component, ordered by distance (`distance_mm`), on `TOP` and/or `BOTTOM`.

### Arguments Schema
```json
{
  "type": "object",
  "properties": {
    "refdes": {
      "type": "string",
      "description": "Origin component reference designator (case-insensitive)."
    },
    "radius_mm": {
      "type": "number",
      "exclusiveMinimum": 0,
      "description": "Search radius in millimeters from the origin component center."
    },
    "side": {
      "type": "string",
      "enum": ["TOP", "BOTTOM"],
      "description": "Optional mounting side filter. Omit to include components directly underneath on the opposite side."
    }
  },
  "required": ["refdes", "radius_mm"],
  "additionalProperties": false
}
```

### Example Call & Response
```json
// Request arguments
{
  "refdes": "PU1",
  "radius_mm": 12.0
}

// Example response payload
[
  {
    "refdes": "PC1",
    "part_value": "100nF 25V",
    "footprint": "C0402",
    "side": "BOTTOM",
    "x_mm": 34.2,
    "y_mm": 127.8,
    "rotation_deg": 90.0,
    "pin_count": 2,
    "distance_mm": 0.283
  },
  {
    "refdes": "PL1",
    "part_value": "3.3uH",
    "footprint": "IND_6540",
    "side": "TOP",
    "x_mm": 41.0,
    "y_mm": 128.0,
    "rotation_deg": 0.0,
    "pin_count": 2,
    "distance_mm": 7.0
  }
]
```

---

## 9. `list_power_landmarks`

Runs a generic, board-agnostic heuristic scan for power-distribution landmarks across any loaded PCB:

- **Inductors & Ferrites** (`PL*`, `L*`, `FL*`, `FB*`)
- **Current-Sense / Shunt Resistors** (`PR*`, `R*`, `RS*`, `CS*` with mΩ / shunt values)
- **Isolation Jumpers & 0Ω Links** (`JP*`, `PJ*`, `PJP*`, `SH*`, or `0R`/`0OHM` resistors)
- **High-Fanout Power & Ground Nets** (sorted by pad count)

### Arguments Schema
```json
{
  "type": "object",
  "properties": {},
  "additionalProperties": false
}
```

### Example Response
```json
{
  "inductors": [
    {
      "category": "Inductor / Ferrite",
      "refdes": "PL1",
      "part_value": "3.3uH",
      "footprint": "IND_6540",
      "side": "TOP",
      "x_mm": 41.0,
      "y_mm": 128.0,
      "connected_nets": ["+3V3_ALW", "+3V3_SW"]
    }
  ],
  "sense_resistors": [
    {
      "category": "Current-Sense Resistor",
      "refdes": "PR1",
      "part_value": "0.010R 1%",
      "footprint": "R2512",
      "side": "TOP",
      "x_mm": 22.0,
      "y_mm": 144.0,
      "connected_nets": ["+19V_DCIN", "+19V_VIN"]
    }
  ],
  "jumpers_and_zero_ohm": [
    {
      "category": "Jumper / 0-Ohm Link",
      "refdes": "JP1",
      "part_value": "0R",
      "footprint": "JP_2PAD",
      "side": "TOP",
      "x_mm": 48.0,
      "y_mm": 128.0,
      "connected_nets": ["+3V3_ALW", "+3V3_SYS"]
    }
  ],
  "high_fanout_power_nets": [
    { "name": "GND", "pad_count": 198, "via_count": 62, "track_count": 24, "pour_count": 3 },
    { "name": "+3V3_ALW", "pad_count": 28, "via_count": 14, "track_count": 11, "pour_count": 1 }
  ]
}
```

---

## 10. `viewer_focus`

Sends a live WebSocket synchronization command to every open local E.I.S.L.E.R. browser tab—panning/zooming to a component, flipping board side or entering Split View, highlighting an electrical net, and toggling layer/overlay visibility.

### Arguments Schema
```json
{
  "type": "object",
  "properties": {
    "refdes": {
      "type": "string",
      "description": "Optional component reference designator to select and center in the viewport."
    },
    "net_name": {
      "type": "string",
      "description": "Optional electrical net name to highlight across all visible layers."
    },
    "side": {
      "type": "string",
      "enum": ["TOP", "BOTTOM", "SPLIT"],
      "description": "Optional board viewing side (`TOP`, auto-mirrored `BOTTOM`, or side-by-side `SPLIT`)."
    },
    "visibility": {
      "type": "object",
      "description": "Optional visibility preset and/or individual layer/overlay enable-disable flags.",
      "properties": {
        "preset": {
          "type": "string",
          "enum": ["default", "probe", "copper_nets", "silkscreen", "power_landmarks", "outline_only"],
          "description": "Named visibility preset applied before any explicit boolean overrides."
        },
        "solo_net": { "type": "boolean", "description": "Dim all geometry not belonging to the active net." },
        "outline": { "type": "boolean", "description": "Show mechanical board outline." },
        "pads": { "type": "boolean", "description": "Show component SMD and through-hole pads." },
        "vias": { "type": "boolean", "description": "Show inter-layer vias." },
        "tracks": { "type": "boolean", "description": "Show routed copper tracks." },
        "pours": { "type": "boolean", "description": "Show copper pours and plane shapes." },
        "packages": { "type": "boolean", "description": "Show component body outlines." },
        "refdes": { "type": "boolean", "description": "Show piece numbers (reference designators)." },
        "values": { "type": "boolean", "description": "Show component part values." },
        "pin_numbers": { "type": "boolean", "description": "Show pin number labels inside pads." },
        "pin1_dot": { "type": "boolean", "description": "Show Pin-1 orientation markers." },
        "silkscreen": { "type": "boolean", "description": "Show silkscreen text annotations." },
        "copper_layers": {
          "type": "object",
          "additionalProperties": { "type": "boolean" },
          "description": "Optional per-layer enable/disable map keyed by layer index string (e.g. '0', '1') or layer name (e.g. 'TOP', 'GND1')."
        }
      },
      "additionalProperties": false
    }
  },
  "additionalProperties": false
}
```

### Example Visibility Preset Payloads

#### Bench Probe & Net Highlight (`probe` + `solo_net`)
```json
{
  "refdes": "PU1",
  "net_name": "+3V3_ALW",
  "side": "TOP",
  "visibility": {
    "preset": "probe",
    "solo_net": true,
    "pin_numbers": true,
    "pin1_dot": true
  }
}
```

#### Copper & Inner Layer Trace Inspection (`copper_nets`)
```json
{
  "net_name": "+19V_VIN",
  "side": "TOP",
  "visibility": {
    "preset": "copper_nets",
    "tracks": true,
    "pours": true,
    "silkscreen": false,
    "copper_layers": {
      "TOP": true,
      "PWR": true,
      "BOTTOM": false
    }
  }
}
```

#### Dual-Side Component Comparison (`SPLIT` View)
```json
{
  "refdes": "U3",
  "side": "SPLIT",
  "visibility": {
    "preset": "default",
    "packages": true,
    "refdes": true,
    "vias": true
  }
}
```

---

## Transport Configuration (HTTP vs. Stdio)

### Streamable HTTP (Default — Live Browser Sync)

Configured in `antigravity-plugin/mcp_config.json` while `eisler open` or `eisler serve` is running:

```json
{
  "mcpServers": {
    "eisler": {
      "url": "http://127.0.0.1:4173/mcp"
    }
  }
}
```

### Stdio Fallback (Headless CLI)

If you want Antigravity to launch `eisler` directly as a local child process over standard I/O without a persistent HTTP server (note: `viewer_focus` returns a no-op acknowledgment when no browser UI is attached):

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
