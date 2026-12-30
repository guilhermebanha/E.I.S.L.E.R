<script lang="ts">
  /**
   * App.svelte — Root E.I.S.L.E.R. Precision PCB Bench Workbench
   *
   * Orchestrates:
   * - TopBar (40px) + Left Collapsible VisibilityPane (264px) + Full-Bleed
   *   Canvas2D Viewport + Right Collapsible InspectorPane (304px) + Bottom
   *   StatusBar (26px).
   * - Local REST queries (`/api/board`, `/api/upload`, `/api/load-demo`,
   *   `/api/component/{refdes}`, `/api/net/{net}`, `/api/nearby`,
   *   `/api/power-landmarks`, `/api/disclaimers`).
   * - Live WebSocket synchronization (`/ws`) for real-time MCP `board_loaded`
   *   and `viewer_focus` events.
   * - Window-wide drag-and-drop file loading and global CAD keyboard shortcuts.
   */

  import { onMount } from 'svelte';
  import {
    LiveSyncClient,
    fetchBoard,
    fetchComponent,
    fetchDisclaimers,
    fetchNearbyComponents,
    fetchNet,
    fetchPowerLandmarks,
    loadDemoBoard,
    uploadBoardFile,
  } from './lib/api';
  import { iconSvg } from './lib/icons';
  import type {
    BoardSide,
    ComponentDetails,
    ComponentHit,
    ConnectionStatus,
    HitTarget,
    HoverInfo,
    InspectorTab,
    MeasureState,
    NetDetails,
    NetSummary,
    PowerLandmarksReport,
    RenderPayload,
    ToolMode,
    ViewerFocusPayload,
    ViewMode,
    WsEvent,
  } from './lib/types';
  import {
    applyVisibilityOverride,
    applyVisibilityPreset,
    createEmptyVisibility,
    createVisibilityForLayers,
    type FeatureKey,
    type PresetId,
    type VisibilityState,
  } from './canvas/visibility';
  import { BoardRenderer } from './canvas/renderer';
  import TopBar from './components/TopBar.svelte';
  import VisibilityPane from './components/VisibilityPane.svelte';
  import InspectorPane from './components/InspectorPane.svelte';
  import SearchPalette from './components/SearchPalette.svelte';
  import Dropzone from './components/Dropzone.svelte';

  // Core board & renderer state
  let canvasEl: HTMLCanvasElement | undefined = $state();
  let renderer: BoardRenderer | null = null;
  let board = $state<RenderPayload | null>(null);
  let visibility = $state<VisibilityState>(createEmptyVisibility());

  // Viewport modes & pane collapse state
  let viewMode = $state<ViewMode>('TOP');
  let manualMirror = $state(false);
  let toolMode = $state<ToolMode>('SELECT');
  let leftOpen = $state(true);
  let rightOpen = $state(true);
  let zoomPercent = $state(100);

  // Selection & inspector dossier state
  let inspectorTab = $state<InspectorTab>('component');
  let selectedRefdes = $state<string | null>(null);
  let selectedPadIndex = $state<number | null>(null);
  let selectedNetName = $state<string | null>(null);

  let componentDetails = $state<ComponentDetails | null>(null);
  let componentLoading = $state(false);
  let nearbyOpen = $state(false);
  let nearbyLoading = $state(false);
  let nearbyHits = $state<ComponentHit[]>([]);

  let netDetails = $state<NetDetails | null>(null);
  let netLoading = $state(false);

  let powerLandmarks = $state<PowerLandmarksReport | null>(null);
  let powerLoading = $state(false);

  // Live hover, measure, modals, drag-over, and status feedback
  let hoverInfo = $state<HoverInfo | null>(null);
  let measureState = $state<MeasureState>({ start: null, end: null, liveCursor: null });
  let searchOpen = $state(false);
  let disclaimersOpen = $state(false);
  let disclaimersText = $state<string | null>(null);
  let disclaimersLoading = $state(false);
  let wsStatus = $state<ConnectionStatus>('connecting');
  let isLoadingBoard = $state(false);
  let loadError = $state<string | null>(null);
  let windowDragCount = $state(0);
  let statusNotice = $state<string | null>(null);

  let noticeTimer: number | null = null;
  let componentReqSeq = 0;
  let netReqSeq = 0;

  /** Shows a brief, non-intrusive status message above the bottom status bar. */
  function showNotice(msg: string, durationMs = 3000): void {
    statusNotice = msg;
    if (noticeTimer !== null) {
      window.clearTimeout(noticeTimer);
    }
    noticeTimer = window.setTimeout(() => {
      statusNotice = null;
      noticeTimer = null;
    }, durationMs);
  }

  /** Applies a freshly loaded `RenderPayload` across renderer, visibility stackup, and inspector. */
  function applyLoadedBoard(payload: RenderPayload): void {
    board = payload;
    loadError = null;
    selectedRefdes = null;
    selectedPadIndex = null;
    selectedNetName = null;
    componentDetails = null;
    netDetails = null;
    nearbyOpen = false;
    nearbyHits = [];
    hoverInfo = null;
    measureState = { start: null, end: null, liveCursor: null };
    toolMode = 'SELECT';

    visibility = createVisibilityForLayers(payload.summary.layers);
    if (renderer) {
      renderer.setVisibility(visibility);
      renderer.setToolMode('SELECT');
      renderer.setBoard(payload);
      zoomPercent = renderer.getZoomPercent();
    }

    void refreshPowerLandmarks();
  }

  /** Loads heuristic power landmarks for the active board (`GET /api/power-landmarks`). */
  async function refreshPowerLandmarks(): Promise<void> {
    powerLoading = true;
    try {
      powerLandmarks = await fetchPowerLandmarks();
    } catch {
      powerLandmarks = null;
    } finally {
      powerLoading = false;
    }
  }

  /** Fetches the active board from the local Rust server (`GET /api/board`). */
  async function reloadBoardFromServer(silent = false): Promise<void> {
    isLoadingBoard = true;
    loadError = null;
    try {
      const loaded = await fetchBoard();
      if (loaded) {
        applyLoadedBoard(loaded);
        if (!silent) {
          showNotice(`Loaded ${loaded.summary.board_name} (${loaded.summary.component_count} parts)`);
        }
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Failed to load board from local server.';
      loadError = msg;
      if (!silent) showNotice(msg, 4500);
    } finally {
      isLoadingBoard = false;
    }
  }

  /** Handles uploading a user-dropped or file-picker `.brd` / `.zip` board archive. */
  async function handleFileUpload(file: File): Promise<void> {
    isLoadingBoard = true;
    loadError = null;
    try {
      const loaded = await uploadBoardFile(file);
      applyLoadedBoard(loaded);
      showNotice(
        `Opened ${loaded.summary.board_name} — ${loaded.summary.component_count.toLocaleString()} parts, ${loaded.summary.connected_net_count.toLocaleString()} nets`,
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Could not parse selected board file.';
      loadError = msg;
      showNotice(msg, 5000);
    } finally {
      isLoadingBoard = false;
    }
  }

  /** Loads the built-in synthetic reference motherboard (`POST /api/load-demo`). */
  async function handleLoadDemo(): Promise<void> {
    isLoadingBoard = true;
    loadError = null;
    try {
      const loaded = await loadDemoBoard();
      applyLoadedBoard(loaded);
      showNotice(`Loaded reference motherboard: ${loaded.summary.board_name}`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Could not load reference motherboard.';
      loadError = msg;
      showNotice(msg, 5000);
    } finally {
      isLoadingBoard = false;
    }
  }

  // ---------------------------------------------------------------------------
  // Selection, Focus & Inspection Actions
  // ---------------------------------------------------------------------------

  /** Selects a component by RefDes, optionally focusing camera and switching board side. */
  async function selectComponent(
    refdes: string,
    options: { focus?: boolean; openTab?: boolean; padIndex?: number | null; keepNet?: boolean } = {},
  ): Promise<void> {
    const { focus = false, openTab = true, padIndex = null, keepNet = false } = options;
    selectedRefdes = refdes;
    selectedPadIndex = padIndex;
    nearbyOpen = false;
    nearbyHits = [];
    if (!keepNet) {
      selectedNetName = null;
      netDetails = null;
    }
    if (openTab) {
      inspectorTab = 'component';
      rightOpen = true;
    }

    if (focus && board && renderer) {
      const comp = board.components.find((c) => c.refdes.toUpperCase() === refdes.toUpperCase());
      if (comp && viewMode !== 'SPLIT') {
        const neededView: ViewMode = comp.side === 'BOTTOM' ? 'BOT' : 'TOP';
        if (viewMode !== neededView) {
          viewMode = neededView;
          renderer.setViewMode(neededView);
        }
      }
      renderer.focusComponent(refdes, true);
    }

    renderer?.setSelection(selectedRefdes, selectedNetName, selectedPadIndex);

    const seq = ++componentReqSeq;
    componentLoading = true;
    try {
      const details = await fetchComponent(refdes);
      if (seq === componentReqSeq) {
        componentDetails = details;
      }
    } catch {
      // Fall back to constructing component details locally from RenderPayload if API unavailable.
      if (seq === componentReqSeq && board) {
        const comp = board.components.find((c) => c.refdes.toUpperCase() === refdes.toUpperCase());
        if (comp) {
          componentDetails = {
            refdes: comp.refdes,
            part_value: comp.part_value,
            device_name: comp.device_name,
            footprint: comp.footprint,
            side: comp.side,
            x_mm: comp.x,
            y_mm: comp.y,
            rotation_deg: comp.rotation_deg,
            bbox: comp.bbox,
            pins: comp.pad_indices.map((pi) => {
              const p = board!.pads[pi];
              return {
                pin_number: p.pin_number,
                net_name: p.net_name,
                x_mm: p.x,
                y_mm: p.y,
                is_through_hole: p.is_through_hole,
              };
            }),
          };
        }
      }
    } finally {
      if (seq === componentReqSeq) {
        componentLoading = false;
      }
    }
  }

  /** Highlights an electrical net across pads, vias, tracks, and pours, and loads grouped members. */
  async function selectNet(netName: string, openTab = true): Promise<void> {
    selectedNetName = netName;
    if (openTab) {
      inspectorTab = 'net';
      rightOpen = true;
    }
    renderer?.setSelection(selectedRefdes, selectedNetName, selectedPadIndex);

    const seq = ++netReqSeq;
    netLoading = true;
    try {
      const details = await fetchNet(netName, true);
      if (seq === netReqSeq) {
        netDetails = details;
      }
    } catch {
      if (seq === netReqSeq && board) {
        const upper = netName.toUpperCase();
        const matchingPads = board.pads.filter((p) => p.net_name?.toUpperCase() === upper);
        netDetails = {
          name: netName,
          pad_count: matchingPads.length,
          via_count: board.vias.filter((v) => v.net_name?.toUpperCase() === upper).length,
          track_count: board.tracks.filter((t) => t.net_name?.toUpperCase() === upper).length,
          pour_count: board.pours.filter((p) => p.net_name?.toUpperCase() === upper).length,
          pins: matchingPads.map((p) => ({
            component_refdes: p.component_refdes,
            part_value: '',
            pin_number: p.pin_number,
            side: p.side,
            x_mm: p.x,
            y_mm: p.y,
          })),
        };
      }
    } finally {
      if (seq === netReqSeq) {
        netLoading = false;
      }
    }
  }

  function clearNetHighlight(): void {
    selectedNetName = null;
    netDetails = null;
    if (visibility.soloNet) {
      visibility = { ...visibility, soloNet: false };
      renderer?.setVisibility(visibility);
    }
    renderer?.setSelection(selectedRefdes, null, selectedPadIndex);
  }

  /** Handles click picking from the Canvas2D viewport (pad -> component + net, via -> net, body -> component). */
  function handleCanvasSelect(target: HitTarget | null): void {
    if (!target) {
      selectedRefdes = null;
      selectedPadIndex = null;
      componentDetails = null;
      nearbyOpen = false;
      clearNetHighlight();
      return;
    }

    if (target.kind === 'pad') {
      const hasNet = Boolean(target.net_name);
      void selectComponent(target.component_refdes, {
        focus: false,
        openTab: true,
        padIndex: target.pad_index,
        keepNet: hasNet,
      });
      if (target.net_name) {
        void selectNet(target.net_name, false);
      }
      return;
    }

    if (target.kind === 'via') {
      if (target.net_name) {
        void selectNet(target.net_name, true);
      }
      return;
    }

    if (target.kind === 'component') {
      void selectComponent(target.refdes, { focus: false, openTab: true });
    }
  }

  async function toggleNearbyDrawer(): Promise<void> {
    if (!selectedRefdes) return;
    if (nearbyOpen) {
      nearbyOpen = false;
      return;
    }
    nearbyOpen = true;
    nearbyLoading = true;
    try {
      nearbyHits = await fetchNearbyComponents(selectedRefdes, 5.0);
    } catch {
      nearbyHits = [];
    } finally {
      nearbyLoading = false;
    }
  }

  function focusNetEndpoint(refdes: string, side: BoardSide, x: number, y: number): void {
    if (viewMode !== 'SPLIT') {
      const needed: ViewMode = side === 'BOTTOM' ? 'BOT' : 'TOP';
      if (viewMode !== needed) {
        viewMode = needed;
        renderer?.setViewMode(needed);
      }
    }
    renderer?.focusPoint(x, y, undefined, true);
    void selectComponent(refdes, { focus: false, openTab: false, keepNet: true });
  }

  // ---------------------------------------------------------------------------
  // Visibility & Viewport Control Handlers
  // ---------------------------------------------------------------------------

  function setViewMode(mode: ViewMode): void {
    viewMode = mode;
    renderer?.setViewMode(mode);
  }

  function flipSide(): void {
    if (viewMode === 'TOP') {
      setViewMode('BOT');
    } else if (viewMode === 'BOT') {
      setViewMode('TOP');
    } else {
      // In SPLIT view, flip defaults back to TOP
      setViewMode('TOP');
    }
  }

  function toggleSplitView(): void {
    setViewMode(viewMode === 'SPLIT' ? 'TOP' : 'SPLIT');
  }

  function toggleMirror(): void {
    manualMirror = !manualMirror;
    renderer?.setManualMirror(manualMirror);
  }

  function setToolMode(tool: ToolMode): void {
    toolMode = tool;
    renderer?.setToolMode(tool);
  }

  function toggleSoloNet(): void {
    if (!selectedNetName && !visibility.soloNet) return;
    visibility = { ...visibility, soloNet: !visibility.soloNet };
    renderer?.setVisibility(visibility);
  }

  function handleApplyPreset(preset: PresetId): void {
    visibility = applyVisibilityPreset(visibility, preset);
    renderer?.setVisibility(visibility);
    if (preset === 'top-only' && viewMode !== 'TOP') {
      setViewMode('TOP');
    } else if (preset === 'bottom-only' && viewMode !== 'BOT') {
      setViewMode('BOT');
    }
  }

  function handleToggleFeature(key: FeatureKey): void {
    const prev = visibility.features[key];
    visibility = {
      ...visibility,
      activePreset: null,
      features: {
        ...visibility.features,
        [key]: { ...prev, enabled: !prev.enabled },
      },
    };
    renderer?.setVisibility(visibility);
  }

  function handleFeatureOpacity(key: FeatureKey, opacity: number): void {
    const prev = visibility.features[key];
    visibility = {
      ...visibility,
      features: {
        ...visibility.features,
        [key]: { ...prev, opacity },
      },
    };
    renderer?.setVisibility(visibility);
  }

  function handleToggleCopperLayer(layerIndex: number): void {
    visibility = {
      ...visibility,
      activePreset: null,
      copperLayers: visibility.copperLayers.map((l) =>
        l.index === layerIndex ? { ...l, enabled: !l.enabled } : l,
      ),
    };
    renderer?.setVisibility(visibility);
  }

  function handleCopperLayerOpacity(layerIndex: number, opacity: number): void {
    visibility = {
      ...visibility,
      copperLayers: visibility.copperLayers.map((l) =>
        l.index === layerIndex ? { ...l, opacity } : l,
      ),
    };
    renderer?.setVisibility(visibility);
  }

  function handleBatchCopperLayers(mode: 'all' | 'outer' | 'none'): void {
    visibility = {
      ...visibility,
      activePreset: null,
      copperLayers: visibility.copperLayers.map((l) => ({
        ...l,
        enabled:
          mode === 'all'
            ? true
            : mode === 'none'
              ? false
              : l.isTop || l.isBottom || visibility.copperLayers.length <= 2,
      })),
    };
    renderer?.setVisibility(visibility);
  }

  // ---------------------------------------------------------------------------
  // Live MCP WebSocket Synchronization (`/ws`)
  // ---------------------------------------------------------------------------

  function handleWsEvent(event: WsEvent): void {
    if (event.kind === 'board_loaded') {
      void reloadBoardFromServer(false);
      return;
    }

    if (event.kind === 'viewer_focus') {
      applyMcpFocus(event.payload);
    }
  }

  function applyMcpFocus(payload: ViewerFocusPayload): void {
    if (!board) return;

    // 1. Optional visibility override pushed by MCP agent.
    if (payload.visibility) {
      visibility = applyVisibilityOverride(visibility, payload.visibility);
      renderer?.setVisibility(visibility);
    }

    // 2. Optional side switch (`TOP` / `BOT` / `BOTTOM` / `SPLIT`).
    if (payload.side) {
      const s = payload.side.trim().toUpperCase();
      if (s === 'TOP' || s === 'FRONT') {
        setViewMode('TOP');
      } else if (s === 'BOT' || s === 'BOTTOM' || s === 'BACK') {
        setViewMode('BOT');
      } else if (s === 'SPLIT') {
        setViewMode('SPLIT');
      }
    }

    // 3. Highlight net and/or center on component RefDes.
    const parts: string[] = [];
    if (payload.net_name) {
      parts.push(payload.net_name);
      void selectNet(payload.net_name, !payload.refdes);
    }
    if (payload.refdes) {
      parts.unshift(payload.refdes);
      void selectComponent(payload.refdes, {
        focus: true,
        openTab: true,
        keepNet: Boolean(payload.net_name),
      });
    }

    if (parts.length > 0) {
      showNotice(`MCP Focus → ${parts.join(' · ')}`, 3400);
    } else if (payload.visibility) {
      showNotice('MCP updated visibility layers', 2400);
    }
  }

  // ---------------------------------------------------------------------------
  // Disclaimers Drawer (Fetched from Local `/api/disclaimers`)
  // ---------------------------------------------------------------------------

  async function openDisclaimers(): Promise<void> {
    disclaimersOpen = true;
    if (disclaimersText !== null) return;
    disclaimersLoading = true;
    try {
      disclaimersText = await fetchDisclaimers();
    } catch {
      disclaimersText = [
        '# E.I.S.L.E.R. — Independent Read-Only PCB Reader',
        '',
        '1. Independent Project & Zero Affiliation: E.I.S.L.E.R. is a clean-room, open-source read-only PCB layout reader with zero affiliation, endorsement, or shared codebase with any other PCB viewer, EDA suite, or hardware vendor.',
        '2. Read-Only Scope: Opens user-supplied board layouts locally for geometric and electrical inspection without modifying files.',
        '3. Hardware Safety ("AS IS"): Provided with zero warranty. Any probing, rework, or troubleshooting performed on live or unpowered hardware is solely at the user\'s own risk.',
        '4. Privacy: Runs 100% locally with zero accounts, zero logins, zero analytics, and zero external network requests.',
      ].join('\n');
    } finally {
      disclaimersLoading = false;
    }
  }

  /** Lightweight structured line parser for local markdown disclaimers (zero HTML injection). */
  const disclaimerBlocks = $derived.by(() => {
    if (!disclaimersText) return [];
    return disclaimersText
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.length > 0 && line !== '---')
      .map((line) => {
        if (line.startsWith('### ')) return { tag: 'h3', text: line.slice(4) };
        if (line.startsWith('## ')) return { tag: 'h2', text: line.slice(3) };
        if (line.startsWith('# ')) return { tag: 'h1', text: line.slice(2) };
        if (line.startsWith('- ') || line.startsWith('* ')) {
          return { tag: 'li', text: line.slice(2).replace(/\*\*/g, '') };
        }
        return { tag: 'p', text: line.replace(/\*\*/g, '') };
      });
  });

  // ---------------------------------------------------------------------------
  // Global Keyboard Shortcuts & Window Drag-and-Drop
  // ---------------------------------------------------------------------------

  function isEditableElement(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    const tag = target.tagName;
    return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
  }

  function handleWindowKeydown(e: KeyboardEvent): void {
    // Ctrl+K / Cmd+K always opens Search Palette when a board is loaded.
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      if (board) {
        e.preventDefault();
        searchOpen = !searchOpen;
      }
      return;
    }

    if (e.key === 'Escape') {
      if (searchOpen) {
        searchOpen = false;
        return;
      }
      if (disclaimersOpen) {
        disclaimersOpen = false;
        return;
      }
      if (toolMode === 'MEASURE') {
        if (measureState.start) {
          renderer?.clearMeasurement();
        } else {
          setToolMode('SELECT');
        }
        return;
      }
      if (selectedNetName || selectedRefdes) {
        selectedRefdes = null;
        selectedPadIndex = null;
        componentDetails = null;
        nearbyOpen = false;
        clearNetHighlight();
      }
      return;
    }

    if (searchOpen || disclaimersOpen || isEditableElement(e.target) || e.ctrlKey || e.metaKey || e.altKey) {
      return;
    }

    if (e.key === '[') {
      e.preventDefault();
      leftOpen = !leftOpen;
      return;
    }
    if (e.key === ']') {
      e.preventDefault();
      rightOpen = !rightOpen;
      return;
    }

    if (!board) return;

    const k = e.key.toLowerCase();
    if (k === 'f') {
      e.preventDefault();
      flipSide();
    } else if (k === 's') {
      e.preventDefault();
      toggleSplitView();
    } else if (k === 'm') {
      e.preventDefault();
      setToolMode(toolMode === 'MEASURE' ? 'SELECT' : 'MEASURE');
    } else if (k === 'h') {
      e.preventDefault();
      if (selectedNetName) {
        toggleSoloNet();
      }
    } else if (k === 'r') {
      e.preventDefault();
      renderer?.fitBoard(true);
    } else if (k >= '1' && k <= '9') {
      const idx = Number(k) - 1;
      const targetLayer = visibility.copperLayers[idx];
      if (targetLayer) {
        e.preventDefault();
        handleToggleCopperLayer(targetLayer.index);
      }
    }
  }

  function handleWindowDragEnter(e: DragEvent): void {
    if (!e.dataTransfer?.types.includes('Files')) return;
    e.preventDefault();
    windowDragCount += 1;
  }

  function handleWindowDragOver(e: DragEvent): void {
    if (!e.dataTransfer?.types.includes('Files')) return;
    e.preventDefault();
  }

  function handleWindowDragLeave(e: DragEvent): void {
    if (!e.dataTransfer?.types.includes('Files')) return;
    e.preventDefault();
    windowDragCount = Math.max(0, windowDragCount - 1);
  }

  function handleWindowDrop(e: DragEvent): void {
    if (!e.dataTransfer?.files?.length) return;
    e.preventDefault();
    windowDragCount = 0;
    const file = e.dataTransfer.files[0];
    if (file) {
      void handleFileUpload(file);
    }
  }

  // ---------------------------------------------------------------------------
  // Status Bar Derived Telemetry
  // ---------------------------------------------------------------------------

  const activeViewLabel = $derived.by(() => {
    if (viewMode === 'SPLIT') return 'SPLIT (TOP | BOT MIRRORED)';
    if (viewMode === 'BOT') return manualMirror ? 'BOT (UNMIRRORED)' : 'BOT (MIRRORED)';
    return manualMirror ? 'TOP (MIRRORED)' : 'TOP';
  });

  const activeMeasureSummary = $derived.by(() => {
    if (toolMode !== 'MEASURE' || !measureState.start) return null;
    const end = measureState.end ?? measureState.liveCursor;
    if (!end) return `A: (${measureState.start.x.toFixed(2)}, ${measureState.start.y.toFixed(2)}) — click point B`;
    const dx = Math.abs(end.x - measureState.start.x);
    const dy = Math.abs(end.y - measureState.start.y);
    const d = Math.hypot(dx, dy);
    const fromLbl = measureState.start.label ? `${measureState.start.label} → ` : '';
    const toLbl = end.label ? `${end.label}  ` : '';
    return `${fromLbl}${toLbl}D ${d.toFixed(3)} mm · ΔX ${dx.toFixed(3)} · ΔY ${dy.toFixed(3)}`;
  });

  const hoverSummary = $derived.by(() => {
    const t = hoverInfo?.target;
    if (!t) return null;
    if (t.kind === 'pad') {
      return `${t.component_refdes} · Pin ${t.pin_number} · ${t.net_name ?? 'NC'}`;
    }
    if (t.kind === 'via') {
      return `Via · ${t.net_name ?? 'Unassigned'}`;
    }
    return `${t.refdes}${t.part_value ? ` · ${t.part_value}` : ''}`;
  });

  // ---------------------------------------------------------------------------
  // Lifecycle: Mount Canvas2D Renderer, Initial Board Fetch & Live WebSocket
  // ---------------------------------------------------------------------------

  onMount(() => {
    if (!canvasEl) return;

    renderer = new BoardRenderer(canvasEl, {
      onHover: (info) => {
        hoverInfo = info;
      },
      onSelectTarget: (target) => {
        handleCanvasSelect(target);
      },
      onMeasureChange: (m) => {
        measureState = m;
      },
      onZoomChange: (z) => {
        zoomPercent = z;
      },
    });
    renderer.setVisibility(visibility);

    const liveSync = new LiveSyncClient(
      (status) => {
        wsStatus = status;
      },
      (event) => {
        handleWsEvent(event);
      },
    );
    liveSync.connect();

    // Check if the Rust backend already has a board preloaded (e.g. `eisler open board.zip`).
    void reloadBoardFromServer(true);

    return () => {
      liveSync.dispose();
      renderer?.dispose();
      renderer = null;
      if (noticeTimer !== null) {
        window.clearTimeout(noticeTimer);
      }
    };
  });
</script>

<svelte:window
  onkeydown={handleWindowKeydown}
  ondragenter={handleWindowDragEnter}
  ondragover={handleWindowDragOver}
  ondragleave={handleWindowDragLeave}
  ondrop={handleWindowDrop}
/>

<div class="workbench">
  <TopBar
    summary={board?.summary ?? null}
    {viewMode}
    {manualMirror}
    {toolMode}
    soloNet={visibility.soloNet}
    hasActiveNet={selectedNetName !== null}
    {leftOpen}
    {rightOpen}
    {wsStatus}
    isLoading={isLoadingBoard}
    onViewModeChange={setViewMode}
    onToggleMirror={toggleMirror}
    onToolModeChange={setToolMode}
    onToggleSoloNet={toggleSoloNet}
    onFitBoard={() => renderer?.fitBoard(true)}
    onOpenSearch={() => (searchOpen = true)}
    onFileSelected={handleFileUpload}
    onToggleLeft={() => (leftOpen = !leftOpen)}
    onToggleRight={() => (rightOpen = !rightOpen)}
  />

  <main class="workspace">
    {#if leftOpen}
      <VisibilityPane
        {visibility}
        hasBoard={board !== null}
        onApplyPreset={handleApplyPreset}
        onToggleFeature={handleToggleFeature}
        onFeatureOpacity={handleFeatureOpacity}
        onToggleCopperLayer={handleToggleCopperLayer}
        onCopperLayerOpacity={handleCopperLayerOpacity}
        onBatchCopperLayers={handleBatchCopperLayers}
      />
    {/if}

    <!-- Full-Bleed Canvas2D Drafting Viewport -->
    <section class="viewport-wrap" aria-label="PCB Layout Viewport">
      <canvas bind:this={canvasEl} class="pcb-canvas"></canvas>

      {#if !board}
        <Dropzone
          isLoading={isLoadingBoard}
          errorMessage={loadError}
          onFileSelected={handleFileUpload}
          onLoadDemo={handleLoadDemo}
        />
      {/if}

      {#if board && statusNotice}
        <div class="notice-banner mono" role="status">{statusNotice}</div>
      {/if}

      {#if board && windowDragCount > 0}
        <div class="drop-overlay">
          <div class="drop-overlay-box">
            {@html iconSvg('upload', 22)}
            <span class="mono">Drop .brd or .zip archive to load</span>
          </div>
        </div>
      {/if}
    </section>

    {#if rightOpen}
      <InspectorPane
        activeTab={inspectorTab}
        hasBoard={board !== null}
        {componentDetails}
        {componentLoading}
        {nearbyOpen}
        {nearbyLoading}
        {nearbyHits}
        {netDetails}
        {netLoading}
        soloNet={visibility.soloNet}
        {powerLandmarks}
        {powerLoading}
        onTabChange={(t) => (inspectorTab = t)}
        onCenterComponent={(ref) => renderer?.focusComponent(ref, true)}
        onFlipToSide={(side) => setViewMode(side === 'BOTTOM' ? 'BOT' : 'TOP')}
        onToggleNearby={toggleNearbyDrawer}
        onSelectComponent={(ref, focus) =>
          void selectComponent(ref, { focus: Boolean(focus), openTab: true })}
        onSelectNet={(net) => void selectNet(net, true)}
        onClearNet={clearNetHighlight}
        onToggleSoloNet={toggleSoloNet}
        onHoverPin={(ref, pin) => renderer?.setTableHoveredPad(ref, pin)}
        onFocusEndpoint={focusNetEndpoint}
      />
    {/if}
  </main>

  <!-- Bottom Instrument Telemetry Status Bar (26px) -->
  <footer class="statusbar" aria-label="Viewport Telemetry">
    <div class="status-left">
      <span class="stat-cell mono coords">
        {#if hoverInfo}
          X {hoverInfo.worldX.toFixed(2)} · Y {hoverInfo.worldY.toFixed(2)} mm
        {:else}
          X — · Y — mm
        {/if}
      </span>

      <span class="stat-sep" aria-hidden="true"></span>

      <span class="stat-cell mono">{zoomPercent}%</span>

      <span class="stat-sep" aria-hidden="true"></span>

      <span class="stat-cell mono view-lbl">{activeViewLabel}</span>

      {#if activeMeasureSummary}
        <span class="stat-sep" aria-hidden="true"></span>
        <span class="stat-cell mono accent-readout truncate">{activeMeasureSummary}</span>
      {:else if hoverSummary}
        <span class="stat-sep" aria-hidden="true"></span>
        <span class="stat-cell mono hover-readout truncate">{hoverSummary}</span>
      {/if}
    </div>

    <div class="status-right">
      {#if board}
        <span class="stat-cell mono muted-stat">
          {board.summary.component_count.toLocaleString()} parts ·
          {board.summary.pad_count.toLocaleString()} pads ·
          {board.summary.connected_net_count.toLocaleString()} nets
        </span>
        <span class="stat-sep" aria-hidden="true"></span>
      {/if}

      <button type="button" class="disclaimer-btn" onclick={openDisclaimers}>
        {@html iconSvg('info', 12)}
        <span>Disclaimers</span>
      </button>
    </div>
  </footer>
</div>

<!-- Keyboard-First Search Palette (Ctrl+K) -->
<SearchPalette
  open={searchOpen}
  {board}
  onClose={() => (searchOpen = false)}
  onSelectComponent={(hit: ComponentHit) =>
    void selectComponent(hit.refdes, { focus: true, openTab: true })}
  onSelectNet={(net: NetSummary) => void selectNet(net.name, true)}
/>

<!-- Inline Local Disclaimers Dialog (Fetched from /api/disclaimers, Zero External Links) -->
{#if disclaimersOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="dialog-scrim" onclick={() => (disclaimersOpen = false)}>
    <div
      class="dialog-box"
      role="dialog"
      tabindex="-1"
      aria-modal="true"
      aria-label="E.I.S.L.E.R. Local Disclaimers"
      onclick={(e) => e.stopPropagation()}
    >
      <div class="dialog-head">
        <span class="dialog-title mono">DISCLAIMERS &amp; INDEPENDENT READER NOTICE</span>
        <button
          type="button"
          class="dialog-close"
          onclick={() => (disclaimersOpen = false)}
          aria-label="Close Disclaimers"
        >
          {@html iconSvg('close', 14)}
        </button>
      </div>

      <div class="dialog-body selectable">
        {#if disclaimersLoading}
          <p class="mono muted-stat">Loading local DISCLAIMERS.md...</p>
        {:else}
          {#each disclaimerBlocks as blk, idx (idx)}
            {#if blk.tag === 'h1'}
              <h1>{blk.text}</h1>
            {:else if blk.tag === 'h2'}
              <h2>{blk.text}</h2>
            {:else if blk.tag === 'h3'}
              <h3>{blk.text}</h3>
            {:else if blk.tag === 'li'}
              <div class="md-li">
                <span class="bullet" aria-hidden="true"></span>
                <span>{blk.text}</span>
              </div>
            {:else}
              <p>{blk.text}</p>
            {/if}
          {/each}
        {/if}
      </div>

      <div class="dialog-foot">
        <span class="mono muted-stat">Served locally from /api/disclaimers · Offline-first</span>
        <button type="button" class="close-pill" onclick={() => (disclaimersOpen = false)}>
          Close
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .workbench {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    background-color: var(--bg-canvas);
    overflow: hidden;
  }

  .workspace {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    overflow: hidden;
  }

  .viewport-wrap {
    flex: 1 1 auto;
    min-width: 0;
    position: relative;
    background-color: var(--bg-canvas);
    overflow: hidden;
  }

  .pcb-canvas {
    display: block;
    width: 100%;
    height: 100%;
  }

  .notice-banner {
    position: absolute;
    right: 12px;
    bottom: 12px;
    z-index: 20;
    padding: 6px 10px;
    font-size: 11px;
    color: var(--text-primary);
    background-color: var(--bg-panel);
    border: 1px solid var(--accent-border);
    border-left: 3px solid var(--accent);
    border-radius: var(--radius-sm);
    pointer-events: none;
  }

  .drop-overlay {
    position: absolute;
    inset: 0;
    z-index: 30;
    background-color: rgba(13, 16, 18, 0.84);
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  .drop-overlay-box {
    padding: 20px 28px;
    background-color: var(--bg-panel);
    border: 1px dashed var(--accent);
    color: var(--text-primary);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }

  .statusbar {
    height: var(--statusbar-h);
    min-height: var(--statusbar-h);
    background-color: var(--bg-panel);
    border-top: 1px solid var(--border);
    padding: 0 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    overflow: hidden;
  }

  .status-left,
  .status-right {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .status-left {
    flex: 1 1 auto;
  }

  .status-right {
    flex: 0 0 auto;
  }

  .stat-cell {
    font-size: 10.5px;
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .coords {
    min-width: 158px;
    color: var(--text-primary);
  }

  .view-lbl {
    color: var(--text-secondary);
  }

  .hover-readout {
    color: var(--text-primary);
  }

  .accent-readout {
    color: var(--accent);
    font-weight: 500;
  }

  .muted-stat {
    color: var(--text-muted);
  }

  .stat-sep {
    width: 1px;
    height: 12px;
    background-color: var(--border);
    flex-shrink: 0;
  }

  .disclaimer-btn {
    height: 20px;
    padding: 0 6px;
    font-size: 10.5px;
    color: var(--text-secondary);
    border-radius: var(--radius-sm);
  }

  .disclaimer-btn:hover {
    color: var(--text-primary);
    background-color: var(--bg-raised);
  }

  .dialog-scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    background-color: rgba(8, 10, 12, 0.76);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .dialog-box {
    width: min(640px, 100%);
    max-height: min(78vh, 620px);
    background-color: var(--bg-panel);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .dialog-head {
    height: 36px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .dialog-title {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    color: var(--text-primary);
  }

  .dialog-close {
    width: 24px;
    height: 24px;
    color: var(--text-secondary);
  }

  .dialog-close:hover {
    color: var(--text-primary);
    background-color: var(--bg-raised);
  }

  .dialog-body {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 14px 16px;
    background-color: var(--bg-well);
    color: var(--text-secondary);
    font-size: 12px;
    line-height: 1.55;
  }

  .dialog-body h1 {
    margin: 0 0 10px;
    font-size: 14px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .dialog-body h2 {
    margin: 14px 0 6px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--accent);
  }

  .dialog-body h3 {
    margin: 10px 0 4px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .dialog-body p {
    margin: 0 0 8px;
  }

  .md-li {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 0 0 6px;
  }

  .bullet {
    width: 4px;
    height: 4px;
    margin-top: 7px;
    background-color: var(--accent);
    flex-shrink: 0;
  }

  .dialog-foot {
    height: 36px;
    padding: 0 12px;
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .close-pill {
    height: 24px;
    padding: 0 10px;
    font-size: 11px;
    color: var(--text-primary);
    background-color: var(--bg-raised);
    border: 1px solid var(--border-strong);
  }

  .close-pill:hover {
    background-color: var(--bg-raised-hover);
  }
</style>
