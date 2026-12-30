<script lang="ts">
  /**
   * Dropzone.svelte — Inline Workbench Start State
   *
   * Renders cleanly inside the drafting canvas area when no PCB is loaded.
   * Deliberately restrained instrument layout (never a marketing hero):
   * drag-and-drop `.brd` / `.zip` file target, local file picker, synthetic
   * reference motherboard loader (`POST /api/load-demo`), and concise keyboard
   * shortcut reference for bench operation.
   */

  import { iconSvg } from '../lib/icons';

  interface Props {
    isLoading: boolean;
    errorMessage: string | null;
    onFileSelected: (file: File) => void;
    onLoadDemo: () => void;
  }

  let { isLoading, errorMessage, onFileSelected, onLoadDemo }: Props = $props();

  let dragActive = $state(false);
  let fileInputEl: HTMLInputElement | undefined = $state();

  function handleDragOver(e: DragEvent): void {
    e.preventDefault();
    dragActive = true;
  }

  function handleDragLeave(e: DragEvent): void {
    e.preventDefault();
    dragActive = false;
  }

  function handleDrop(e: DragEvent): void {
    e.preventDefault();
    dragActive = false;
    const file = e.dataTransfer?.files?.[0];
    if (file) {
      onFileSelected(file);
    }
  }

  function handleFileChange(e: Event): void {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) {
      onFileSelected(file);
    }
    input.value = '';
  }

  const SHORTCUTS: Array<{ key: string; action: string }> = [
    { key: 'F', action: 'Flip TOP / BOTTOM (Mirrored)' },
    { key: 'S', action: 'Toggle Split View' },
    { key: 'Ctrl+K', action: 'Search Components & Nets' },
    { key: 'M', action: 'Pad-to-Pad Measure Caliper' },
    { key: 'H', action: 'Solo Active Net (12% dim)' },
    { key: 'R', action: 'Reset / Fit Board' },
    { key: '1–9', action: 'Toggle Copper Stackup Layers' },
    { key: 'Esc', action: 'Clear Tool / Selection' },
  ];
</script>

<div class="dropzone-stage">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class={['bench-frame', dragActive && 'drag-active']}
    ondragover={handleDragOver}
    ondragleave={handleDragLeave}
    ondrop={handleDrop}
  >
    <div class="frame-header">
      <span class="frame-mark">{@html iconSvg('logo', 20)}</span>
      <div class="frame-titles">
        <h1 class="title mono">E.I.S.L.E.R.</h1>
        <p class="subtitle">Read-Only PCB &amp; Motherboard Layout Reader</p>
      </div>
    </div>

    <div class="drop-well">
      <span class="upload-ico">{@html iconSvg('upload', 20)}</span>
      <p class="drop-prompt">
        Drop a <span class="mono">.brd</span> board layout or <span class="mono">.zip</span> project archive here
      </p>
      <p class="drop-sub">Parsed locally in Rust — files never leave your machine</p>

      <div class="action-buttons">
        <button
          type="button"
          class="btn-primary"
          disabled={isLoading}
          onclick={() => fileInputEl?.click()}
        >
          {@html iconSvg('open', 14)}
          <span>{isLoading ? 'Parsing Board...' : 'Open Board File'}</span>
        </button>

        <button
          type="button"
          class="btn-secondary"
          disabled={isLoading}
          onclick={onLoadDemo}
        >
          {@html iconSvg('board', 14)}
          <span>Load Reference Motherboard (Atlas-M1)</span>
        </button>
      </div>

      <input
        bind:this={fileInputEl}
        type="file"
        accept=".brd,.zip"
        class="sr-only"
        onchange={handleFileChange}
      />

      {#if errorMessage}
        <div class="error-box mono" role="alert">{errorMessage}</div>
      {/if}
    </div>

    <div class="shortcuts-panel">
      <div class="shortcuts-title mono">BENCH KEYBOARD CONTROLS</div>
      <div class="shortcuts-grid">
        {#each SHORTCUTS as sc (sc.key)}
          <div class="shortcut-item">
            <span class="kbd">{sc.key}</span>
            <span class="sc-label">{sc.action}</span>
          </div>
        {/each}
      </div>
    </div>

    <div class="frame-foot mono">
      100% local &amp; offline · zero accounts · zero telemetry · independent clean-room viewer
    </div>
  </div>
</div>

<style>
  .dropzone-stage {
    position: absolute;
    inset: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    pointer-events: auto;
  }

  .bench-frame {
    width: min(560px, 100%);
    background-color: var(--bg-panel);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .bench-frame.drag-active {
    border-color: var(--accent);
    background-color: #171c21;
  }

  .frame-header {
    padding: 14px 16px;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .frame-mark {
    color: var(--accent);
    display: inline-flex;
  }

  .frame-titles {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .title {
    margin: 0;
    font-size: 13.5px;
    font-weight: 600;
    letter-spacing: 0.08em;
    color: var(--text-primary);
  }

  .subtitle {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .drop-well {
    margin: 14px 16px;
    padding: 22px 16px;
    background-color: var(--bg-well);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-sm);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 6px;
  }

  .bench-frame.drag-active .drop-well {
    border-color: var(--accent);
    background-color: rgba(217, 130, 43, 0.06);
  }

  .upload-ico {
    color: var(--text-secondary);
    margin-bottom: 2px;
  }

  .drop-prompt {
    margin: 0;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .drop-sub {
    margin: 0;
    font-size: 11px;
    color: var(--text-muted);
  }

  .action-buttons {
    margin-top: 12px;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }

  .btn-primary {
    height: 30px;
    padding: 0 13px;
    font-size: 11.5px;
    font-weight: 600;
    color: #0d1012;
    background-color: var(--accent);
    border: 1px solid var(--accent);
  }

  .btn-primary:hover:not(:disabled) {
    background-color: var(--accent-hover);
    border-color: var(--accent-hover);
  }

  .btn-secondary {
    height: 30px;
    padding: 0 12px;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-primary);
    background-color: var(--bg-raised);
    border: 1px solid var(--border-strong);
  }

  .btn-secondary:hover:not(:disabled) {
    background-color: var(--bg-raised-hover);
    border-color: var(--text-muted);
  }

  .error-box {
    margin-top: 10px;
    width: 100%;
    padding: 7px 10px;
    font-size: 11px;
    color: #f0a1a1;
    background-color: rgba(204, 92, 92, 0.14);
    border: 1px solid rgba(204, 92, 92, 0.45);
    text-align: left;
  }

  .shortcuts-panel {
    padding: 12px 16px 14px;
    border-top: 1px solid var(--border);
  }

  .shortcuts-title {
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.07em;
    color: var(--text-muted);
    margin-bottom: 8px;
  }

  .shortcuts-grid {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 6px 14px;
  }

  .shortcut-item {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .sc-label {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .frame-foot {
    padding: 8px 16px;
    border-top: 1px solid var(--border);
    background-color: var(--bg-well);
    font-size: 10px;
    color: var(--text-muted);
    text-align: center;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
  }
</style>
