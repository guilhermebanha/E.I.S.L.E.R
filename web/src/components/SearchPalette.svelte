<script lang="ts">
  /**
   * SearchPalette.svelte — Keyboard-First Command Palette (`Ctrl+K`)
   *
   * Queries `/api/search/components` and `/api/search/nets` in parallel with a short
   * debounce (falling back to instant client-side filtering over the loaded board
   * if a request is aborted). Supports ArrowUp / ArrowDown / Enter / Escape navigation.
   */

  import { tick } from 'svelte';
  import { searchComponents, searchNets } from '../lib/api';
  import { iconSvg } from '../lib/icons';
  import type { ComponentHit, NetSummary, RenderPayload } from '../lib/types';

  type SearchScope = 'all' | 'components' | 'nets';

  type PaletteItem =
    | { kind: 'component'; data: ComponentHit }
    | { kind: 'net'; data: NetSummary };

  interface Props {
    open: boolean;
    board: RenderPayload | null;
    onClose: () => void;
    onSelectComponent: (hit: ComponentHit) => void;
    onSelectNet: (net: NetSummary) => void;
  }

  let { open, board, onClose, onSelectComponent, onSelectNet }: Props = $props();

  let query = $state('');
  let scope = $state<SearchScope>('all');
  let compResults = $state<ComponentHit[]>([]);
  let netResults = $state<NetSummary[]>([]);
  let loading = $state(false);
  let activeIndex = $state(0);
  let inputEl: HTMLInputElement | undefined = $state();

  let debounceTimer: number | null = null;
  let requestSeq = 0;

  /** Unified flat list rendered in the palette for deterministic arrow-key traversal. */
  const flatItems = $derived.by((): PaletteItem[] => {
    const out: PaletteItem[] = [];
    if (scope === 'all' || scope === 'components') {
      for (const c of compResults) {
        out.push({ kind: 'component', data: c });
      }
    }
    if (scope === 'all' || scope === 'nets') {
      for (const n of netResults) {
        out.push({ kind: 'net', data: n });
      }
    }
    return out;
  });

  // Focus input and run initial suggestions whenever the palette opens.
  $effect(() => {
    if (open) {
      query = '';
      scope = 'all';
      activeIndex = 0;
      void tick().then(() => inputEl?.focus());
      runSearch('');
    } else if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
      debounceTimer = null;
    }
  });

  // Clamp selection index whenever results change.
  $effect(() => {
    if (activeIndex >= flatItems.length) {
      activeIndex = Math.max(0, flatItems.length - 1);
    }
  });

  function scheduleSearch(q: string): void {
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
    }
    debounceTimer = window.setTimeout(() => {
      debounceTimer = null;
      runSearch(q);
    }, 75);
  }

  async function runSearch(q: string): Promise<void> {
    if (!board) return;
    const seq = ++requestSeq;
    loading = true;
    try {
      const [comps, nets] = await Promise.all([
        searchComponents(q, 25),
        searchNets(q, 25),
      ]);
      if (seq !== requestSeq) return;
      compResults = comps;
      netResults = nets;
      activeIndex = 0;
    } catch {
      // Fallback to local in-memory scan over the loaded RenderPayload if offline/interrupted.
      if (seq !== requestSeq) return;
      const upper = q.trim().toUpperCase();
      compResults = board.components
        .filter(
          (c) =>
            !upper ||
            c.refdes.toUpperCase().includes(upper) ||
            c.part_value.toUpperCase().includes(upper) ||
            c.footprint.toUpperCase().includes(upper),
        )
        .slice(0, 25)
        .map((c) => ({
          refdes: c.refdes,
          part_value: c.part_value,
          footprint: c.footprint,
          side: c.side,
          x_mm: c.x,
          y_mm: c.y,
          rotation_deg: c.rotation_deg,
          pin_count: c.pad_indices.length,
        }));
      netResults = [];
    } finally {
      if (seq === requestSeq) {
        loading = false;
      }
    }
  }

  function commitSelection(item: PaletteItem): void {
    if (item.kind === 'component') {
      onSelectComponent(item.data);
    } else {
      onSelectNet(item.data);
    }
    onClose();
  }

  function handleKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (flatItems.length > 0) {
        activeIndex = (activeIndex + 1) % flatItems.length;
      }
      return;
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (flatItems.length > 0) {
        activeIndex = (activeIndex - 1 + flatItems.length) % flatItems.length;
      }
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      const target = flatItems[activeIndex];
      if (target) {
        commitSelection(target);
      }
    }
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="palette-scrim" onclick={onClose}>
    <div
      class="palette-box"
      role="dialog"
      tabindex="-1"
      aria-modal="true"
      aria-label="Search Components and Nets"
      onclick={(e) => e.stopPropagation()}
    >
      <div class="search-row">
        <span class="search-ico">{@html iconSvg('search', 15)}</span>
        <input
          bind:this={inputEl}
          type="text"
          class="palette-input mono"
          placeholder="Jump to RefDes, part value, footprint, or net name..."
          value={query}
          oninput={(e) => {
            query = (e.currentTarget as HTMLInputElement).value;
            scheduleSearch(query);
          }}
          onkeydown={handleKeydown}
        />
        <span class="kbd">Esc</span>
      </div>

      <div class="scope-bar">
        <div class="scope-tabs">
          <button
            type="button"
            class={['scope-btn', scope === 'all' && 'active']}
            onclick={() => (scope = 'all')}
          >
            All <span class="mono">({compResults.length + netResults.length})</span>
          </button>
          <button
            type="button"
            class={['scope-btn', scope === 'components' && 'active']}
            onclick={() => (scope = 'components')}
          >
            Components <span class="mono">({compResults.length})</span>
          </button>
          <button
            type="button"
            class={['scope-btn', scope === 'nets' && 'active']}
            onclick={() => (scope = 'nets')}
          >
            Nets <span class="mono">({netResults.length})</span>
          </button>
        </div>
        {#if loading}
          <span class="status-hint mono">Querying...</span>
        {/if}
      </div>

      <div class="results-list" role="listbox">
        {#if flatItems.length === 0}
          <div class="empty-msg">
            {loading ? 'Searching board index...' : 'No matching components or electrical nets.'}
          </div>
        {:else}
          {#each flatItems as item, idx (item.kind === 'component' ? `c:${item.data.refdes}` : `n:${item.data.name}`)}
            <button
              type="button"
              role="option"
              aria-selected={idx === activeIndex}
              class={['result-row', idx === activeIndex && 'selected']}
              onmouseenter={() => (activeIndex = idx)}
              onclick={() => commitSelection(item)}
            >
              {#if item.kind === 'component'}
                <span class="kind-tag mono">PART</span>
                <span class="primary mono">{item.data.refdes}</span>
                <span class="secondary truncate">
                  {item.data.part_value || item.data.footprint}
                </span>
                <span class="meta mono">{item.data.pin_count}p</span>
                <span
                  class={['side-tag', item.data.side === 'TOP' ? 'top' : 'bottom']}
                >
                  {item.data.side === 'TOP' ? 'TOP' : 'BOT'}
                </span>
              {:else}
                <span class="kind-tag net mono">NET</span>
                <span class="primary net-name mono truncate">{item.data.name}</span>
                <span class="meta mono">
                  {item.data.pad_count} pads · {item.data.via_count} vias
                </span>
              {/if}
            </button>
          {/each}
        {/if}
      </div>

      <div class="palette-foot">
        <span><span class="kbd">↑</span> <span class="kbd">↓</span> Navigate</span>
        <span><span class="kbd">Enter</span> Center &amp; Highlight</span>
        <span><span class="kbd">Esc</span> Close</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .palette-scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    background-color: rgba(8, 10, 12, 0.72);
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 72px;
  }

  .palette-box {
    width: min(580px, calc(100vw - 32px));
    background-color: var(--bg-panel);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .search-row {
    height: 42px;
    padding: 0 12px;
    display: flex;
    align-items: center;
    gap: 8px;
    border-bottom: 1px solid var(--border);
    background-color: var(--bg-well);
  }

  .search-ico {
    color: var(--accent);
    display: inline-flex;
  }

  .palette-input {
    flex: 1 1 auto;
    height: 30px;
    border: none;
    background: transparent;
    padding: 0;
    font-size: 12.5px;
    color: var(--text-primary);
  }

  .palette-input:focus {
    outline: none;
    border: none;
  }

  .scope-bar {
    height: 30px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .scope-tabs {
    display: inline-flex;
    gap: 4px;
  }

  .scope-btn {
    height: 20px;
    padding: 0 7px;
    font-size: 10.5px;
    color: var(--text-secondary);
    border: 1px solid transparent;
  }

  .scope-btn:hover {
    color: var(--text-primary);
  }

  .scope-btn.active {
    color: var(--text-primary);
    background-color: var(--accent-dim);
    border-color: var(--accent-border);
  }

  .status-hint {
    font-size: 10px;
    color: var(--text-muted);
  }

  .results-list {
    max-height: 340px;
    overflow-y: auto;
    background-color: var(--bg-well);
  }

  .empty-msg {
    padding: 22px 14px;
    font-size: 11.5px;
    color: var(--text-muted);
    text-align: center;
  }

  .result-row {
    width: 100%;
    height: 30px;
    padding: 0 12px;
    justify-content: flex-start;
    gap: 8px;
    border-radius: 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .result-row.selected {
    background-color: var(--bg-raised);
    border-left: 2px solid var(--accent);
    padding-left: 10px;
  }

  .kind-tag {
    font-size: 9.5px;
    font-weight: 600;
    padding: 1px 4px;
    border: 1px solid var(--border-strong);
    color: var(--text-secondary);
    width: 38px;
    text-align: center;
    flex-shrink: 0;
  }

  .kind-tag.net {
    color: var(--accent);
    border-color: var(--accent-border);
  }

  .primary {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    min-width: 64px;
    text-align: left;
  }

  .primary.net-name {
    flex: 1 1 auto;
    color: var(--accent);
  }

  .secondary {
    flex: 1 1 auto;
    font-size: 11.5px;
    color: var(--text-secondary);
    text-align: left;
  }

  .meta {
    font-size: 10.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .palette-foot {
    height: 26px;
    padding: 0 12px;
    border-top: 1px solid var(--border);
    background-color: var(--bg-panel);
    display: flex;
    align-items: center;
    gap: 14px;
    font-size: 10.5px;
    color: var(--text-muted);
  }
</style>
