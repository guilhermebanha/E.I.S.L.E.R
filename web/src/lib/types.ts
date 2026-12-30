/**
 * Shared TypeScript contracts matching the Rust `eisler-core` data model,
 * query engine responses, spatial hit-test records, and WebSocket live-sync messages.
 *
 * All world coordinates are right-handed board millimeters (+X right, +Y up when viewing TOP).
 */

/** Physical mounting side of a component, pad, or silkscreen label. */
export type BoardSide = 'TOP' | 'BOTTOM';

/** 2D coordinate in board millimeters. */
export interface Point2D {
  x: number;
  y: number;
}

/** Axis-aligned 2D bounding box in board millimeters. */
export interface BBox {
  min_x: number;
  min_y: number;
  max_x: number;
  max_y: number;
}

/** Dynamically discovered copper layer in PCB stackup order (0 = TOP, N-1 = BOTTOM). */
export interface CopperLayer {
  index: number;
  name: string;
  is_top: boolean;
  is_bottom: boolean;
  is_plane: boolean;
}

/** Geometric silhouette of a placed component pad. */
export type PadShape = 'circle' | 'rect' | 'oval' | 'polygon';

/** A placed electrical pad belonging to a component pin. */
export interface Pad {
  id: number;
  pin_number: string;
  component_refdes: string;
  net_name: string | null;
  side: BoardSide;
  is_through_hole: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
  rotation_deg: number;
  shape: PadShape;
  drill_mm: number;
}

/** A placed electronic component instance on the PCB. */
export interface Component {
  id: number;
  refdes: string;
  part_value: string;
  device_name: string;
  footprint: string;
  side: BoardSide;
  x: number;
  y: number;
  rotation_deg: number;
  bbox: BBox;
  pad_indices: number[];
}

/** A plated inter-layer via on the PCB. */
export interface Via {
  id: number;
  net_name: string | null;
  x: number;
  y: number;
  outer_diameter: number;
  drill_diameter: number;
  start_layer: number;
  end_layer: number;
}

/** Straight copper line segment on a layer (world millimeters). */
export interface TrackSegment {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  width: number;
}

/** Circular copper arc segment on a layer (angles in standard CCW radians from +X). */
export interface TrackArc {
  cx: number;
  cy: number;
  radius: number;
  start_angle_rad: number;
  end_angle_rad: number;
  ccw: boolean;
  width: number;
}

/** Routed copper trace chain on a specific stackup layer. */
export interface CopperTrack {
  layer_index: number;
  net_name: string | null;
  segments: TrackSegment[];
  arcs: TrackArc[];
}

/** Filled copper pour / plane shape boundary on a specific stackup layer. */
export interface CopperPour {
  layer_index: number;
  net_name: string | null;
  outline_segments: TrackSegment[];
  outline_arcs: TrackArc[];
  bbox: BBox;
}

/** Primitive segment along the mechanical PCB board outline. */
export type OutlineSegment =
  | {
      kind: 'line';
      x1: number;
      y1: number;
      x2: number;
      y2: number;
    }
  | {
      kind: 'arc';
      cx: number;
      cy: number;
      radius: number;
      start_angle_rad: number;
      end_angle_rad: number;
      ccw: boolean;
    };

/** Silkscreen or assembly text annotation decoded from the board. */
export interface SilkText {
  text: string;
  side: BoardSide;
  x: number;
  y: number;
  height_mm: number;
  rotation_deg: number;
}

/** High-level board metadata summary returned by `/api/board` and `/api/summary`. */
export interface BoardSummary {
  board_name: string;
  source_path: string;
  format_version: string;
  width_mm: number;
  height_mm: number;
  bbox: BBox;
  layers: CopperLayer[];
  component_count: number;
  top_component_count: number;
  bottom_component_count: number;
  pad_count: number;
  total_pad_records: number;
  net_count: number;
  connected_net_count: number;
  via_count: number;
  track_count: number;
  track_segment_count: number;
  pour_count: number;
  outline_segment_count: number;
  discovered_files: string[];
  bytes_parsed: number;
  file_size_bytes: number;
}

/** Full geometry payload served by `GET /api/board` for Canvas2D rendering. */
export interface RenderPayload {
  summary: BoardSummary;
  outline: OutlineSegment[];
  components: Component[];
  pads: Pad[];
  vias: Via[];
  tracks: CopperTrack[];
  pours: CopperPour[];
  texts: SilkText[];
}

/** Compact component match from `/api/search/components` or `/api/nearby`. */
export interface ComponentHit {
  refdes: string;
  part_value: string;
  footprint: string;
  side: BoardSide;
  x_mm: number;
  y_mm: number;
  rotation_deg: number;
  pin_count: number;
  distance_mm?: number;
}

/** Pin row inside `ComponentDetails` returned by `/api/component/{refdes}`. */
export interface ComponentPinRow {
  pin_number: string;
  net_name: string | null;
  x_mm: number;
  y_mm: number;
  is_through_hole: boolean;
}

/** Complete component inspection dossier returned by `/api/component/{refdes}`. */
export interface ComponentDetails {
  refdes: string;
  part_value: string;
  device_name: string;
  footprint: string;
  side: BoardSide;
  x_mm: number;
  y_mm: number;
  rotation_deg: number;
  bbox: BBox;
  pins: ComponentPinRow[];
}

/** Compact net hit returned by `/api/search/nets` and power landmark rails. */
export interface NetSummary {
  name: string;
  pad_count: number;
  via_count: number;
  track_count: number;
  pour_count: number;
}

/** Single pin endpoint belonging to an electrical net. */
export interface NetPinEndpoint {
  component_refdes: string;
  part_value: string;
  pin_number: string;
  side: BoardSide;
  x_mm: number;
  y_mm: number;
}

/** Categorized group of net endpoints (e.g., ICs, Transistors, Inductors, Capacitors). */
export interface NetMemberGroup {
  category: string;
  pins: NetPinEndpoint[];
}

/** Full net report returned by `/api/net/{net_name}?group_by_type=true`. */
export interface NetDetails {
  name: string;
  pad_count: number;
  via_count: number;
  track_count: number;
  pour_count: number;
  pins: NetPinEndpoint[];
  grouped?: NetMemberGroup[];
}

/** Heuristic power-distribution landmark (inductor, sense resistor, jumper / 0-ohm link). */
export interface PowerLandmark {
  category: string;
  refdes: string;
  part_value: string;
  footprint: string;
  side: BoardSide;
  x_mm: number;
  y_mm: number;
  connected_nets: string[];
}

/** Complete heuristic power landmark report returned by `/api/power-landmarks`. */
export interface PowerLandmarksReport {
  inductors: PowerLandmark[];
  sense_resistors: PowerLandmark[];
  jumpers_and_zero_ohm: PowerLandmark[];
  high_fanout_power_nets: NetSummary[];
}

/** Spatial hit-test result matching `eisler_core::spatial::HitTarget`. */
export type HitTarget =
  | {
      kind: 'pad';
      pad_index: number;
      component_refdes: string;
      pin_number: string;
      net_name: string | null;
      distance_mm: number;
    }
  | {
      kind: 'via';
      via_index: number;
      net_name: string | null;
      distance_mm: number;
    }
  | {
      kind: 'component';
      component_index: number;
      refdes: string;
      part_value: string;
      distance_mm: number;
    };

/** Viewport side display mode. */
export type ViewMode = 'TOP' | 'BOT' | 'SPLIT';

/** Active interactive viewport tool. */
export type ToolMode = 'SELECT' | 'MEASURE';

/** Active right-hand inspector panel tab. */
export type InspectorTab = 'component' | 'net' | 'power';

/** Live WebSocket connection status indicator state. */
export type ConnectionStatus = 'connected' | 'connecting' | 'disconnected';

/** Snapped endpoint for the pad-to-pad distance measurement tool. */
export interface MeasureAnchor {
  x: number;
  y: number;
  label?: string;
  snapped: boolean;
}

/** Active two-point bench distance measurement in board millimeters. */
export interface MeasureState {
  start: MeasureAnchor | null;
  end: MeasureAnchor | null;
  liveCursor: MeasureAnchor | null;
}

/** Instantaneous hover readout emitted by the Canvas2D viewport for the status bar. */
export interface HoverInfo {
  worldX: number;
  worldY: number;
  side: BoardSide;
  target: HitTarget | null;
}

/** Optional visibility override dictionary pushed by MCP `viewer_focus` commands. */
export interface VisibilityOverride {
  preset?: string;
  solo_net?: boolean;
  outline?: boolean;
  components?: boolean;
  pads?: boolean;
  vias?: boolean;
  tracks?: boolean;
  pours?: boolean;
  silkscreen?: boolean;
  refdes?: boolean;
  part_values?: boolean;
  pin_numbers?: boolean;
  pin1_dot?: boolean;
  /** Optional map of copper layer index or layer name -> enabled boolean. */
  layers?: Record<string, boolean>;
  /** Optional array of explicitly enabled copper layer indices or names. */
  enabled_layers?: Array<number | string>;
}

/** Live MCP `viewer_focus` command received over `/ws`. */
export interface ViewerFocusPayload {
  refdes?: string | null;
  net_name?: string | null;
  side?: string | null;
  zoom?: number | null;
  visibility?: VisibilityOverride | null;
}

/** Normalized WebSocket events emitted by the local E.I.S.L.E.R. server. */
export type WsEvent =
  | { kind: 'board_loaded'; board_name?: string }
  | { kind: 'viewer_focus'; payload: ViewerFocusPayload };

/** Response returned by `GET /api/health`. */
export interface HealthResponse {
  status: string;
  version?: string;
  board_loaded?: boolean;
  board_name?: string | null;
}
