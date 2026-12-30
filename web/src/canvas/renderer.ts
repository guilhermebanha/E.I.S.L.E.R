/**
 * High-Performance 60fps HiDPI Canvas2D PCB Rendering Engine (`BoardRenderer`)
 *
 * Responsibilities:
 * - Decouples high-frequency pan/zoom/hover/animation frames from Svelte DOM reactivity.
 * - Renders right-handed world millimeters (+X right, +Y up) into HiDPI screen pixels
 *   with exact cursor-anchored zooming and 1:1 mouse-locked panning.
 * - Supports TOP, BOTTOM (physically X-mirrored by default to match flipping a real
 *   motherboard on the bench), and synchronized SPLIT (TOP left | Mirrored BOTTOM right)
 *   views with a live opposite-side ghost probe crosshair.
 * - Implements Level-of-Detail (LOD) typography (RefDes, Part Values, Pin Numbers, Silkscreen)
 *   so 2,500+ component / 13,500+ pad motherboards remain crisp and fluid.
 * - Provides client-side spatial grid hit-testing, Prim's MST ratsnest airwires for
 *   highlighted nets, Solo Net (`H`) 12% dimming, and pad/via-snapped Measure (`M`) overlays.
 */

import type {
  BBox,
  BoardSide,
  Component,
  CopperPour,
  CopperTrack,
  HitTarget,
  HoverInfo,
  MeasureAnchor,
  MeasureState,
  Pad,
  RenderPayload,
  ToolMode,
  Via,
  ViewMode,
} from '../lib/types';
import type { CopperLayerVisibility, VisibilityState } from './visibility';

/** Viewport rectangle for one rendered pane (full canvas in TOP/BOT, half canvas in SPLIT). */
interface PaneRect {
  x: number;
  y: number;
  w: number;
  h: number;
  side: BoardSide;
  mirrorX: boolean;
}

/** Pre-indexed copper track with cached bounding box for fast viewport frustum culling. */
interface IndexedTrack {
  track: CopperTrack;
  bbox: BBox;
  netUpper: string | null;
}

/** Pre-indexed copper pour with pre-chained polygon loops for crisp even-odd fills. */
interface IndexedPour {
  pour: CopperPour;
  netUpper: string | null;
  /** Polylines chained from `outline_segments` for filled polygon rendering. */
  loops: Array<Array<{ x: number; y: number }>>;
}

/** One edge of a Minimum Spanning Tree ratsnest airwire linking two pads on the active net. */
interface AirwireEdge {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

/** Callback surface connecting Canvas2D user gestures back to the Svelte workbench shell. */
export interface RendererCallbacks {
  onHover?: (info: HoverInfo | null) => void;
  onSelectTarget?: (target: HitTarget | null, side: BoardSide) => void;
  onMeasureChange?: (measure: MeasureState) => void;
  onZoomChange?: (zoomPercent: number) => void;
}

/** Smooth camera easing animation state (used by Search, Inspector jumps, and MCP focus). */
interface CameraTween {
  startTime: number;
  durationMs: number;
  fromX: number;
  fromY: number;
  fromScale: number;
  toX: number;
  toY: number;
  toScale: number;
}

/** Opacity multiplier applied to non-matching geometry when Solo Net (`H`) mode is active. */
const SOLO_DIM = 0.12;

/** Grid cell size in millimeters for fast O(1)-average client-side spatial picking. */
const SPATIAL_CELL_MM = 2.5;

/** Burnished copper/amber highlight palette matching our matte carbon bench design system. */
const COLOR_ACCENT = '#D9822B';
const COLOR_NET_HI = '#F2A541';
const COLOR_NET_HI_RIM = '#FFD394';
const COLOR_SELECT_RIM = '#F2A541';
const COLOR_HOVER_RIM = '#E5E9EF';
const COLOR_DRILL_BG = '#0D1012';
const COLOR_CANVAS_BG = '#0D1012';
const COLOR_BOARD_SUBSTRATE = '#11161A';
const COLOR_GRID_MINOR = '#151A1F';
const COLOR_GRID_MAJOR = '#1C232A';
const COLOR_MEASURE = '#E8A44F';

/** Computes an axis-aligned bounding box for a `CopperTrack` once at board load time. */
function computeTrackBBox(track: CopperTrack): BBox {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;

  for (const seg of track.segments) {
    const pad = seg.width * 0.5;
    if (seg.x1 - pad < minX) minX = seg.x1 - pad;
    if (seg.x2 - pad < minX) minX = seg.x2 - pad;
    if (seg.x1 + pad > maxX) maxX = seg.x1 + pad;
    if (seg.x2 + pad > maxX) maxX = seg.x2 + pad;
    if (seg.y1 - pad < minY) minY = seg.y1 - pad;
    if (seg.y2 - pad < minY) minY = seg.y2 - pad;
    if (seg.y1 + pad > maxY) maxY = seg.y1 + pad;
    if (seg.y2 + pad > maxY) maxY = seg.y2 + pad;
  }

  for (const arc of track.arcs) {
    const r = arc.radius + arc.width * 0.5;
    if (arc.cx - r < minX) minX = arc.cx - r;
    if (arc.cx + r > maxX) maxX = arc.cx + r;
    if (arc.cy - r < minY) minY = arc.cy - r;
    if (arc.cy + r > maxY) maxY = arc.cy + r;
  }

  if (!Number.isFinite(minX)) {
    return { min_x: 0, min_y: 0, max_x: 0, max_y: 0 };
  }
  return { min_x: minX, min_y: minY, max_x: maxX, max_y: maxY };
}

/**
 * Chains `outline_segments` of a copper pour into ordered polylines so Canvas2D can fill
 * closed polygons accurately via `evenodd` winding (preserving thermal cutouts/voids).
 */
function chainPourLoops(pour: CopperPour): Array<Array<{ x: number; y: number }>> {
  const segs = pour.outline_segments;
  if (segs.length < 3) return [];

  const loops: Array<Array<{ x: number; y: number }>> = [];
  const EPS2 = 0.04 * 0.04; // 0.04mm endpoint continuity tolerance

  let current: Array<{ x: number; y: number }> = [
    { x: segs[0].x1, y: segs[0].y1 },
    { x: segs[0].x2, y: segs[0].y2 },
  ];

  for (let i = 1; i < segs.length; i += 1) {
    const seg = segs[i];
    const last = current[current.length - 1];
    const dx1 = seg.x1 - last.x;
    const dy1 = seg.y1 - last.y;
    const dx2 = seg.x2 - last.x;
    const dy2 = seg.y2 - last.y;

    if (dx1 * dx1 + dy1 * dy1 <= EPS2) {
      current.push({ x: seg.x2, y: seg.y2 });
    } else if (dx2 * dx2 + dy2 * dy2 <= EPS2) {
      current.push({ x: seg.x1, y: seg.y1 });
    } else {
      if (current.length >= 3) {
        loops.push(current);
      }
      current = [
        { x: seg.x1, y: seg.y1 },
        { x: seg.x2, y: seg.y2 },
      ];
    }
  }

  if (current.length >= 3) {
    loops.push(current);
  }
  return loops;
}

/** Checks whether two 2D axis-aligned bounding boxes intersect. */
function bboxIntersects(a: BBox, b: BBox): boolean {
  return a.max_x >= b.min_x && a.min_x <= b.max_x && a.max_y >= b.min_y && a.min_y <= b.max_y;
}

/** Converts `#RRGGBB` + opacity into an `rgba(...)` CSS string (cached for hot render loops). */
const rgbaCache = new Map<string, string>();
function hexAlpha(hex: string, alpha: number): string {
  const clamped = Math.max(0, Math.min(1, Math.round(alpha * 100) / 100));
  const key = `${hex}:${clamped}`;
  const cached = rgbaCache.get(key);
  if (cached) return cached;

  const clean = hex.startsWith('#') ? hex.slice(1) : hex;
  const r = parseInt(clean.slice(0, 2), 16) || 200;
  const g = parseInt(clean.slice(2, 4), 16) || 140;
  const b = parseInt(clean.slice(4, 6), 16) || 70;
  const val = `rgba(${r}, ${g}, ${b}, ${clamped})`;
  if (rgbaCache.size > 2048) {
    rgbaCache.clear();
  }
  rgbaCache.set(key, val);
  return val;
}

/** Formats a millimeter measurement cleanly with fixed decimals for drafting callouts. */
function fmtMm(v: number, digits = 3): string {
  return v.toFixed(digits);
}

/**
 * Self-contained Canvas2D PCB bench viewport controller.
 * Mounts onto a `<canvas>` element, registers pointer/wheel/resize listeners,
 * and redraws smoothly on demand via `requestAnimationFrame`.
 */
export class BoardRenderer {
  private readonly canvas: HTMLCanvasElement;
  private readonly ctx: CanvasRenderingContext2D;
  private readonly callbacks: RendererCallbacks;

  private board: RenderPayload | null = null;
  private visibility: VisibilityState | null = null;

  // Viewport geometry (CSS pixels) & HiDPI scale factor
  private cssWidth = 800;
  private cssHeight = 600;
  private dpr = 1;

  // World-space camera state: `(camX, camY)` = world mm at pane center; `scale` = CSS px per mm
  private camX = 0;
  private camY = 0;
  private scale = 8;
  private fitScale = 8;
  private tween: CameraTween | null = null;

  // View & tool controls
  private viewMode: ViewMode = 'TOP';
  private manualMirror = false;
  private toolMode: ToolMode = 'SELECT';

  // Selection, net highlighting, and hover state
  private selectedRefdesUpper: string | null = null;
  private selectedPadIndex: number | null = null;
  private hoveredPadIndexFromTable: number | null = null;
  private selectedNetUpper: string | null = null;
  private hoverInfo: HoverInfo | null = null;
  private measure: MeasureState = { start: null, end: null, liveCursor: null };

  // Pre-indexed board structures rebuilt on `setBoard`
  private tracksByLayer = new Map<number, IndexedTrack[]>();
  private poursByLayer = new Map<number, IndexedPour[]>();
  private padsByNet = new Map<string, number[]>();
  private compByRefdes = new Map<string, Component>();
  private pin1PadByCompId = new Map<number, Pad>();
  private outlineLoops: Array<Array<{ x: number; y: number }>> = [];
  private activeAirwires: AirwireEdge[] = [];

  // Uniform 2D spatial hash grids for <0.1ms hover picking & measure snapping
  private padGrid = new Map<string, number[]>();
  private viaGrid = new Map<string, number[]>();
  private compGrid = new Map<string, number[]>();

  // Pointer drag state
  private isDragging = false;
  private dragMoved = false;
  private dragStartX = 0;
  private dragStartY = 0;
  private dragLastX = 0;
  private dragLastY = 0;
  private dragPaneSignX = 1;

  // On-demand animation frame scheduling
  private rafId: number | null = null;
  private dirty = true;
  private resizeObserver: ResizeObserver;

  constructor(canvas: HTMLCanvasElement, callbacks: RendererCallbacks = {}) {
    this.canvas = canvas;
    const context = canvas.getContext('2d', { alpha: false });
    if (!context) {
      throw new Error('Could not acquire 2D canvas context for E.I.S.L.E.R. viewport.');
    }
    this.ctx = context;
    this.callbacks = callbacks;

    this.resizeObserver = new ResizeObserver(() => this.handleResize());
    this.resizeObserver.observe(canvas);
    this.handleResize();

    this.bindEvents();
    this.requestRender();
  }

  /** Releases observers, event listeners, and pending RAF callbacks on component unmount. */
  public dispose(): void {
    this.resizeObserver.disconnect();
    this.unbindEvents();
    if (this.rafId !== null) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
  }

  /** Loads a new board geometry payload, builds spatial indices, and fits the board in view. */
  public setBoard(board: RenderPayload | null): void {
    this.board = board;
    this.selectedRefdesUpper = null;
    this.selectedPadIndex = null;
    this.selectedNetUpper = null;
    this.hoveredPadIndexFromTable = null;
    this.hoverInfo = null;
    this.activeAirwires = [];
    this.measure = { start: null, end: null, liveCursor: null };
    this.callbacks.onMeasureChange?.(this.measure);
    this.callbacks.onHover?.(null);

    this.rebuildIndices();
    if (board) {
      this.fitBoard(false);
    }
    this.requestRender();
  }

  /** Updates layer/feature visibility flags, colors, opacities, and Solo Net flag. */
  public setVisibility(visibility: VisibilityState): void {
    this.visibility = visibility;
    this.requestRender();
  }

  /** Switches viewport mode between `TOP`, `BOT` (auto X-mirrored), and `SPLIT`. */
  public setViewMode(mode: ViewMode): void {
    if (this.viewMode === mode) return;
    this.viewMode = mode;
    if (this.board) {
      // Gently refit scale when entering/leaving split mode so the board stays well framed.
      this.fitBoard(false);
    }
    this.requestRender();
  }

  /** Sets the user horizontal mirror override (inverts default orientation for any view). */
  public setManualMirror(mirror: boolean): void {
    if (this.manualMirror === mirror) return;
    this.manualMirror = mirror;
    this.requestRender();
  }

  /** Switches between `SELECT` and `MEASURE` pointer tools. */
  public setToolMode(tool: ToolMode): void {
    if (this.toolMode === tool) return;
    this.toolMode = tool;
    if (tool === 'SELECT') {
      this.measure = { start: null, end: null, liveCursor: null };
      this.callbacks.onMeasureChange?.(this.measure);
    }
    this.canvas.style.cursor = tool === 'MEASURE' ? 'crosshair' : 'grab';
    this.requestRender();
  }

  /** Clears any active measurement anchors while staying in Measure mode. */
  public clearMeasurement(): void {
    this.measure = { start: null, end: null, liveCursor: null };
    this.callbacks.onMeasureChange?.(this.measure);
    this.requestRender();
  }

  /** Updates highlighted component, pad, and electrical net from external UI or MCP state. */
  public setSelection(
    refdes: string | null,
    netName: string | null,
    padIndex: number | null = null,
  ): void {
    this.selectedRefdesUpper = refdes ? refdes.trim().toUpperCase() : null;
    this.selectedPadIndex = padIndex;
    const nextNet = netName ? netName.trim().toUpperCase() : null;
    if (nextNet !== this.selectedNetUpper) {
      this.selectedNetUpper = nextNet;
      this.recomputeAirwires();
    }
    this.requestRender();
  }

  /** Temporarily highlights a specific pin pad when hovering a row in the Inspector pinout table. */
  public setTableHoveredPad(refdes: string | null, pinNumber: string | null): void {
    if (!refdes || !pinNumber || !this.board) {
      if (this.hoveredPadIndexFromTable !== null) {
        this.hoveredPadIndexFromTable = null;
        this.requestRender();
      }
      return;
    }
    const comp = this.compByRefdes.get(refdes.toUpperCase());
    if (!comp) return;
    const found = comp.pad_indices.find((pi) => this.board!.pads[pi]?.pin_number === pinNumber);
    this.hoveredPadIndexFromTable = found ?? null;
    this.requestRender();
  }

  /** Fits the entire board cleanly inside the active viewport (optionally animated). */
  public fitBoard(animate = true): void {
    if (!this.board) return;
    const bbox = this.board.summary.bbox;
    const bw = Math.max(1, bbox.max_x - bbox.min_x);
    const bh = Math.max(1, bbox.max_y - bbox.min_y);
    const panes = this.getPanes();
    const pane = panes[0];
    const padPx = 44;
    const availW = Math.max(80, pane.w - padPx * 2);
    const availH = Math.max(80, pane.h - padPx * 2);
    const nextScale = Math.max(0.25, Math.min(availW / bw, availH / bh));
    const cx = (bbox.min_x + bbox.max_x) * 0.5;
    const cy = (bbox.min_y + bbox.max_y) * 0.5;

    this.fitScale = nextScale;
    this.moveCamera(cx, cy, nextScale, animate);
  }

  /** Smoothly centers and zooms the camera onto a component by RefDes. */
  public focusComponent(refdes: string, animate = true): Component | null {
    const comp = this.compByRefdes.get(refdes.trim().toUpperCase());
    if (!comp) return null;

    const cx = (comp.bbox.min_x + comp.bbox.max_x) * 0.5;
    const cy = (comp.bbox.min_y + comp.bbox.max_y) * 0.5;
    const cw = Math.max(1.5, comp.bbox.max_x - comp.bbox.min_x);
    const ch = Math.max(1.5, comp.bbox.max_y - comp.bbox.min_y);
    const pane = this.getPanes()[0];

    // Frame the component comfortably with ~5x surrounding bench context.
    const desiredW = Math.max(cw * 6.5, 14);
    const desiredH = Math.max(ch * 6.5, 14);
    const targetScale = Math.max(
      this.fitScale * 2.5,
      Math.min(180, Math.min(pane.w / desiredW, pane.h / desiredH)),
    );

    this.moveCamera(cx, cy, targetScale, animate);
    return comp;
  }

  /** Smoothly centers the camera on a specific `(x, y)` world mm coordinate. */
  public focusPoint(x: number, y: number, targetScale?: number, animate = true): void {
    const nextScale = targetScale
      ? Math.max(0.25, Math.min(400, targetScale))
      : Math.max(this.scale, this.fitScale * 4, 24);
    this.moveCamera(x, y, nextScale, animate);
  }

  /** Returns the current zoom ratio as a percentage relative to fit-to-board (`100%`). */
  public getZoomPercent(): number {
    if (this.fitScale <= 0) return 100;
    return Math.round((this.scale / this.fitScale) * 100);
  }

  // ---------------------------------------------------------------------------
  // Private Indexing & Airwire Computation
  // ---------------------------------------------------------------------------

  private rebuildIndices(): void {
    this.tracksByLayer.clear();
    this.poursByLayer.clear();
    this.padsByNet.clear();
    this.compByRefdes.clear();
    this.pin1PadByCompId.clear();
    this.padGrid.clear();
    this.viaGrid.clear();
    this.compGrid.clear();
    this.outlineLoops = [];

    const board = this.board;
    if (!board) return;

    // 1. Index components by uppercase RefDes and locate Pin-1 pad for each package.
    for (let ci = 0; ci < board.components.length; ci += 1) {
      const comp = board.components[ci];
      this.compByRefdes.set(comp.refdes.toUpperCase(), comp);
      this.insertBBoxIntoGrid(this.compGrid, comp.bbox, ci);

      if (comp.pad_indices.length > 0) {
        let pin1: Pad | undefined;
        for (const pi of comp.pad_indices) {
          const p = board.pads[pi];
          if (!p) continue;
          const pn = p.pin_number.trim().toUpperCase();
          if (pn === '1' || pn === 'A1' || pn === 'P1') {
            pin1 = p;
            break;
          }
        }
        this.pin1PadByCompId.set(comp.id, pin1 ?? board.pads[comp.pad_indices[0]]);
      }
    }

    // 2. Index pads into spatial grid and net map.
    for (let pi = 0; pi < board.pads.length; pi += 1) {
      const pad = board.pads[pi];
      const hw = Math.max(0.25, pad.width * 0.5);
      const hh = Math.max(0.25, pad.height * 0.5);
      this.insertBBoxIntoGrid(
        this.padGrid,
        { min_x: pad.x - hw, min_y: pad.y - hh, max_x: pad.x + hw, max_y: pad.y + hh },
        pi,
      );
      if (pad.net_name) {
        const key = pad.net_name.toUpperCase();
        let list = this.padsByNet.get(key);
        if (!list) {
          list = [];
          this.padsByNet.set(key, list);
        }
        list.push(pi);
      }
    }

    // 3. Index vias into spatial grid.
    for (let vi = 0; vi < board.vias.length; vi += 1) {
      const via = board.vias[vi];
      const r = Math.max(0.25, via.outer_diameter * 0.5);
      this.insertBBoxIntoGrid(
        this.viaGrid,
        { min_x: via.x - r, min_y: via.y - r, max_x: via.x + r, max_y: via.y + r },
        vi,
      );
    }

    // 4. Bucket copper tracks by stackup layer with precomputed bounding boxes.
    for (const track of board.tracks) {
      if (track.segments.length === 0 && track.arcs.length === 0) continue;
      const entry: IndexedTrack = {
        track,
        bbox: computeTrackBBox(track),
        netUpper: track.net_name ? track.net_name.toUpperCase() : null,
      };
      let bucket = this.tracksByLayer.get(track.layer_index);
      if (!bucket) {
        bucket = [];
        this.tracksByLayer.set(track.layer_index, bucket);
      }
      bucket.push(entry);
    }

    // 5. Bucket copper pours by stackup layer with pre-chained polygon loops.
    for (const pour of board.pours) {
      const entry: IndexedPour = {
        pour,
        netUpper: pour.net_name ? pour.net_name.toUpperCase() : null,
        loops: chainPourLoops(pour),
      };
      let bucket = this.poursByLayer.get(pour.layer_index);
      if (!bucket) {
        bucket = [];
        this.poursByLayer.set(pour.layer_index, bucket);
      }
      bucket.push(entry);
    }

    // 6. Attempt to chain straight outline line segments into a clean board substrate silhouette.
    const lineSegs = board.outline.filter(
      (s): s is Extract<typeof s, { kind: 'line' }> => s.kind === 'line',
    );
    if (lineSegs.length >= 3 && lineSegs.length === board.outline.length) {
      const dummyPour: CopperPour = {
        layer_index: 0,
        net_name: null,
        outline_segments: lineSegs.map((l) => ({
          x1: l.x1,
          y1: l.y1,
          x2: l.x2,
          y2: l.y2,
          width: 0,
        })),
        outline_arcs: [],
        bbox: board.summary.bbox,
      };
      this.outlineLoops = chainPourLoops(dummyPour);
    }
  }

  private insertBBoxIntoGrid(grid: Map<string, number[]>, bbox: BBox, index: number): void {
    const gx0 = Math.floor(bbox.min_x / SPATIAL_CELL_MM);
    const gx1 = Math.floor(bbox.max_x / SPATIAL_CELL_MM);
    const gy0 = Math.floor(bbox.min_y / SPATIAL_CELL_MM);
    const gy1 = Math.floor(bbox.max_y / SPATIAL_CELL_MM);

    // Guard against degenerate giant bounding boxes saturating the grid.
    if (gx1 - gx0 > 60 || gy1 - gy0 > 60) return;

    for (let gx = gx0; gx <= gx1; gx += 1) {
      for (let gy = gy0; gy <= gy1; gy += 1) {
        const key = `${gx},${gy}`;
        let cell = grid.get(key);
        if (!cell) {
          cell = [];
          grid.set(key, cell);
        }
        cell.push(index);
      }
    }
  }

  /**
   * Computes a Minimum Spanning Tree (Prim's algorithm) connecting pads on `selectedNetUpper`
   * so the bench technician gets crisp ratsnest airwire callouts across the board.
   * Skips global spiderweb generation for massive ground planes (> 240 pads) to preserve clarity.
   */
  private recomputeAirwires(): void {
    this.activeAirwires = [];

    if (!this.board || !this.selectedNetUpper) return;
    const padIndices = this.padsByNet.get(this.selectedNetUpper);
    if (!padIndices || padIndices.length < 2 || padIndices.length > 240) return;

    const pts = padIndices.map((pi) => {
      const p = this.board!.pads[pi];
      return { x: p.x, y: p.y };
    });

    const n = pts.length;
    const inTree = new Uint8Array(n);
    const minDist = new Float64Array(n).fill(Infinity);
    const parent = new Int32Array(n).fill(-1);

    inTree[0] = 1;
    for (let i = 1; i < n; i += 1) {
      const dx = pts[i].x - pts[0].x;
      const dy = pts[i].y - pts[0].y;
      minDist[i] = dx * dx + dy * dy;
      parent[i] = 0;
    }

    for (let step = 1; step < n; step += 1) {
      let bestIdx = -1;
      let bestD = Infinity;
      for (let i = 0; i < n; i += 1) {
        if (!inTree[i] && minDist[i] < bestD) {
          bestD = minDist[i];
          bestIdx = i;
        }
      }
      if (bestIdx === -1) break;
      inTree[bestIdx] = 1;
      const pIdx = parent[bestIdx];
      if (pIdx >= 0) {
        this.activeAirwires.push({
          x1: pts[pIdx].x,
          y1: pts[pIdx].y,
          x2: pts[bestIdx].x,
          y2: pts[bestIdx].y,
        });
      }

      for (let i = 0; i < n; i += 1) {
        if (!inTree[i]) {
          const dx = pts[i].x - pts[bestIdx].x;
          const dy = pts[i].y - pts[bestIdx].y;
          const d2 = dx * dx + dy * dy;
          if (d2 < minDist[i]) {
            minDist[i] = d2;
            parent[i] = bestIdx;
          }
        }
      }
    }
  }

  // ---------------------------------------------------------------------------
  // Coordinate Transforms & Pane Geometry
  // ---------------------------------------------------------------------------

  private getPanes(): PaneRect[] {
    if (this.viewMode === 'SPLIT') {
      const leftW = Math.floor(this.cssWidth / 2);
      const rightW = this.cssWidth - leftW;
      return [
        {
          x: 0,
          y: 0,
          w: leftW,
          h: this.cssHeight,
          side: 'TOP',
          mirrorX: this.manualMirror,
        },
        {
          x: leftW,
          y: 0,
          w: rightW,
          h: this.cssHeight,
          side: 'BOTTOM',
          mirrorX: !this.manualMirror,
        },
      ];
    }

    const side: BoardSide = this.viewMode === 'BOT' ? 'BOTTOM' : 'TOP';
    const mirrorX = side === 'BOTTOM' ? !this.manualMirror : this.manualMirror;
    return [
      {
        x: 0,
        y: 0,
        w: this.cssWidth,
        h: this.cssHeight,
        side,
        mirrorX,
      },
    ];
  }

  private paneAtScreen(sx: number, sy: number): PaneRect {
    const panes = this.getPanes();
    for (const pane of panes) {
      if (sx >= pane.x && sx <= pane.x + pane.w && sy >= pane.y && sy <= pane.y + pane.h) {
        return pane;
      }
    }
    return panes[0];
  }

  private worldToScreenX(wx: number, pane: PaneRect): number {
    const signX = pane.mirrorX ? -1 : 1;
    return pane.x + pane.w * 0.5 + (wx - this.camX) * signX * this.scale;
  }

  private worldToScreenY(wy: number, pane: PaneRect): number {
    return pane.y + pane.h * 0.5 - (wy - this.camY) * this.scale;
  }

  private screenToWorld(sx: number, sy: number, pane: PaneRect): { x: number; y: number } {
    const signX = pane.mirrorX ? -1 : 1;
    return {
      x: this.camX + ((sx - (pane.x + pane.w * 0.5)) / this.scale) * signX,
      y: this.camY - (sy - (pane.y + pane.h * 0.5)) / this.scale,
    };
  }

  /** Computes the visible world-space bounding box of a pane for fast viewport culling. */
  private visibleWorldBBox(pane: PaneRect): BBox {
    const p1 = this.screenToWorld(pane.x, pane.y, pane);
    const p2 = this.screenToWorld(pane.x + pane.w, pane.y + pane.h, pane);
    return {
      min_x: Math.min(p1.x, p2.x),
      max_x: Math.max(p1.x, p2.x),
      min_y: Math.min(p1.y, p2.y),
      max_y: Math.max(p1.y, p2.y),
    };
  }

  private moveCamera(toX: number, toY: number, toScale: number, animate: boolean): void {
    if (!animate) {
      this.tween = null;
      this.camX = toX;
      this.camY = toY;
      this.scale = toScale;
      this.callbacks.onZoomChange?.(this.getZoomPercent());
      this.requestRender();
      return;
    }

    this.tween = {
      startTime: performance.now(),
      durationMs: 220,
      fromX: this.camX,
      fromY: this.camY,
      fromScale: this.scale,
      toX,
      toY,
      toScale,
    };
    this.requestRender();
  }

  // ---------------------------------------------------------------------------
  // Spatial Picking & Measure Snapping
  // ---------------------------------------------------------------------------

  private pickAtWorld(wx: number, wy: number, side: BoardSide): HitTarget | null {
    const board = this.board;
    if (!board) return null;

    // Tolerance scales naturally with zoom: ~10px in screen space, clamped to [0.18mm, 2.5mm].
    const tolMm = Math.max(0.18, Math.min(2.5, 10 / this.scale));
    const gx0 = Math.floor((wx - tolMm) / SPATIAL_CELL_MM);
    const gx1 = Math.floor((wx + tolMm) / SPATIAL_CELL_MM);
    const gy0 = Math.floor((wy - tolMm) / SPATIAL_CELL_MM);
    const gy1 = Math.floor((wy + tolMm) / SPATIAL_CELL_MM);

    // 1. Pad-first priority (matches real bench probing).
    if (!this.visibility || this.visibility.features.pads.enabled) {
      let bestPadIdx = -1;
      let bestDist = Infinity;
      const seenPads = new Set<number>();

      for (let gx = gx0; gx <= gx1; gx += 1) {
        for (let gy = gy0; gy <= gy1; gy += 1) {
          const cell = this.padGrid.get(`${gx},${gy}`);
          if (!cell) continue;
          for (const pi of cell) {
            if (seenPads.has(pi)) continue;
            seenPads.add(pi);
            const p = board.pads[pi];
            if (!p.is_through_hole && p.side !== side) continue;
            const hw = Math.max(0.15, p.width * 0.5) + tolMm * 0.25;
            const hh = Math.max(0.15, p.height * 0.5) + tolMm * 0.25;
            const dx = wx - p.x;
            const dy = wy - p.y;
            const inside = Math.abs(dx) <= hw && Math.abs(dy) <= hh;
            const dist = Math.hypot(dx, dy);
            if ((inside || dist <= tolMm) && dist < bestDist) {
              bestDist = dist;
              bestPadIdx = pi;
            }
          }
        }
      }

      if (bestPadIdx >= 0) {
        const p = board.pads[bestPadIdx];
        return {
          kind: 'pad',
          pad_index: bestPadIdx,
          component_refdes: p.component_refdes,
          pin_number: p.pin_number,
          net_name: p.net_name,
          distance_mm: bestDist,
        };
      }
    }

    // 2. Via hit priority.
    if (!this.visibility || this.visibility.features.vias.enabled) {
      let bestViaIdx = -1;
      let bestDist = Infinity;
      const seenVias = new Set<number>();

      for (let gx = gx0; gx <= gx1; gx += 1) {
        for (let gy = gy0; gy <= gy1; gy += 1) {
          const cell = this.viaGrid.get(`${gx},${gy}`);
          if (!cell) continue;
          for (const vi of cell) {
            if (seenVias.has(vi)) continue;
            seenVias.add(vi);
            const v = board.vias[vi];
            const dist = Math.hypot(wx - v.x, wy - v.y);
            const radius = Math.max(0.15, v.outer_diameter * 0.5) + tolMm * 0.5;
            if (dist <= radius && dist < bestDist) {
              bestDist = dist;
              bestViaIdx = vi;
            }
          }
        }
      }

      if (bestViaIdx >= 0) {
        const v = board.vias[bestViaIdx];
        return {
          kind: 'via',
          via_index: bestViaIdx,
          net_name: v.net_name,
          distance_mm: bestDist,
        };
      }
    }

    // 3. Component body fallback: choose smallest enclosing area so passives near connectors stay clickable.
    let bestCompIdx = -1;
    let bestArea = Infinity;
    let bestDist = Infinity;
    const seenComps = new Set<number>();

    for (let gx = gx0; gx <= gx1; gx += 1) {
      for (let gy = gy0; gy <= gy1; gy += 1) {
        const cell = this.compGrid.get(`${gx},${gy}`);
        if (!cell) continue;
        for (const ci of cell) {
          if (seenComps.has(ci)) continue;
          seenComps.add(ci);
          const c = board.components[ci];
          if (c.side !== side) continue;
          if (
            wx >= c.bbox.min_x - tolMm * 0.3 &&
            wx <= c.bbox.max_x + tolMm * 0.3 &&
            wy >= c.bbox.min_y - tolMm * 0.3 &&
            wy <= c.bbox.max_y + tolMm * 0.3
          ) {
            const area = Math.max(0.1, c.bbox.max_x - c.bbox.min_x) * Math.max(0.1, c.bbox.max_y - c.bbox.min_y);
            if (area < bestArea) {
              bestArea = area;
              bestCompIdx = ci;
              const cx = (c.bbox.min_x + c.bbox.max_x) * 0.5;
              const cy = (c.bbox.min_y + c.bbox.max_y) * 0.5;
              bestDist = Math.hypot(wx - cx, wy - cy);
            }
          }
        }
      }
    }

    if (bestCompIdx >= 0) {
      const c = board.components[bestCompIdx];
      return {
        kind: 'component',
        component_index: bestCompIdx,
        refdes: c.refdes,
        part_value: c.part_value,
        distance_mm: bestDist,
      };
    }

    return null;
  }

  /**
   * Computes a precision snap point for the Measure (`M`) tool, snapping cleanly to the
   * nearest pad or via center within 14 screen pixels.
   */
  private snapMeasurePoint(wx: number, wy: number, side: BoardSide): MeasureAnchor {
    const board = this.board;
    if (!board) {
      return { x: wx, y: wy, snapped: false };
    }

    const snapMm = Math.max(0.25, Math.min(3.5, 14 / this.scale));
    const gx0 = Math.floor((wx - snapMm) / SPATIAL_CELL_MM);
    const gx1 = Math.floor((wx + snapMm) / SPATIAL_CELL_MM);
    const gy0 = Math.floor((wy - snapMm) / SPATIAL_CELL_MM);
    const gy1 = Math.floor((wy + snapMm) / SPATIAL_CELL_MM);

    let best: MeasureAnchor | null = null;
    let bestDist = snapMm;

    // Snap to visible pad centers first.
    for (let gx = gx0; gx <= gx1; gx += 1) {
      for (let gy = gy0; gy <= gy1; gy += 1) {
        const cell = this.padGrid.get(`${gx},${gy}`);
        if (!cell) continue;
        for (const pi of cell) {
          const p = board.pads[pi];
          if (!p.is_through_hole && p.side !== side) continue;
          const d = Math.hypot(wx - p.x, wy - p.y);
          if (d < bestDist) {
            bestDist = d;
            best = {
              x: p.x,
              y: p.y,
              label: `${p.component_refdes}.${p.pin_number}`,
              snapped: true,
            };
          }
        }
      }
    }

    // Snap to via centers if closer.
    for (let gx = gx0; gx <= gx1; gx += 1) {
      for (let gy = gy0; gy <= gy1; gy += 1) {
        const cell = this.viaGrid.get(`${gx},${gy}`);
        if (!cell) continue;
        for (const vi of cell) {
          const v = board.vias[vi];
          const d = Math.hypot(wx - v.x, wy - v.y);
          if (d < bestDist) {
            bestDist = d;
            best = {
              x: v.x,
              y: v.y,
              label: v.net_name ? `Via (${v.net_name})` : 'Via',
              snapped: true,
            };
          }
        }
      }
    }

    return best ?? { x: wx, y: wy, snapped: false };
  }

  // ---------------------------------------------------------------------------
  // Pointer, Wheel & Resize Event Handlers
  // ---------------------------------------------------------------------------

  private handleResize(): void {
    const rect = this.canvas.getBoundingClientRect();
    this.cssWidth = Math.max(1, Math.floor(rect.width));
    this.cssHeight = Math.max(1, Math.floor(rect.height));
    this.dpr = Math.min(window.devicePixelRatio || 1, 2.5);
    this.canvas.width = Math.round(this.cssWidth * this.dpr);
    this.canvas.height = Math.round(this.cssHeight * this.dpr);
    this.requestRender();
  }

  private readonly onPointerDown = (e: PointerEvent): void => {
    if (!this.board) return;
    if (e.button !== 0 && e.button !== 1 && e.button !== 2) return;

    this.tween = null; // User interaction immediately cancels any camera animation.
    const rect = this.canvas.getBoundingClientRect();
    const sx = e.clientX - rect.left;
    const sy = e.clientY - rect.top;
    const pane = this.paneAtScreen(sx, sy);

    this.isDragging = true;
    this.dragMoved = false;
    this.dragStartX = sx;
    this.dragStartY = sy;
    this.dragLastX = sx;
    this.dragLastY = sy;
    this.dragPaneSignX = pane.mirrorX ? -1 : 1;

    this.canvas.setPointerCapture(e.pointerId);
    if (this.toolMode === 'SELECT' || e.button !== 0) {
      this.canvas.style.cursor = 'grabbing';
    }
  };

  private readonly onPointerMove = (e: PointerEvent): void => {
    if (!this.board) return;
    const rect = this.canvas.getBoundingClientRect();
    const sx = e.clientX - rect.left;
    const sy = e.clientY - rect.top;
    const pane = this.paneAtScreen(sx, sy);

    if (this.isDragging) {
      const dx = sx - this.dragLastX;
      const dy = sy - this.dragLastY;
      this.dragLastX = sx;
      this.dragLastY = sy;

      if (!this.dragMoved && Math.hypot(sx - this.dragStartX, sy - this.dragStartY) > 3.5) {
        this.dragMoved = true;
      }

      if (this.dragMoved) {
        this.camX -= (dx / this.scale) * this.dragPaneSignX;
        this.camY += dy / this.scale;
        this.requestRender();
        return;
      }
    }

    const world = this.screenToWorld(sx, sy, pane);
    const target = this.pickAtWorld(world.x, world.y, pane.side);
    this.hoverInfo = {
      worldX: world.x,
      worldY: world.y,
      side: pane.side,
      target,
    };
    this.callbacks.onHover?.(this.hoverInfo);

    if (this.toolMode === 'MEASURE') {
      const snapped = this.snapMeasurePoint(world.x, world.y, pane.side);
      this.measure = {
        ...this.measure,
        liveCursor: snapped,
      };
      this.callbacks.onMeasureChange?.(this.measure);
    }

    this.requestRender();
  };

  private readonly onPointerUp = (e: PointerEvent): void => {
    if (!this.board) return;
    const wasDragging = this.isDragging;
    const wasMoved = this.dragMoved;
    this.isDragging = false;
    this.dragMoved = false;

    if (this.canvas.hasPointerCapture(e.pointerId)) {
      this.canvas.releasePointerCapture(e.pointerId);
    }
    this.canvas.style.cursor = this.toolMode === 'MEASURE' ? 'crosshair' : 'grab';

    if (!wasDragging || wasMoved || e.button !== 0) return;

    const rect = this.canvas.getBoundingClientRect();
    const sx = e.clientX - rect.left;
    const sy = e.clientY - rect.top;
    const pane = this.paneAtScreen(sx, sy);
    const world = this.screenToWorld(sx, sy, pane);

    if (this.toolMode === 'MEASURE') {
      const anchor = this.snapMeasurePoint(world.x, world.y, pane.side);
      if (!this.measure.start || this.measure.end) {
        this.measure = { start: anchor, end: null, liveCursor: anchor };
      } else {
        this.measure = { start: this.measure.start, end: anchor, liveCursor: anchor };
      }
      this.callbacks.onMeasureChange?.(this.measure);
      this.requestRender();
      return;
    }

    const hit = this.pickAtWorld(world.x, world.y, pane.side);
    this.callbacks.onSelectTarget?.(hit, pane.side);
  };

  private readonly onPointerLeave = (): void => {
    if (this.isDragging) return;
    this.hoverInfo = null;
    this.callbacks.onHover?.(null);
    if (this.toolMode === 'MEASURE' && this.measure.liveCursor) {
      this.measure = { ...this.measure, liveCursor: null };
      this.callbacks.onMeasureChange?.(this.measure);
    }
    this.requestRender();
  };

  private readonly onWheel = (e: WheelEvent): void => {
    if (!this.board) return;
    e.preventDefault();
    this.tween = null;

    const rect = this.canvas.getBoundingClientRect();
    const sx = e.clientX - rect.left;
    const sy = e.clientY - rect.top;
    const pane = this.paneAtScreen(sx, sy);
    const signX = pane.mirrorX ? -1 : 1;

    const before = this.screenToWorld(sx, sy, pane);
    // Smooth exponential wheel zoom factor normalized across mouse wheel & trackpad deltas.
    const delta = Math.max(-140, Math.min(140, e.deltaY));
    const factor = Math.pow(1.0018, -delta);
    const minScale = Math.max(0.15, this.fitScale * 0.2);
    const maxScale = Math.max(400, this.fitScale * 180);
    const nextScale = Math.max(minScale, Math.min(maxScale, this.scale * factor));

    this.scale = nextScale;
    this.camX = before.x - ((sx - (pane.x + pane.w * 0.5)) / nextScale) * signX;
    this.camY = before.y + (sy - (pane.y + pane.h * 0.5)) / nextScale;

    this.callbacks.onZoomChange?.(this.getZoomPercent());
    this.requestRender();
  };

  private readonly onDoubleClick = (): void => {
    if (!this.board || this.toolMode === 'MEASURE') return;
    this.fitBoard(true);
  };

  private readonly onContextMenu = (e: MouseEvent): void => {
    // Suppress browser context menu so right-drag pan and clean bench interaction work naturally.
    e.preventDefault();
  };

  private bindEvents(): void {
    this.canvas.style.cursor = 'grab';
    this.canvas.addEventListener('pointerdown', this.onPointerDown);
    this.canvas.addEventListener('pointermove', this.onPointerMove);
    this.canvas.addEventListener('pointerup', this.onPointerUp);
    this.canvas.addEventListener('pointerleave', this.onPointerLeave);
    this.canvas.addEventListener('wheel', this.onWheel, { passive: false });
    this.canvas.addEventListener('dblclick', this.onDoubleClick);
    this.canvas.addEventListener('contextmenu', this.onContextMenu);
  }

  private unbindEvents(): void {
    this.canvas.removeEventListener('pointerdown', this.onPointerDown);
    this.canvas.removeEventListener('pointermove', this.onPointerMove);
    this.canvas.removeEventListener('pointerup', this.onPointerUp);
    this.canvas.removeEventListener('pointerleave', this.onPointerLeave);
    this.canvas.removeEventListener('wheel', this.onWheel);
    this.canvas.removeEventListener('dblclick', this.onDoubleClick);
    this.canvas.removeEventListener('contextmenu', this.onContextMenu);
  }

  // ---------------------------------------------------------------------------
  // On-Demand Render Loop
  // ---------------------------------------------------------------------------

  private requestRender(): void {
    this.dirty = true;
    if (this.rafId === null) {
      this.rafId = requestAnimationFrame(this.frame);
    }
  }

  private readonly frame = (now: number): void => {
    this.rafId = null;

    if (this.tween) {
      const t = Math.min(1, (now - this.tween.startTime) / this.tween.durationMs);
      // Cubic ease-out for crisp CAD camera glide
      const eased = 1 - Math.pow(1 - t, 3);
      this.camX = this.tween.fromX + (this.tween.toX - this.tween.fromX) * eased;
      this.camY = this.tween.fromY + (this.tween.toY - this.tween.fromY) * eased;
      this.scale = this.tween.fromScale + (this.tween.toScale - this.tween.fromScale) * eased;
      this.callbacks.onZoomChange?.(this.getZoomPercent());
      this.dirty = true;
      if (t >= 1) {
        this.tween = null;
      }
    }

    if (this.dirty) {
      this.dirty = false;
      this.render();
    }

    if (this.tween) {
      this.rafId = requestAnimationFrame(this.frame);
    }
  };

  // ---------------------------------------------------------------------------
  // Core Canvas2D Rendering Pipeline
  // ---------------------------------------------------------------------------

  private render(): void {
    const ctx = this.ctx;
    ctx.save();
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);

    // Matte drafting backdrop
    ctx.fillStyle = COLOR_CANVAS_BG;
    ctx.fillRect(0, 0, this.cssWidth, this.cssHeight);

    if (!this.board || !this.visibility) {
      this.drawEmptyGrid(ctx);
      ctx.restore();
      return;
    }

    const panes = this.getPanes();
    for (const pane of panes) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(pane.x, pane.y, pane.w, pane.h);
      ctx.clip();
      this.renderPane(ctx, pane, panes.length > 1);
      ctx.restore();
    }

    // Crisp hairline divider between left TOP and right BOTTOM panes in SPLIT view
    if (panes.length === 2) {
      const splitX = panes[1].x + 0.5;
      ctx.strokeStyle = '#262E37';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(splitX, 0);
      ctx.lineTo(splitX, this.cssHeight);
      ctx.stroke();
    }

    // Dynamic physical millimeter scale ruler in bottom-left corner
    this.drawScaleBar(ctx);

    ctx.restore();
  }

  private drawEmptyGrid(ctx: CanvasRenderingContext2D): void {
    const step = 32;
    ctx.strokeStyle = COLOR_GRID_MINOR;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let x = 0.5; x < this.cssWidth; x += step) {
      ctx.moveTo(x, 0);
      ctx.lineTo(x, this.cssHeight);
    }
    for (let y = 0.5; y < this.cssHeight; y += step) {
      ctx.moveTo(0, y);
      ctx.lineTo(this.cssWidth, y);
    }
    ctx.stroke();
  }

  private renderPane(ctx: CanvasRenderingContext2D, pane: PaneRect, isSplit: boolean): void {
    const board = this.board!;
    const vis = this.visibility!;
    const viewBBox = this.visibleWorldBBox(pane);
    const soloActive = vis.soloNet && this.selectedNetUpper !== null;

    // 1. Subtle world-millimeter drafting grid
    this.drawWorldGrid(ctx, pane, viewBBox);

    // 2. Subtle board substrate fill inside mechanical outline
    if (this.outlineLoops.length > 0) {
      ctx.fillStyle = COLOR_BOARD_SUBSTRATE;
      ctx.beginPath();
      for (const loop of this.outlineLoops) {
        if (loop.length < 3) continue;
        ctx.moveTo(this.worldToScreenX(loop[0].x, pane), this.worldToScreenY(loop[0].y, pane));
        for (let i = 1; i < loop.length; i += 1) {
          ctx.lineTo(this.worldToScreenX(loop[i].x, pane), this.worldToScreenY(loop[i].y, pane));
        }
        ctx.closePath();
      }
      ctx.fill('evenodd');
    }

    // Order enabled copper layers so the viewed outer side draws last (visually on top).
    const orderedLayers = this.orderedEnabledCopperLayers(vis.copperLayers, pane.side);

    // 3. Copper Pours (semi-transparent fills + crisp outlines)
    if (vis.features.pours.enabled && orderedLayers.length > 0) {
      this.drawCopperPours(ctx, pane, viewBBox, orderedLayers, vis.features.pours.opacity, soloActive);
    }

    // 4. Copper Tracks (regular traces first, then active net traces highlighted on top)
    if (vis.features.tracks.enabled && orderedLayers.length > 0) {
      this.drawCopperTracks(ctx, pane, viewBBox, orderedLayers, vis.features.tracks.opacity, soloActive);
    }

    // 5. Mechanical Board Outline
    if (vis.features.outline.enabled && board.outline.length > 0) {
      this.drawBoardOutline(ctx, pane, vis.features.outline.color, vis.features.outline.opacity);
    }

    // 6. Vias (annular copper ring + dark drill hole)
    if (vis.features.vias.enabled && board.vias.length > 0) {
      this.drawVias(ctx, pane, viewBBox, vis.features.vias.color, vis.features.vias.opacity, soloActive);
    }

    // 7. Component Package Outlines + Pin-1 Marker Dot
    if (vis.features.components.enabled || vis.features.pin1Dot.enabled) {
      this.drawComponents(ctx, pane, viewBBox, vis, soloActive);
    }

    // 8. Placed Pads (SMD on active side + all through-hole pads)
    if (vis.features.pads.enabled && board.pads.length > 0) {
      this.drawPads(ctx, pane, viewBBox, vis, soloActive);
    }

    // 9. Active Net Ratsnest Airwire Callouts (Minimum Spanning Tree)
    if (this.selectedNetUpper && this.activeAirwires.length > 0) {
      this.drawAirwires(ctx, pane);
    }

    // 10. LOD Silkscreen Text, RefDes Labels, Part Values & Pin Numbers (always upright & readable)
    this.drawLabels(ctx, pane, viewBBox, vis, soloActive);

    // 11. Measure Tool Overlay (dimension line, ΔX/ΔY ticks, snap reticle)
    if (this.toolMode === 'MEASURE') {
      this.drawMeasureOverlay(ctx, pane);
    }

    // 12. Opposite-Side Ghost Crosshair in SPLIT View
    if (isSplit && this.hoverInfo && this.hoverInfo.side !== pane.side) {
      this.drawGhostCrosshair(ctx, pane, this.hoverInfo.worldX, this.hoverInfo.worldY);
    }

    // 13. Crisp Corner Side Badge in SPLIT mode (or mirrored reminder)
    if (isSplit) {
      this.drawPaneBadge(ctx, pane);
    }
  }

  private orderedEnabledCopperLayers(
    layers: CopperLayerVisibility[],
    activeSide: BoardSide,
  ): CopperLayerVisibility[] {
    const enabled = layers.filter((l) => l.enabled);
    // Draw far side first, inner layers next, active viewed side last.
    return enabled.sort((a, b) => {
      const rank = (l: CopperLayerVisibility) => {
        if (activeSide === 'TOP') {
          if (l.isTop) return 2;
          if (l.isBottom) return 0;
          return 1;
        }
        if (l.isBottom) return 2;
        if (l.isTop) return 0;
        return 1;
      };
      return rank(a) - rank(b) || a.index - b.index;
    });
  }

  private drawWorldGrid(ctx: CanvasRenderingContext2D, pane: PaneRect, viewBBox: BBox): void {
    // Choose an adaptive metric step (0.5, 1, 2, 5, 10, 20, 50 mm) targeting ~40–90 px spacing.
    const steps = [0.5, 1, 2, 5, 10, 20, 50, 100];
    let stepMm = 10;
    for (const s of steps) {
      if (s * this.scale >= 36) {
        stepMm = s;
        break;
      }
    }

    const startX = Math.floor(viewBBox.min_x / stepMm) * stepMm;
    const endX = Math.ceil(viewBBox.max_x / stepMm) * stepMm;
    const startY = Math.floor(viewBBox.min_y / stepMm) * stepMm;
    const endY = Math.ceil(viewBBox.max_y / stepMm) * stepMm;

    // Guard against extreme zoom-out drawing thousands of lines.
    if ((endX - startX) / stepMm > 140 || (endY - startY) / stepMm > 140) return;

    const majorEvery = 5;
    ctx.lineWidth = 1;

    ctx.strokeStyle = COLOR_GRID_MINOR;
    ctx.beginPath();
    for (let x = startX; x <= endX; x += stepMm) {
      const idx = Math.round(x / stepMm);
      if (idx % majorEvery === 0) continue;
      const sx = Math.round(this.worldToScreenX(x, pane)) + 0.5;
      ctx.moveTo(sx, pane.y);
      ctx.lineTo(sx, pane.y + pane.h);
    }
    for (let y = startY; y <= endY; y += stepMm) {
      const idx = Math.round(y / stepMm);
      if (idx % majorEvery === 0) continue;
      const sy = Math.round(this.worldToScreenY(y, pane)) + 0.5;
      ctx.moveTo(pane.x, sy);
      ctx.lineTo(pane.x + pane.w, sy);
    }
    ctx.stroke();

    ctx.strokeStyle = COLOR_GRID_MAJOR;
    ctx.beginPath();
    for (let x = startX; x <= endX; x += stepMm) {
      const idx = Math.round(x / stepMm);
      if (idx % majorEvery !== 0) continue;
      const sx = Math.round(this.worldToScreenX(x, pane)) + 0.5;
      ctx.moveTo(sx, pane.y);
      ctx.lineTo(sx, pane.y + pane.h);
    }
    for (let y = startY; y <= endY; y += stepMm) {
      const idx = Math.round(y / stepMm);
      if (idx % majorEvery !== 0) continue;
      const sy = Math.round(this.worldToScreenY(y, pane)) + 0.5;
      ctx.moveTo(pane.x, sy);
      ctx.lineTo(pane.x + pane.w, sy);
    }
    ctx.stroke();
  }

  /** Helper to append a world-space circular arc onto the current Canvas2D path with mirror accuracy. */
  private traceWorldArc(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    cx: number,
    cy: number,
    radius: number,
    startRad: number,
    endRad: number,
    ccw: boolean,
    moveToStart: boolean,
  ): void {
    const scx = this.worldToScreenX(cx, pane);
    const scy = this.worldToScreenY(cy, pane);
    const sr = radius * this.scale;
    if (sr < 0.25) return;

    const screenStart = pane.mirrorX ? Math.PI + startRad : -startRad;
    const screenEnd = pane.mirrorX ? Math.PI + endRad : -endRad;
    const anticlockwise = pane.mirrorX ? !ccw : ccw;

    if (moveToStart) {
      ctx.moveTo(scx + Math.cos(screenStart) * sr, scy + Math.sin(screenStart) * sr);
    }
    ctx.arc(scx, scy, sr, screenStart, screenEnd, anticlockwise);
  }

  private drawBoardOutline(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    color: string,
    opacity: number,
  ): void {
    const outline = this.board!.outline;
    ctx.strokeStyle = hexAlpha(color, opacity);
    ctx.lineWidth = 1.5;
    ctx.lineCap = 'round';
    ctx.beginPath();

    for (const seg of outline) {
      if (seg.kind === 'line') {
        ctx.moveTo(this.worldToScreenX(seg.x1, pane), this.worldToScreenY(seg.y1, pane));
        ctx.lineTo(this.worldToScreenX(seg.x2, pane), this.worldToScreenY(seg.y2, pane));
      } else {
        this.traceWorldArc(
          ctx,
          pane,
          seg.cx,
          seg.cy,
          seg.radius,
          seg.start_angle_rad,
          seg.end_angle_rad,
          seg.ccw,
          true,
        );
      }
    }
    ctx.stroke();
  }

  private drawCopperPours(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    viewBBox: BBox,
    layers: CopperLayerVisibility[],
    featureOpacity: number,
    soloActive: boolean,
  ): void {
    const hiNet = this.selectedNetUpper;

    for (const layer of layers) {
      const pours = this.poursByLayer.get(layer.index);
      if (!pours || pours.length === 0) continue;

      const baseAlpha = featureOpacity * layer.opacity;
      if (baseAlpha <= 0.01) continue;

      for (const item of pours) {
        if (!bboxIntersects(item.pour.bbox, viewBBox)) continue;
        const isHi = hiNet !== null && item.netUpper === hiNet;
        const alpha = isHi ? Math.min(0.45, Math.max(0.24, baseAlpha * 1.4)) : soloActive ? baseAlpha * SOLO_DIM : baseAlpha;
        const color = isHi ? COLOR_NET_HI : layer.color;

        if (item.loops.length > 0) {
          ctx.fillStyle = hexAlpha(color, alpha * 0.65);
          ctx.beginPath();
          for (const loop of item.loops) {
            ctx.moveTo(this.worldToScreenX(loop[0].x, pane), this.worldToScreenY(loop[0].y, pane));
            for (let i = 1; i < loop.length; i += 1) {
              ctx.lineTo(this.worldToScreenX(loop[i].x, pane), this.worldToScreenY(loop[i].y, pane));
            }
            ctx.closePath();
          }
          ctx.fill('evenodd');
        }

        // Crisp hairline pour perimeter
        ctx.strokeStyle = hexAlpha(color, Math.min(0.9, alpha * 1.5));
        ctx.lineWidth = isHi ? 1.4 : 0.9;
        ctx.beginPath();
        for (const seg of item.pour.outline_segments) {
          ctx.moveTo(this.worldToScreenX(seg.x1, pane), this.worldToScreenY(seg.y1, pane));
          ctx.lineTo(this.worldToScreenX(seg.x2, pane), this.worldToScreenY(seg.y2, pane));
        }
        for (const arc of item.pour.outline_arcs) {
          this.traceWorldArc(
            ctx,
            pane,
            arc.cx,
            arc.cy,
            arc.radius,
            arc.start_angle_rad,
            arc.end_angle_rad,
            arc.ccw,
            true,
          );
        }
        ctx.stroke();
      }
    }
  }

  private drawCopperTracks(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    viewBBox: BBox,
    layers: CopperLayerVisibility[],
    featureOpacity: number,
    soloActive: boolean,
  ): void {
    const hiNet = this.selectedNetUpper;
    const highlightedTracks: IndexedTrack[] = [];

    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';

    for (const layer of layers) {
      const tracks = this.tracksByLayer.get(layer.index);
      if (!tracks || tracks.length === 0) continue;

      const baseAlpha = featureOpacity * layer.opacity;
      if (baseAlpha <= 0.01) continue;
      const normalAlpha = soloActive ? baseAlpha * SOLO_DIM : baseAlpha;

      // Batch regular tracks by quantized screen stroke width for dramatic Canvas2D speedup.
      const widthBuckets = new Map<number, IndexedTrack[]>();

      for (const item of tracks) {
        if (!bboxIntersects(item.bbox, viewBBox)) continue;
        if (hiNet !== null && item.netUpper === hiNet) {
          highlightedTracks.push(item);
          continue;
        }
        const rawW = item.track.segments[0]?.width ?? item.track.arcs[0]?.width ?? 0.15;
        const pxW = Math.max(0.8, Math.round(rawW * this.scale * 2) / 2);
        let bucket = widthBuckets.get(pxW);
        if (!bucket) {
          bucket = [];
          widthBuckets.set(pxW, bucket);
        }
        bucket.push(item);
      }

      ctx.strokeStyle = hexAlpha(layer.color, normalAlpha);
      for (const [pxW, bucket] of widthBuckets) {
        ctx.lineWidth = pxW;
        ctx.beginPath();
        for (const item of bucket) {
          for (const seg of item.track.segments) {
            ctx.moveTo(this.worldToScreenX(seg.x1, pane), this.worldToScreenY(seg.y1, pane));
            ctx.lineTo(this.worldToScreenX(seg.x2, pane), this.worldToScreenY(seg.y2, pane));
          }
          for (const arc of item.track.arcs) {
            this.traceWorldArc(
              ctx,
              pane,
              arc.cx,
              arc.cy,
              arc.radius,
              arc.start_angle_rad,
              arc.end_angle_rad,
              arc.ccw,
              true,
            );
          }
        }
        ctx.stroke();
      }
    }

    // Draw highlighted net copper tracks cleanly on top in burnished gold-amber.
    if (highlightedTracks.length > 0) {
      ctx.strokeStyle = COLOR_NET_HI;
      for (const item of highlightedTracks) {
        const rawW = item.track.segments[0]?.width ?? item.track.arcs[0]?.width ?? 0.15;
        ctx.lineWidth = Math.max(2.0, rawW * this.scale * 1.15);
        ctx.beginPath();
        for (const seg of item.track.segments) {
          ctx.moveTo(this.worldToScreenX(seg.x1, pane), this.worldToScreenY(seg.y1, pane));
          ctx.lineTo(this.worldToScreenX(seg.x2, pane), this.worldToScreenY(seg.y2, pane));
        }
        for (const arc of item.track.arcs) {
          this.traceWorldArc(
            ctx,
            pane,
            arc.cx,
            arc.cy,
            arc.radius,
            arc.start_angle_rad,
            arc.end_angle_rad,
            arc.ccw,
            true,
          );
        }
        ctx.stroke();
      }
    }
  }

  private drawVias(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    viewBBox: BBox,
    color: string,
    opacity: number,
    soloActive: boolean,
  ): void {
    const vias = this.board!.vias;
    const hiNet = this.selectedNetUpper;
    const hoveredViaIdx = this.hoverInfo?.target?.kind === 'via' ? this.hoverInfo.target.via_index : -1;

    const normalFill = hexAlpha(color, soloActive ? opacity * SOLO_DIM : opacity);
    const highlightedVias: Via[] = [];

    // Batch regular vias for speed on dense multi-layer boards.
    ctx.fillStyle = normalFill;
    ctx.beginPath();
    for (let vi = 0; vi < vias.length; vi += 1) {
      const v = vias[vi];
      if (v.x < viewBBox.min_x - 1 || v.x > viewBBox.max_x + 1 || v.y < viewBBox.min_y - 1 || v.y > viewBBox.max_y + 1) {
        continue;
      }
      const isHi = hiNet !== null && v.net_name !== null && v.net_name.toUpperCase() === hiNet;
      if (isHi || vi === hoveredViaIdx) {
        highlightedVias.push(v);
        continue;
      }
      const r = Math.max(1.2, v.outer_diameter * 0.5 * this.scale);
      const sx = this.worldToScreenX(v.x, pane);
      const sy = this.worldToScreenY(v.y, pane);
      ctx.moveTo(sx + r, sy);
      ctx.arc(sx, sy, r, 0, Math.PI * 2);
    }
    ctx.fill();

    // Draw dark drill holes when vias are large enough on screen.
    if (this.scale >= 4.5) {
      ctx.fillStyle = COLOR_DRILL_BG;
      ctx.beginPath();
      for (let vi = 0; vi < vias.length; vi += 1) {
        const v = vias[vi];
        if (v.x < viewBBox.min_x - 1 || v.x > viewBBox.max_x + 1 || v.y < viewBBox.min_y - 1 || v.y > viewBBox.max_y + 1) {
          continue;
        }
        const dr = Math.max(0.6, v.drill_diameter * 0.5 * this.scale);
        if (dr < 0.7) continue;
        const sx = this.worldToScreenX(v.x, pane);
        const sy = this.worldToScreenY(v.y, pane);
        ctx.moveTo(sx + dr, sy);
        ctx.arc(sx, sy, dr, 0, Math.PI * 2);
      }
      ctx.fill();
    }

    // Draw highlighted / hovered vias cleanly on top.
    for (const v of highlightedVias) {
      const sx = this.worldToScreenX(v.x, pane);
      const sy = this.worldToScreenY(v.y, pane);
      const r = Math.max(2.6, v.outer_diameter * 0.5 * this.scale);
      const dr = Math.max(0.9, v.drill_diameter * 0.5 * this.scale);

      ctx.fillStyle = COLOR_NET_HI;
      ctx.beginPath();
      ctx.arc(sx, sy, r, 0, Math.PI * 2);
      ctx.fill();

      ctx.strokeStyle = COLOR_NET_HI_RIM;
      ctx.lineWidth = 1;
      ctx.stroke();

      if (dr < r - 0.6) {
        ctx.fillStyle = COLOR_DRILL_BG;
        ctx.beginPath();
        ctx.arc(sx, sy, dr, 0, Math.PI * 2);
        ctx.fill();
      }
    }
  }

  private drawComponents(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    viewBBox: BBox,
    vis: VisibilityState,
    soloActive: boolean,
  ): void {
    const components = this.board!.components;
    const drawBodies = vis.features.components.enabled;
    const drawPin1 = vis.features.pin1Dot.enabled;
    const bodyAlpha = soloActive
      ? vis.features.components.opacity * SOLO_DIM * 1.4
      : vis.features.components.opacity;
    const hoveredRef =
      this.hoverInfo?.target?.kind === 'component'
        ? this.hoverInfo.target.refdes.toUpperCase()
        : this.hoverInfo?.target?.kind === 'pad'
          ? this.hoverInfo.target.component_refdes.toUpperCase()
          : null;

    let selectedComp: Component | null = null;
    let hoveredComp: Component | null = null;

    if (drawBodies) {
      ctx.strokeStyle = hexAlpha(vis.features.components.color, bodyAlpha);
      ctx.fillStyle = hexAlpha('#182028', soloActive ? 0.08 : 0.32);
      ctx.lineWidth = 1;

      ctx.beginPath();
      for (const comp of components) {
        if (comp.side !== pane.side) continue;
        if (!bboxIntersects(comp.bbox, viewBBox)) continue;

        const refUp = comp.refdes.toUpperCase();
        if (refUp === this.selectedRefdesUpper) {
          selectedComp = comp;
          continue;
        }
        if (refUp === hoveredRef) {
          hoveredComp = comp;
        }

        const x1 = this.worldToScreenX(comp.bbox.min_x, pane);
        const x2 = this.worldToScreenX(comp.bbox.max_x, pane);
        const y1 = this.worldToScreenY(comp.bbox.max_y, pane);
        const y2 = this.worldToScreenY(comp.bbox.min_y, pane);
        const rx = Math.min(x1, x2);
        const ry = Math.min(y1, y2);
        const rw = Math.abs(x2 - x1);
        const rh = Math.abs(y2 - y1);
        if (rw < 1.2 && rh < 1.2) continue;

        ctx.rect(rx, ry, rw, rh);
      }
      ctx.fill();
      ctx.stroke();
    } else {
      // Even if package outlines are hidden, keep selected component discoverable.
      if (this.selectedRefdesUpper) {
        const sc = this.compByRefdes.get(this.selectedRefdesUpper);
        if (sc && sc.side === pane.side) selectedComp = sc;
      }
    }

    // Hovered package hairline outline
    if (hoveredComp && hoveredComp !== selectedComp) {
      this.drawComponentFrame(ctx, pane, hoveredComp, hexAlpha(COLOR_HOVER_RIM, 0.72), 1.25, false);
    }

    // Selected package crisp copper-amber frame with corner reticles
    if (selectedComp) {
      this.drawComponentFrame(ctx, pane, selectedComp, COLOR_ACCENT, 1.8, true);
    }

    // Pin-1 Marker Dot (rendered cleanly at Pin 1 when component is large enough on screen)
    if (drawPin1) {
      ctx.fillStyle = hexAlpha(
        vis.features.pin1Dot.color,
        soloActive ? vis.features.pin1Dot.opacity * 0.35 : vis.features.pin1Dot.opacity,
      );
      ctx.beginPath();
      for (const comp of components) {
        if (comp.side !== pane.side) continue;
        if (comp.pad_indices.length < 3) continue; // Only meaningful for multi-pin ICs/connectors/polarized parts
        if (!bboxIntersects(comp.bbox, viewBBox)) continue;
        const rw = (comp.bbox.max_x - comp.bbox.min_x) * this.scale;
        const rh = (comp.bbox.max_y - comp.bbox.min_y) * this.scale;
        if (Math.max(rw, rh) < 16) continue;

        const pin1 = this.pin1PadByCompId.get(comp.id);
        if (!pin1) continue;

        // Place dot slightly toward package corner / pin-1 edge so it never covers the pin number
        const cx = (comp.bbox.min_x + comp.bbox.max_x) * 0.5;
        const cy = (comp.bbox.min_y + comp.bbox.max_y) * 0.5;
        const dx = pin1.x - cx;
        const dy = pin1.y - cy;
        const len = Math.hypot(dx, dy) || 1;
        const offsetMm = Math.min(0.45, Math.max(0.15, Math.max(pin1.width, pin1.height) * 0.65));
        const dotX = this.worldToScreenX(pin1.x - (dx / len) * offsetMm, pane);
        const dotY = this.worldToScreenY(pin1.y - (dy / len) * offsetMm, pane);
        const r = Math.max(1.8, Math.min(3.5, this.scale * 0.14));
        ctx.moveTo(dotX + r, dotY);
        ctx.arc(dotX, dotY, r, 0, Math.PI * 2);
      }
      ctx.fill();
    }
  }

  private drawComponentFrame(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    comp: Component,
    strokeColor: string,
    lineWidth: number,
    withCorners: boolean,
  ): void {
    const x1 = this.worldToScreenX(comp.bbox.min_x, pane);
    const x2 = this.worldToScreenX(comp.bbox.max_x, pane);
    const y1 = this.worldToScreenY(comp.bbox.max_y, pane);
    const y2 = this.worldToScreenY(comp.bbox.min_y, pane);
    const rx = Math.min(x1, x2) - 1;
    const ry = Math.min(y1, y2) - 1;
    const rw = Math.max(6, Math.abs(x2 - x1) + 2);
    const rh = Math.max(6, Math.abs(y2 - y1) + 2);

    ctx.fillStyle = withCorners ? 'rgba(217, 130, 43, 0.10)' : 'rgba(229, 233, 239, 0.05)';
    ctx.fillRect(rx, ry, rw, rh);

    ctx.strokeStyle = strokeColor;
    ctx.lineWidth = lineWidth;
    ctx.strokeRect(rx, ry, rw, rh);

    if (withCorners) {
      const tick = Math.min(8, Math.max(4, Math.min(rw, rh) * 0.25));
      ctx.strokeStyle = COLOR_SELECT_RIM;
      ctx.lineWidth = 2;
      ctx.beginPath();
      // Top-left
      ctx.moveTo(rx - 3, ry + tick);
      ctx.lineTo(rx - 3, ry - 3);
      ctx.lineTo(rx + tick, ry - 3);
      // Top-right
      ctx.moveTo(rx + rw - tick, ry - 3);
      ctx.lineTo(rx + rw + 3, ry - 3);
      ctx.lineTo(rx + rw + 3, ry + tick);
      // Bottom-right
      ctx.moveTo(rx + rw + 3, ry + rh - tick);
      ctx.lineTo(rx + rw + 3, ry + rh + 3);
      ctx.lineTo(rx + rw - tick, ry + rh + 3);
      // Bottom-left
      ctx.moveTo(rx + tick, ry + rh + 3);
      ctx.lineTo(rx - 3, ry + rh + 3);
      ctx.lineTo(rx - 3, ry + rh - tick);
      ctx.stroke();
    }
  }

  private drawPads(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    viewBBox: BBox,
    vis: VisibilityState,
    soloActive: boolean,
  ): void {
    const pads = this.board!.pads;
    const hiNet = this.selectedNetUpper;
    const selRef = this.selectedRefdesUpper;
    const hoveredPadIdx =
      this.hoveredPadIndexFromTable ??
      (this.hoverInfo?.target?.kind === 'pad' ? this.hoverInfo.target.pad_index : -1);

    const baseAlpha = vis.features.pads.opacity;
    const normalAlpha = soloActive ? baseAlpha * SOLO_DIM : baseAlpha;
    const padNormalColor = hexAlpha(vis.features.pads.color, normalAlpha);
    const padThColor = hexAlpha('#B99252', normalAlpha);
    const padCompColor = hexAlpha('#DDB777', soloActive ? baseAlpha * 0.42 : baseAlpha);

    const highlightedIndices: number[] = [];

    for (let pi = 0; pi < pads.length; pi += 1) {
      const p = pads[pi];
      if (!p.is_through_hole && p.side !== pane.side) continue;
      if (p.x < viewBBox.min_x - 2 || p.x > viewBBox.max_x + 2 || p.y < viewBBox.min_y - 2 || p.y > viewBBox.max_y + 2) {
        continue;
      }

      const isHiNet = hiNet !== null && p.net_name !== null && p.net_name.toUpperCase() === hiNet;
      const isSpecial = isHiNet || pi === this.selectedPadIndex || pi === hoveredPadIdx;
      if (isSpecial) {
        highlightedIndices.push(pi);
        continue;
      }

      const belongsToSelectedComp = selRef !== null && p.component_refdes.toUpperCase() === selRef;
      const fill = belongsToSelectedComp ? padCompColor : p.is_through_hole ? padThColor : padNormalColor;
      this.drawSinglePad(ctx, pane, p, fill, null);
    }

    // Render active-net, selected, and hovered pads cleanly on top so they are unmistakable.
    for (const pi of highlightedIndices) {
      const p = pads[pi];
      const isFocusedPad = pi === this.selectedPadIndex || pi === hoveredPadIdx;
      const rim = isFocusedPad ? '#FFFFFF' : COLOR_NET_HI_RIM;
      const fill = isFocusedPad ? COLOR_ACCENT : COLOR_NET_HI;
      this.drawSinglePad(ctx, pane, p, fill, rim);
    }
  }

  private drawSinglePad(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    pad: Pad,
    fillStyle: string,
    strokeStyle: string | null,
  ): void {
    const sx = this.worldToScreenX(pad.x, pane);
    const sy = this.worldToScreenY(pad.y, pane);
    const sw = Math.max(1.6, pad.width * this.scale);
    const sh = Math.max(1.6, pad.height * this.scale);

    // Fast path for tiny distant pads
    if (sw <= 2.4 && sh <= 2.4 && !strokeStyle) {
      ctx.fillStyle = fillStyle;
      ctx.fillRect(sx - sw * 0.5, sy - sh * 0.5, sw, sh);
      return;
    }

    const rotRad = (pad.rotation_deg * Math.PI) / 180;
    const canvasRot = pane.mirrorX ? rotRad : -rotRad;
    const needsRotate = Math.abs(pad.rotation_deg % 180) > 0.25 && pad.shape !== 'circle';

    ctx.save();
    ctx.translate(sx, sy);
    if (needsRotate) {
      ctx.rotate(canvasRot);
    }

    ctx.fillStyle = fillStyle;
    ctx.beginPath();

    if (pad.shape === 'circle') {
      const r = Math.max(sw, sh) * 0.5;
      ctx.arc(0, 0, r, 0, Math.PI * 2);
    } else if (pad.shape === 'oval') {
      const radius = Math.min(sw, sh) * 0.5;
      this.roundedRectPath(ctx, -sw * 0.5, -sh * 0.5, sw, sh, radius);
    } else {
      // `rect` and `polygon` fallback: crisp slightly chamfered pad corners when zoomed in
      const r = Math.min(sw, sh) >= 8 ? Math.min(2, Math.min(sw, sh) * 0.14) : 0;
      if (r > 0) {
        this.roundedRectPath(ctx, -sw * 0.5, -sh * 0.5, sw, sh, r);
      } else {
        ctx.rect(-sw * 0.5, -sh * 0.5, sw, sh);
      }
    }

    ctx.fill();
    if (strokeStyle) {
      ctx.strokeStyle = strokeStyle;
      ctx.lineWidth = 1.3;
      ctx.stroke();
    }

    // Through-hole plated barrel center drill hole
    if (pad.is_through_hole && pad.drill_mm > 0) {
      const dr = Math.max(1.0, pad.drill_mm * 0.5 * this.scale);
      if (dr < Math.min(sw, sh) * 0.48) {
        ctx.fillStyle = COLOR_DRILL_BG;
        ctx.beginPath();
        ctx.arc(0, 0, dr, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    ctx.restore();
  }

  private roundedRectPath(
    ctx: CanvasRenderingContext2D,
    x: number,
    y: number,
    w: number,
    h: number,
    r: number,
  ): void {
    const rr = Math.min(r, w * 0.5, h * 0.5);
    ctx.moveTo(x + rr, y);
    ctx.lineTo(x + w - rr, y);
    ctx.quadraticCurveTo(x + w, y, x + w, y + rr);
    ctx.lineTo(x + w, y + h - rr);
    ctx.quadraticCurveTo(x + w, y + h, x + w - rr, y + h);
    ctx.lineTo(x + rr, y + h);
    ctx.quadraticCurveTo(x, y + h, x, y + h - rr);
    ctx.lineTo(x, y + rr);
    ctx.quadraticCurveTo(x, y, x + rr, y);
    ctx.closePath();
  }

  private drawAirwires(ctx: CanvasRenderingContext2D, pane: PaneRect): void {
    ctx.save();
    ctx.strokeStyle = hexAlpha(COLOR_ACCENT, 0.72);
    ctx.lineWidth = 1.1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    for (const edge of this.activeAirwires) {
      ctx.moveTo(this.worldToScreenX(edge.x1, pane), this.worldToScreenY(edge.y1, pane));
      ctx.lineTo(this.worldToScreenX(edge.x2, pane), this.worldToScreenY(edge.y2, pane));
    }
    ctx.stroke();
    ctx.restore();
  }

  private drawLabels(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    viewBBox: BBox,
    vis: VisibilityState,
    soloActive: boolean,
  ): void {
    const board = this.board!;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';

    // 1. Optional Silkscreen Annotations (when enabled and zoomed in)
    if (vis.features.silkscreen.enabled && this.scale >= 3.5 && board.texts.length > 0) {
      ctx.fillStyle = hexAlpha(
        vis.features.silkscreen.color,
        soloActive ? vis.features.silkscreen.opacity * 0.25 : vis.features.silkscreen.opacity,
      );
      for (const st of board.texts) {
        if (st.side !== pane.side) continue;
        if (st.x < viewBBox.min_x - 5 || st.x > viewBBox.max_x + 5 || st.y < viewBBox.min_y - 5 || st.y > viewBBox.max_y + 5) {
          continue;
        }
        const pxSize = Math.max(8, Math.min(18, Math.max(0.6, st.height_mm) * this.scale));
        if (pxSize < 8) continue;
        ctx.font = `500 ${pxSize.toFixed(1)}px "JetBrains Mono", monospace`;
        ctx.fillText(st.text, this.worldToScreenX(st.x, pane), this.worldToScreenY(st.y, pane));
      }
    }

    // 2. LOD RefDes & Part Values (always rendered upright in screen space even when mirrored)
    if (vis.features.refdes.enabled || vis.features.partValues.enabled) {
      const refAlpha = soloActive ? vis.features.refdes.opacity * 0.35 : vis.features.refdes.opacity;
      const valAlpha = soloActive ? vis.features.partValues.opacity * 0.25 : vis.features.partValues.opacity;

      for (const comp of board.components) {
        if (comp.side !== pane.side) continue;
        if (!bboxIntersects(comp.bbox, viewBBox)) continue;

        const isSelected = comp.refdes.toUpperCase() === this.selectedRefdesUpper;
        const rw = (comp.bbox.max_x - comp.bbox.min_x) * this.scale;
        const rh = (comp.bbox.max_y - comp.bbox.min_y) * this.scale;
        const maxDim = Math.max(rw, rh);
        const minDim = Math.min(rw, rh);

        // LOD culling keeps 2,500+ component boards readable at macro zoom levels.
        if (!isSelected && maxDim < 20) continue;

        const cx = this.worldToScreenX((comp.bbox.min_x + comp.bbox.max_x) * 0.5, pane);
        const cy = this.worldToScreenY((comp.bbox.min_y + comp.bbox.max_y) * 0.5, pane);

        if (vis.features.refdes.enabled) {
          const fontSize = Math.max(9, Math.min(13, Math.round(minDim * 0.36)));
          const showVal =
            vis.features.partValues.enabled &&
            comp.part_value.length > 0 &&
            rh >= 30 &&
            rw >= 34;

          const yOff = showVal ? -fontSize * 0.55 : 0;
          ctx.font = `600 ${fontSize}px "JetBrains Mono", monospace`;

          // Subtle dark backing for high legibility over pads/tracks
          if (isSelected) {
            ctx.fillStyle = COLOR_SELECT_RIM;
          } else {
            ctx.fillStyle = hexAlpha(vis.features.refdes.color, refAlpha);
          }
          ctx.lineWidth = 2.6;
          ctx.strokeStyle = 'rgba(13, 16, 18, 0.85)';
          ctx.strokeText(comp.refdes, cx, cy + yOff);
          ctx.fillText(comp.refdes, cx, cy + yOff);

          if (showVal) {
            const valFont = Math.max(8, fontSize - 2);
            ctx.font = `400 ${valFont}px "JetBrains Mono", monospace`;
            ctx.fillStyle = hexAlpha(vis.features.partValues.color, valAlpha);
            const trimmedVal = comp.part_value.length > 16 ? `${comp.part_value.slice(0, 15)}…` : comp.part_value;
            ctx.strokeText(trimmedVal, cx, cy + fontSize * 0.62);
            ctx.fillText(trimmedVal, cx, cy + fontSize * 0.62);
          }
        }
      }
    }

    // 3. LOD Pin Numbers (rendered centered on pads when pad is >= 14px wide/tall)
    if (vis.features.pinNumbers.enabled && vis.features.pads.enabled && this.scale >= 11) {
      const hiNet = this.selectedNetUpper;
      for (const pad of board.pads) {
        if (!pad.is_through_hole && pad.side !== pane.side) continue;
        if (pad.x < viewBBox.min_x - 1 || pad.x > viewBBox.max_x + 1 || pad.y < viewBBox.min_y - 1 || pad.y > viewBBox.max_y + 1) {
          continue;
        }
        const sw = pad.width * this.scale;
        const sh = pad.height * this.scale;
        const minSide = Math.min(sw, sh);
        if (minSide < 13) continue;

        const isHi = hiNet !== null && pad.net_name !== null && pad.net_name.toUpperCase() === hiNet;
        if (soloActive && !isHi) continue;

        const fontSize = Math.max(8, Math.min(11, Math.floor(minSide * 0.52)));
        ctx.font = `600 ${fontSize}px "JetBrains Mono", monospace`;
        ctx.fillStyle = isHi ? '#0D1012' : hexAlpha(vis.features.pinNumbers.color, vis.features.pinNumbers.opacity);
        ctx.fillText(pad.pin_number, this.worldToScreenX(pad.x, pane), this.worldToScreenY(pad.y, pane));
      }
    }
  }

  private drawMeasureOverlay(ctx: CanvasRenderingContext2D, pane: PaneRect): void {
    const { start, end, liveCursor } = this.measure;

    // Draw live snap reticle under pointer when hovering near a pad/via
    if (liveCursor) {
      const lx = this.worldToScreenX(liveCursor.x, pane);
      const ly = this.worldToScreenY(liveCursor.y, pane);
      ctx.strokeStyle = liveCursor.snapped ? COLOR_NET_HI : 'rgba(229, 233, 239, 0.55)';
      ctx.lineWidth = 1.25;
      ctx.beginPath();
      ctx.arc(lx, ly, liveCursor.snapped ? 6 : 4, 0, Math.PI * 2);
      ctx.moveTo(lx - 10, ly);
      ctx.lineTo(lx + 10, ly);
      ctx.moveTo(lx, ly - 10);
      ctx.lineTo(lx, ly + 10);
      ctx.stroke();
    }

    const activeEnd = end ?? liveCursor;
    if (!start || !activeEnd) return;

    const x1 = this.worldToScreenX(start.x, pane);
    const y1 = this.worldToScreenY(start.y, pane);
    const x2 = this.worldToScreenX(activeEnd.x, pane);
    const y2 = this.worldToScreenY(activeEnd.y, pane);

    // Subtle orthogonal ΔX / ΔY projection helper lines
    ctx.save();
    ctx.strokeStyle = 'rgba(232, 164, 79, 0.35)';
    ctx.lineWidth = 1;
    ctx.setLineDash([3, 3]);
    ctx.beginPath();
    ctx.moveTo(x1, y1);
    ctx.lineTo(x2, y1);
    ctx.lineTo(x2, y2);
    ctx.stroke();

    // Main Euclidean drafting line
    ctx.setLineDash([]);
    ctx.strokeStyle = COLOR_MEASURE;
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(x1, y1);
    ctx.lineTo(x2, y2);
    ctx.stroke();

    // Anchor crosshairs at A and B
    for (const [ax, ay] of [
      [x1, y1],
      [x2, y2],
    ]) {
      ctx.fillStyle = COLOR_MEASURE;
      ctx.beginPath();
      ctx.arc(ax, ay, 3.2, 0, Math.PI * 2);
      ctx.fill();
    }

    // Crisp opaque mono callout pill near midpoint
    const dxMm = Math.abs(activeEnd.x - start.x);
    const dyMm = Math.abs(activeEnd.y - start.y);
    const distMm = Math.hypot(dxMm, dyMm);
    const label = `${fmtMm(distMm)} mm  (dX ${fmtMm(dxMm, 2)}  dY ${fmtMm(dyMm, 2)})`;

    ctx.font = '500 11px "JetBrains Mono", monospace';
    const textW = ctx.measureText(label).width;
    const boxW = textW + 14;
    const boxH = 22;
    const midX = Math.max(pane.x + boxW * 0.5 + 8, Math.min(pane.x + pane.w - boxW * 0.5 - 8, (x1 + x2) * 0.5));
    const midY = Math.max(pane.y + 24, Math.min(pane.y + pane.h - 24, (y1 + y2) * 0.5 - 16));

    ctx.fillStyle = '#14181C';
    ctx.strokeStyle = COLOR_ACCENT;
    ctx.lineWidth = 1;
    ctx.fillRect(midX - boxW * 0.5, midY - boxH * 0.5, boxW, boxH);
    ctx.strokeRect(midX - boxW * 0.5, midY - boxH * 0.5, boxW, boxH);

    ctx.fillStyle = '#E5E9EF';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(label, midX, midY + 0.5);
    ctx.restore();
  }

  private drawGhostCrosshair(
    ctx: CanvasRenderingContext2D,
    pane: PaneRect,
    wx: number,
    wy: number,
  ): void {
    const sx = this.worldToScreenX(wx, pane);
    const sy = this.worldToScreenY(wy, pane);
    ctx.save();
    ctx.strokeStyle = 'rgba(217, 130, 43, 0.55)';
    ctx.lineWidth = 1;
    ctx.setLineDash([3, 3]);
    ctx.beginPath();
    ctx.moveTo(sx - 14, sy);
    ctx.lineTo(sx + 14, sy);
    ctx.moveTo(sx, sy - 14);
    ctx.lineTo(sx, sy + 14);
    ctx.stroke();
    ctx.beginPath();
    ctx.setLineDash([]);
    ctx.arc(sx, sy, 4.5, 0, Math.PI * 2);
    ctx.stroke();
    ctx.restore();
  }

  private drawPaneBadge(ctx: CanvasRenderingContext2D, pane: PaneRect): void {
    const label =
      pane.side === 'TOP'
        ? pane.mirrorX
          ? 'TOP · MIRRORED'
          : 'TOP'
        : pane.mirrorX
          ? 'BOT · MIRRORED'
          : 'BOT';
    const accent = pane.side === 'TOP' ? '#D97A36' : '#468CE0';

    ctx.save();
    ctx.font = '600 10.5px "JetBrains Mono", monospace';
    const w = ctx.measureText(label).width + 16;
    const x = pane.x + 10;
    const y = pane.y + 10;

    ctx.fillStyle = '#14181C';
    ctx.strokeStyle = '#262E37';
    ctx.lineWidth = 1;
    ctx.fillRect(x, y, w, 20);
    ctx.strokeRect(x, y, w, 20);

    // Subtle 2px left copper/cobalt bar
    ctx.fillStyle = accent;
    ctx.fillRect(x, y, 2.5, 20);

    ctx.fillStyle = '#E5E9EF';
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillText(label, x + 8, y + 10.5);
    ctx.restore();
  }

  private drawScaleBar(ctx: CanvasRenderingContext2D): void {
    // Pick a clean metric ruler length between 55px and 130px.
    const candidates = [0.2, 0.5, 1, 2, 5, 10, 20, 50, 100];
    let mm = 10;
    for (const c of candidates) {
      const px = c * this.scale;
      if (px >= 50 && px <= 140) {
        mm = c;
        break;
      }
      if (px > 140) {
        mm = c;
        break;
      }
    }
    const barPx = Math.max(24, Math.min(160, mm * this.scale));
    const x = 14;
    const y = this.cssHeight - 16;

    ctx.save();
    ctx.strokeStyle = '#687482';
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    ctx.moveTo(x, y - 4);
    ctx.lineTo(x, y);
    ctx.lineTo(x + barPx, y);
    ctx.lineTo(x + barPx, y - 4);
    ctx.stroke();

    ctx.font = '500 10px "JetBrains Mono", monospace';
    ctx.fillStyle = '#96A1AE';
    ctx.textAlign = 'left';
    ctx.textBaseline = 'bottom';
    ctx.fillText(`${mm} mm`, x, y - 5);
    ctx.restore();
  }
}
