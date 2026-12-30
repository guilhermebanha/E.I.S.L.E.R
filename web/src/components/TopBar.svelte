<script lang="ts">
  /**
   * TopBar.svelte — Fixed 40px Precision CAD Instrument Header
   *
   * Houses primary view orientation controls (TOP / BOT / SPLIT, MIRROR),
   * interactive pointer tools (SELECT / MEASURE), viewport framing (FIT),
   * quick Search (Ctrl+K), local board Open action, collapsible pane toggles,
   * and a quiet MCP Live WebSocket status LED.
   */

  import { iconSvg } from '../lib/icons';
  import type { BoardSummary, ConnectionStatus, ToolMode, ViewMode } from '../lib/types';

  interface Props {
    summary: BoardSummary | null;
    viewMode: ViewMode;
    manualMirror: boolean;
    toolMode: ToolMode;
    soloNet: boolean;
    hasActiveNet: boolean;
    leftOpen: boolean;
    rightOpen: boolean;
    wsStatus: ConnectionStatus;
    isLoading: boolean;
    onViewModeChange: (mode: ViewMode) => void;
    onToggleMirror: () => void;
    onToolModeChange: (tool: ToolMode) => void;
    onToggleSoloNet: () => void;
    onFitBoard: () => void;
    onOpenSearch: () => void;
    onFileSelected: (file: File) => void;
    onToggleLeft: () => void;
    onToggleRight: () => void;
  }

  let {
    summary,
    viewMode,
    manualMirror,
    toolMode,
    soloNet,
    hasActiveNet,
    leftOpen,
    rightOpen,
    wsStatus,
    isLoading,
    onViewModeChange,
    onToggleMirror,
    onToolModeChange,
    onToggleSoloNet,
    onFitBoard,
    onOpenSearch,
    onFileSelected,
    onToggleLeft,
    onToggleRight,
  }: Props = $props();

  let fileInputEl: HTMLInputElement | undefined = $state();

  /** Triggers the hidden native local file chooser for `.brd` / `.zip` board archives. */
  function openFileDialog(): void {
    fileInputEl?.click();
  }

  function handleFileInputChange(e: Event): void {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) {
      onFileSelected(file);
    }
    // Reset input value so reopening the same file path triggers `change` again.
    input.value = '';
  }

  /** Human-readable tooltip explaining the current MCP WebSocket live-sync state. */
  const wsTitle = $derived(
    wsStatus === 'connected'
      ? 'MCP Live Sync connected (/ws)'
      : wsStatus === 'connecting'
        ? 'Connecting to local E.I.S.L.E.R. WebSocket (/ws)...'
        : 'Local WebSocket offline — retrying automatically',
  );
</script>

<header class="topbar" aria-label="Workbench Controls">
  <!-- Brand mark & loaded board telemetry -->
  <div class="group brand-group">
    <button
      type="button"
      class={['icon-btn', leftOpen && 'active']}
      onclick={onToggleLeft}
      title="Toggle Visibility Pane ([)"
      aria-label="Toggle Visibility Pane"
      aria-pressed={leftOpen}
    >
      {@html iconSvg('sidebar-left', 15)}
    </button>

    <div class="brand" title="E.I.S.L.E.R. — Read-Only PCB Layout Reader">
      <span class="brand-mark">{@html iconSvg('logo', 18)}</span>
      <span class="brand-title">E.I.S.L.E.R.</span>
    </div>

    <span class="divider" aria-hidden="true"></span>

    {#if summary}
      <div class="board-meta" title={summary.source_path}>
        <span class="board-name truncate">{summary.board_name}</span>
        <span class="board-dims mono">
          {summary.width_mm.toFixed(1)} × {summary.height_mm.toFixed(1)} mm
        </span>
      </div>
    {:else}
      <span class="board-empty">No board loaded</span>
    {/if}
  </div>

  <!-- Primary CAD viewport controls: Side, Mirror, Tool, Fit -->
  <div class="group center-group">
    <div class="segmented" role="group" aria-label="Board View Side">
      <button
        type="button"
        class={['seg-btn', 'mono', viewMode === 'TOP' && 'active']}
        disabled={!summary}
        onclick={() => onViewModeChange('TOP')}
        title="View TOP side (F to flip)"
      >
        TOP
      </button>
      <button
        type="button"
        class={['seg-btn', 'mono', viewMode === 'BOT' && 'active']}
        disabled={!summary}
        onclick={() => onViewModeChange('BOT')}
        title="View BOTTOM side, auto X-mirrored (F to flip)"
      >
        BOT
      </button>
      <button
        type="button"
        class={['seg-btn', 'mono', viewMode === 'SPLIT' && 'active']}
        disabled={!summary}
        onclick={() => onViewModeChange('SPLIT')}
        title="Side-by-side TOP and Mirrored BOTTOM view (S)"
      >
        SPLIT
      </button>
    </div>

    <button
      type="button"
      class={['tb-btn', manualMirror && 'active']}
      disabled={!summary}
      onclick={onToggleMirror}
      aria-pressed={manualMirror}
      title="Invert horizontal X-mirror orientation"
    >
      {@html iconSvg('mirror', 14)}
      <span>MIRROR</span>
    </button>

    <span class="divider" aria-hidden="true"></span>

    <div class="segmented" role="group" aria-label="Viewport Tool">
      <button
        type="button"
        class={['seg-btn', toolMode === 'SELECT' && 'active']}
        disabled={!summary}
        onclick={() => onToolModeChange('SELECT')}
        title="Select components, pads, and highlight nets (Esc)"
      >
        {@html iconSvg('select', 13)}
        <span>SELECT</span>
      </button>
      <button
        type="button"
        class={['seg-btn', toolMode === 'MEASURE' && 'active']}
        disabled={!summary}
        onclick={() => onToolModeChange('MEASURE')}
        title="Pad-to-pad distance caliper (M)"
      >
        {@html iconSvg('measure', 13)}
        <span>MEASURE</span>
      </button>
    </div>

    <button
      type="button"
      class="tb-btn"
      disabled={!summary}
      onclick={onFitBoard}
      title="Fit board to viewport (R)"
    >
      {@html iconSvg('fit', 14)}
      <span>FIT</span>
      <span class="kbd">R</span>
    </button>

    {#if hasActiveNet}
      <button
        type="button"
        class={['tb-btn', soloNet && 'active']}
        onclick={onToggleSoloNet}
        aria-pressed={soloNet}
        title="Isolate highlighted net by dimming all other nets (H)"
      >
        {@html iconSvg('solo', 14)}
        <span>SOLO</span>
        <span class="kbd">H</span>
      </button>
    {/if}
  </div>

  <!-- Search, Open File, MCP Live status & Right Inspector toggle -->
  <div class="group right-group">
    <button
      type="button"
      class="tb-btn search-trigger"
      disabled={!summary}
      onclick={onOpenSearch}
      title="Search components and nets (Ctrl+K)"
    >
      {@html iconSvg('search', 13)}
      <span>SEARCH</span>
      <span class="kbd">Ctrl+K</span>
    </button>

    <button
      type="button"
      class="tb-btn open-btn"
      disabled={isLoading}
      onclick={openFileDialog}
      title="Open local .brd or .zip board archive"
    >
      {@html iconSvg('open', 14)}
      <span>{isLoading ? 'LOADING...' : 'OPEN'}</span>
    </button>

    <input
      bind:this={fileInputEl}
      type="file"
      accept=".brd,.zip"
      class="sr-only"
      onchange={handleFileInputChange}
    />

    <span class="divider" aria-hidden="true"></span>

    <div class="mcp-indicator" title={wsTitle} aria-label={wsTitle}>
      <span
        class={['mcp-dot', wsStatus === 'connected' && 'connected', wsStatus === 'connecting' && 'connecting']}
      ></span>
      <span class="mcp-label mono">MCP</span>
    </div>

    <button
      type="button"
      class={['icon-btn', rightOpen && 'active']}
      onclick={onToggleRight}
      title="Toggle Inspector Pane (])"
      aria-label="Toggle Inspector Pane"
      aria-pressed={rightOpen}
    >
      {@html iconSvg('sidebar-right', 15)}
    </button>
  </div>
</header>

<style>
  .topbar {
    height: var(--topbar-h);
    min-height: var(--topbar-h);
    background-color: var(--bg-panel);
    border-bottom: 1px solid var(--border);
    padding: 0 6px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    overflow: hidden;
  }

  .group {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  .brand-group {
    flex: 1 1 auto;
  }

  .center-group {
    flex: 0 0 auto;
  }

  .right-group {
    flex: 0 1 auto;
    justify-content: flex-end;
  }

  .brand {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 2px;
    flex-shrink: 0;
  }

  .brand-mark {
    display: inline-flex;
    color: var(--accent);
  }

  .brand-title {
    font-family: var(--font-mono);
    font-size: 12.5px;
    font-weight: 600;
    letter-spacing: 0.08em;
    color: var(--text-primary);
  }

  .divider {
    width: 1px;
    height: 18px;
    background-color: var(--border);
    flex-shrink: 0;
  }

  .board-meta {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }

  .board-name {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-primary);
    max-width: 240px;
  }

  .board-dims {
    font-size: 11px;
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .board-empty {
    font-size: 11.5px;
    color: var(--text-muted);
    white-space: nowrap;
  }

  .segmented {
    display: inline-flex;
    align-items: center;
    background-color: var(--bg-well);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 1px;
    gap: 1px;
  }

  .seg-btn {
    height: 24px;
    padding: 0 8px;
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.03em;
    color: var(--text-secondary);
    border-radius: 1px;
  }

  .seg-btn:hover:not(:disabled) {
    color: var(--text-primary);
    background-color: var(--bg-raised);
  }

  .seg-btn.active {
    color: var(--text-primary);
    background-color: var(--accent-dim);
    border-color: var(--accent-border);
  }

  .tb-btn {
    height: 26px;
    padding: 0 6px;
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.03em;
    color: var(--text-secondary);
    background-color: var(--bg-raised);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    white-space: nowrap;
  }

  .tb-btn:hover:not(:disabled) {
    color: var(--text-primary);
    background-color: var(--bg-raised-hover);
    border-color: var(--border-strong);
  }

  .tb-btn.active {
    color: var(--text-primary);
    background-color: var(--accent-dim);
    border-color: var(--accent);
  }

  .open-btn {
    color: var(--text-primary);
  }

  .icon-btn {
    width: 26px;
    height: 26px;
    color: var(--text-secondary);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    flex-shrink: 0;
  }

  .icon-btn:hover {
    color: var(--text-primary);
    background-color: var(--bg-raised);
    border-color: var(--border);
  }

  .icon-btn.active {
    color: var(--text-primary);
    background-color: var(--bg-raised);
    border-color: var(--border);
  }

  .mcp-indicator {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 7px;
    background-color: var(--bg-well);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    flex-shrink: 0;
  }

  .mcp-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background-color: var(--text-muted);
  }

  .mcp-dot.connected {
    background-color: var(--status-ok);
  }

  .mcp-dot.connecting {
    background-color: var(--status-warn);
  }

  .mcp-label {
    font-size: 10.5px;
    font-weight: 500;
    color: var(--text-secondary);
    letter-spacing: 0.04em;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
  }

  @media (max-width: 1120px) {
    .board-dims,
    .search-trigger .kbd {
      display: none;
    }
  }
</style>
