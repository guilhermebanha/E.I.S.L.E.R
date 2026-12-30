<script lang="ts">
  /**
   * VisibilityPane.svelte — Collapsible Left Rail (264px)
   *
   * Controls:
   * 1. Quick Bench Presets (flat 2x3 segmented matrix: Bench, Top Only, Bottom Only,
   *    Power & Vias, Copper Trace, Minimal).
   * 2. Geometry & Annotation Feature Toggles with drafting swatch & opacity slider.
   * 3. Dynamic Copper Layers populated directly from `board.summary.layers` with
   *    `[1]`..`[9]` keyboard shortcut badges, plane indicator, color swatch, and opacity.
   */

  import { iconSvg } from '../lib/icons';
  import {
    FEATURE_ORDER,
    VISIBILITY_PRESETS,
    type FeatureKey,
    type PresetId,
    type VisibilityState,
  } from '../canvas/visibility';

  interface Props {
    visibility: VisibilityState;
    hasBoard: boolean;
    onApplyPreset: (preset: PresetId) => void;
    onToggleFeature: (key: FeatureKey) => void;
    onFeatureOpacity: (key: FeatureKey, opacity: number) => void;
    onToggleCopperLayer: (layerIndex: number) => void;
    onCopperLayerOpacity: (layerIndex: number, opacity: number) => void;
    onBatchCopperLayers: (mode: 'all' | 'outer' | 'none') => void;
  }

  let {
    visibility,
    hasBoard,
    onApplyPreset,
    onToggleFeature,
    onFeatureOpacity,
    onToggleCopperLayer,
    onCopperLayerOpacity,
    onBatchCopperLayers,
  }: Props = $props();

  const enabledLayerCount = $derived(visibility.copperLayers.filter((l) => l.enabled).length);
  const featureItems = $derived(FEATURE_ORDER.map((k) => visibility.features[k]));
</script>

<aside class="visibility-pane" aria-label="Layer and Feature Visibility">
  <div class="pane-header">
    <span class="pane-title">
      {@html iconSvg('layers', 13)}
      <span>VISIBILITY</span>
    </span>
    <button
      type="button"
      class="mini-action"
      disabled={!hasBoard}
      onclick={() => onApplyPreset('bench')}
      title="Reset to default Bench visibility"
    >
      {@html iconSvg('reset', 12)}
      <span>Reset</span>
    </button>
  </div>

  <div class="pane-scroll">
    <!-- Quick Bench Presets -->
    <section class="section">
      <div class="section-head">
        <span class="section-label">PRESETS</span>
      </div>
      <div class="preset-grid">
        {#each VISIBILITY_PRESETS as preset (preset.id)}
          <button
            type="button"
            class={['preset-btn', visibility.activePreset === preset.id && 'active']}
            disabled={!hasBoard}
            title={preset.description}
            onclick={() => onApplyPreset(preset.id)}
          >
            {preset.label}
          </button>
        {/each}
      </div>
    </section>

    <!-- Feature Class Toggles -->
    <section class="section">
      <div class="section-head">
        <span class="section-label">FEATURES</span>
        <span class="section-meta mono">OPACITY</span>
      </div>

      <div class="toggle-list">
        {#each featureItems as item (item.key)}
          <div class={['toggle-row', !item.enabled && 'disabled']}>
            <button
              type="button"
              class="check-hit"
              disabled={!hasBoard}
              onclick={() => onToggleFeature(item.key)}
              aria-pressed={item.enabled}
              title={`Toggle ${item.label}`}
            >
              <span class={['checkbox', item.enabled && 'checked']}>
                {#if item.enabled}
                  {@html iconSvg('check', 10)}
                {/if}
              </span>
              <span class="swatch" style:background-color={item.color}></span>
              <span class="row-label truncate">{item.label}</span>
            </button>

            <div class="opacity-ctrl">
              <input
                type="range"
                class="cad-slider"
                min="0.1"
                max="1"
                step="0.05"
                disabled={!hasBoard || !item.enabled}
                value={item.opacity}
                aria-label={`${item.label} opacity`}
                oninput={(e) =>
                  onFeatureOpacity(item.key, Number((e.currentTarget as HTMLInputElement).value))}
              />
              <span class="opacity-val mono">{Math.round(item.opacity * 100)}</span>
            </div>
          </div>
        {/each}
      </div>
    </section>

    <!-- Dynamically Discovered Copper Stackup Layers -->
    <section class="section">
      <div class="section-head">
        <span class="section-label">
          COPPER LAYERS
          {#if visibility.copperLayers.length > 0}
            <span class="count mono">({enabledLayerCount}/{visibility.copperLayers.length})</span>
          {/if}
        </span>

        {#if visibility.copperLayers.length > 0}
          <div class="batch-btns">
            <button type="button" class="batch-btn" onclick={() => onBatchCopperLayers('all')}>
              All
            </button>
            <button type="button" class="batch-btn" onclick={() => onBatchCopperLayers('outer')}>
              Outer
            </button>
            <button type="button" class="batch-btn" onclick={() => onBatchCopperLayers('none')}>
              None
            </button>
          </div>
        {/if}
      </div>

      {#if visibility.copperLayers.length === 0}
        <div class="empty-layers">
          {hasBoard ? 'No copper layers decoded' : 'Load a board to inspect stackup'}
        </div>
      {:else}
        <div class="toggle-list">
          {#each visibility.copperLayers as layer, i (layer.index)}
            <div class={['toggle-row', !layer.enabled && 'disabled']}>
              <button
                type="button"
                class="check-hit"
                onclick={() => onToggleCopperLayer(layer.index)}
                aria-pressed={layer.enabled}
                title={`Layer ${layer.index + 1}: ${layer.name}${i < 9 ? ` (Shortcut ${i + 1})` : ''}`}
              >
                <span class={['checkbox', layer.enabled && 'checked']}>
                  {#if layer.enabled}
                    {@html iconSvg('check', 10)}
                  {/if}
                </span>
                {#if i < 9}
                  <span class="kbd layer-kbd">{i + 1}</span>
                {:else}
                  <span class="layer-idx mono">{i + 1}</span>
                {/if}
                <span class="swatch" style:background-color={layer.color}></span>
                <span class="row-label mono truncate">{layer.name}</span>
                {#if layer.isPlane}
                  <span class="plane-tag mono" title="Power / Ground Plane">PLN</span>
                {/if}
              </button>

              <div class="opacity-ctrl">
                <input
                  type="range"
                  class="cad-slider"
                  min="0.1"
                  max="1"
                  step="0.05"
                  disabled={!layer.enabled}
                  value={layer.opacity}
                  aria-label={`${layer.name} layer opacity`}
                  oninput={(e) =>
                    onCopperLayerOpacity(
                      layer.index,
                      Number((e.currentTarget as HTMLInputElement).value),
                    )}
                />
                <span class="opacity-val mono">{Math.round(layer.opacity * 100)}</span>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  </div>
</aside>

<style>
  .visibility-pane {
    width: var(--left-pane-w);
    min-width: var(--left-pane-w);
    background-color: var(--bg-panel);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .pane-header {
    height: 32px;
    min-height: 32px;
    padding: 0 10px;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .pane-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.08em;
    color: var(--text-secondary);
  }

  .mini-action {
    height: 20px;
    padding: 0 6px;
    font-size: 11px;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    background-color: var(--bg-raised);
  }

  .mini-action:hover:not(:disabled) {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .pane-scroll {
    flex: 1 1 auto;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .section {
    padding: 10px;
    border-bottom: 1px solid var(--border);
  }

  .section:last-child {
    border-bottom: none;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 7px;
  }

  .section-label {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.07em;
    color: var(--text-muted);
  }

  .section-meta {
    font-size: 9.5px;
    letter-spacing: 0.06em;
    color: var(--text-muted);
  }

  .count {
    color: var(--text-secondary);
    margin-left: 3px;
  }

  .preset-grid {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 4px;
  }

  .preset-btn {
    height: 25px;
    padding: 0 6px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-secondary);
    background-color: var(--bg-well);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  .preset-btn:hover:not(:disabled) {
    color: var(--text-primary);
    background-color: var(--bg-raised);
    border-color: var(--border-strong);
  }

  .preset-btn.active {
    color: var(--text-primary);
    background-color: var(--accent-dim);
    border-color: var(--accent);
  }

  .toggle-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .toggle-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    height: 24px;
    padding: 0 3px;
    border-radius: var(--radius-sm);
  }

  .toggle-row:hover {
    background-color: var(--bg-raised);
  }

  .toggle-row.disabled .row-label {
    color: var(--text-muted);
  }

  .check-hit {
    flex: 1 1 auto;
    min-width: 0;
    height: 22px;
    justify-content: flex-start;
    gap: 6px;
    padding: 0 2px;
    text-align: left;
  }

  .checkbox {
    width: 13px;
    height: 13px;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background-color: var(--bg-well);
    border: 1px solid var(--border-strong);
    border-radius: 2px;
    color: var(--bg-canvas);
  }

  .checkbox.checked {
    background-color: var(--accent);
    border-color: var(--accent);
  }

  .swatch {
    width: 8px;
    height: 8px;
    flex-shrink: 0;
    border-radius: 1px;
    border: 1px solid rgba(255, 255, 255, 0.14);
  }

  .row-label {
    font-size: 11.5px;
    color: var(--text-primary);
  }

  .layer-kbd {
    min-width: 15px;
    height: 15px;
    font-size: 9.5px;
    padding: 0 3px;
    flex-shrink: 0;
  }

  .layer-idx {
    font-size: 9.5px;
    color: var(--text-muted);
    min-width: 15px;
    text-align: center;
    flex-shrink: 0;
  }

  .plane-tag {
    font-size: 9px;
    color: var(--text-muted);
    border: 1px solid var(--border);
    padding: 0 3px;
    line-height: 13px;
    border-radius: 2px;
    flex-shrink: 0;
  }

  .opacity-ctrl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .opacity-val {
    width: 22px;
    text-align: right;
    font-size: 10px;
    color: var(--text-muted);
  }

  .batch-btns {
    display: inline-flex;
    gap: 3px;
  }

  .batch-btn {
    height: 18px;
    padding: 0 5px;
    font-size: 10px;
    color: var(--text-secondary);
    background-color: var(--bg-well);
    border: 1px solid var(--border);
  }

  .batch-btn:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .empty-layers {
    font-size: 11px;
    color: var(--text-muted);
    padding: 8px 4px;
  }
</style>
