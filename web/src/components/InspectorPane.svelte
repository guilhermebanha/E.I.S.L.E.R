<script lang="ts">
  /**
   * InspectorPane.svelte — Collapsible Right Rail (304px)
   *
   * Three bench-focused inspection tabs:
   * - Component: RefDes dossier, part value, footprint, coordinates, quick actions
   *   (Center, Flip Side, Nearby 5mm proximity list), and dense tabular Pinout Table.
   * - Net: Electrical rail totals (Pads / Vias / Tracks / Pours), Solo Net (H) isolation,
   *   and categorized Net Members (ICs, MOSFETs, Inductors, Jumpers, Resistors, Caps)
   *   from `/api/net/{net}?group_by_type=true`.
   * - Power: Heuristic power landmarks browser from `/api/power-landmarks` (Inductors,
   *   Sense Resistors, Jumpers / 0-Ohm Links, High-Fanout Power Rails).
   */

  import { iconSvg } from '../lib/icons';
  import type {
    BoardSide,
    ComponentDetails,
    ComponentHit,
    InspectorTab,
    NetDetails,
    PowerLandmarksReport,
  } from '../lib/types';

  interface Props {
    activeTab: InspectorTab;
    hasBoard: boolean;
    componentDetails: ComponentDetails | null;
    componentLoading: boolean;
    nearbyOpen: boolean;
    nearbyLoading: boolean;
    nearbyHits: ComponentHit[];
    netDetails: NetDetails | null;
    netLoading: boolean;
    soloNet: boolean;
    powerLandmarks: PowerLandmarksReport | null;
    powerLoading: boolean;
    onTabChange: (tab: InspectorTab) => void;
    onCenterComponent: (refdes: string) => void;
    onFlipToSide: (side: BoardSide) => void;
    onToggleNearby: () => void;
    onSelectComponent: (refdes: string, focus?: boolean) => void;
    onSelectNet: (netName: string) => void;
    onClearNet: () => void;
    onToggleSoloNet: () => void;
    onHoverPin: (refdes: string | null, pinNumber: string | null) => void;
    onFocusEndpoint: (refdes: string, side: BoardSide, x: number, y: number) => void;
  }

  let {
    activeTab,
    hasBoard,
    componentDetails,
    componentLoading,
    nearbyOpen,
    nearbyLoading,
    nearbyHits,
    netDetails,
    netLoading,
    soloNet,
    powerLandmarks,
    powerLoading,
    onTabChange,
    onCenterComponent,
    onFlipToSide,
    onToggleNearby,
    onSelectComponent,
    onSelectNet,
    onClearNet,
    onToggleSoloNet,
    onHoverPin,
    onFocusEndpoint,
  }: Props = $props();

  let pinFilter = $state('');
  let netMemberFilter = $state('');
  let powerFilter = $state('');
  let copiedText = $state<string | null>(null);
  let collapsedCategories = $state<Record<string, boolean>>({});

  /** Copies RefDes or Net Name to the local clipboard for bench notes. */
  async function copyValue(value: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(value);
      copiedText = value;
      window.setTimeout(() => {
        if (copiedText === value) copiedText = null;
      }, 1200);
    } catch {
      // Clipboard API may be unavailable on non-HTTPS origins; fail silently.
    }
  }

  function toggleCategory(cat: string): void {
    collapsedCategories = {
      ...collapsedCategories,
      [cat]: !collapsedCategories[cat],
    };
  }

  const filteredPins = $derived.by(() => {
    if (!componentDetails) return [];
    const q = pinFilter.trim().toLowerCase();
    if (!q) return componentDetails.pins;
    return componentDetails.pins.filter(
      (p) =>
        p.pin_number.toLowerCase().includes(q) ||
        (p.net_name && p.net_name.toLowerCase().includes(q)),
    );
  });

  const filteredNetGroups = $derived.by(() => {
    if (!netDetails) return [];
    const groups = netDetails.grouped ?? [
      { category: 'All Connected Pins', pins: netDetails.pins },
    ];
    const q = netMemberFilter.trim().toLowerCase();
    if (!q) return groups;
    return groups
      .map((g) => ({
        category: g.category,
        pins: g.pins.filter(
          (p) =>
            p.component_refdes.toLowerCase().includes(q) ||
            p.part_value.toLowerCase().includes(q) ||
            p.pin_number.toLowerCase().includes(q),
        ),
      }))
      .filter((g) => g.pins.length > 0);
  });

  const filteredPower = $derived.by(() => {
    if (!powerLandmarks) return null;
    const q = powerFilter.trim().toLowerCase();
    if (!q) return powerLandmarks;
    const matchLandmark = (l: {
      refdes: string;
      part_value: string;
      footprint: string;
      connected_nets: string[];
    }) =>
      l.refdes.toLowerCase().includes(q) ||
      l.part_value.toLowerCase().includes(q) ||
      l.footprint.toLowerCase().includes(q) ||
      l.connected_nets.some((n) => n.toLowerCase().includes(q));

    return {
      inductors: powerLandmarks.inductors.filter(matchLandmark),
      sense_resistors: powerLandmarks.sense_resistors.filter(matchLandmark),
      jumpers_and_zero_ohm: powerLandmarks.jumpers_and_zero_ohm.filter(matchLandmark),
      high_fanout_power_nets: powerLandmarks.high_fanout_power_nets.filter((n) =>
        n.name.toLowerCase().includes(q),
      ),
    };
  });
</script>

<aside class="inspector-pane" aria-label="Component, Net, and Power Inspector">
  <!-- Crisp Flat Tab Header -->
  <div class="tab-bar" role="tablist">
    <button
      type="button"
      role="tab"
      class={['tab-btn', activeTab === 'component' && 'active']}
      aria-selected={activeTab === 'component'}
      onclick={() => onTabChange('component')}
    >
      {@html iconSvg('chip', 13)}
      <span>Component</span>
    </button>
    <button
      type="button"
      role="tab"
      class={['tab-btn', activeTab === 'net' && 'active']}
      aria-selected={activeTab === 'net'}
      onclick={() => onTabChange('net')}
    >
      {@html iconSvg('net', 13)}
      <span>Net</span>
    </button>
    <button
      type="button"
      role="tab"
      class={['tab-btn', activeTab === 'power' && 'active']}
      aria-selected={activeTab === 'power'}
      onclick={() => onTabChange('power')}
    >
      {@html iconSvg('power', 13)}
      <span>Power</span>
    </button>
  </div>

  <!-- Tab Body -->
  <div class="tab-body">
    {#if !hasBoard}
      <div class="empty-state">
        <p class="empty-title">Inspector Ready</p>
        <p class="empty-copy">
          Open a `.brd` or `.zip` board file to inspect pinouts, trace nets, and browse power rails.
        </p>
      </div>
    {:else if activeTab === 'component'}
      {#if componentLoading}
        <div class="empty-state"><p class="empty-copy mono">Loading component dossier...</p></div>
      {:else if !componentDetails}
        <div class="empty-state">
          <p class="empty-title">No Component Selected</p>
          <p class="empty-copy">
            Click any component or pad on the viewport, or press <span class="kbd">Ctrl+K</span> to jump by RefDes.
          </p>
        </div>
      {:else}
        <div class="comp-view">
          <!-- Component Dossier Header -->
          <div class="dossier-head">
            <div class="dossier-title-row">
              <div class="dossier-id">
                <span class="refdes mono selectable">{componentDetails.refdes}</span>
                <button
                  type="button"
                  class="copy-btn"
                  onclick={() => copyValue(componentDetails.refdes)}
                  title="Copy RefDes"
                >
                  {@html iconSvg(copiedText === componentDetails.refdes ? 'check' : 'copy', 12)}
                </button>
              </div>
              <span
                class={['side-tag', componentDetails.side === 'TOP' ? 'top' : 'bottom']}
              >
                {componentDetails.side}
              </span>
            </div>

            <div class="dossier-sub selectable">
              <div class="part-val truncate" title={componentDetails.part_value}>
                {componentDetails.part_value || '—'}
              </div>
              <div class="footprint mono truncate" title={componentDetails.footprint}>
                {componentDetails.footprint || componentDetails.device_name || '—'}
              </div>
            </div>

            <!-- Telemetry Metrics Strip -->
            <div class="metric-grid mono">
              <div class="metric-cell">
                <span class="metric-k">X</span>
                <span class="metric-v">{componentDetails.x_mm.toFixed(2)} mm</span>
              </div>
              <div class="metric-cell">
                <span class="metric-k">Y</span>
                <span class="metric-v">{componentDetails.y_mm.toFixed(2)} mm</span>
              </div>
              <div class="metric-cell">
                <span class="metric-k">ROT</span>
                <span class="metric-v">{componentDetails.rotation_deg.toFixed(1)}°</span>
              </div>
              <div class="metric-cell">
                <span class="metric-k">PINS</span>
                <span class="metric-v">{componentDetails.pins.length}</span>
              </div>
            </div>

            <!-- Quick Actions -->
            <div class="action-row">
              <button
                type="button"
                class="act-btn"
                onclick={() => onCenterComponent(componentDetails.refdes)}
                title="Center and zoom on component"
              >
                {@html iconSvg('crosshair', 12)}
                <span>Center</span>
              </button>
              <button
                type="button"
                class="act-btn"
                onclick={() =>
                  onFlipToSide(componentDetails.side === 'TOP' ? 'BOTTOM' : 'TOP')}
                title="Flip to opposite side of board"
              >
                {@html iconSvg('flip', 12)}
                <span>Flip Side</span>
              </button>
              <button
                type="button"
                class={['act-btn', nearbyOpen && 'active']}
                onclick={onToggleNearby}
                title="List components within 5mm radius (both sides)"
              >
                {@html iconSvg('nearby', 12)}
                <span>Nearby 5mm</span>
              </button>
            </div>
          </div>

          <!-- Optional Inline Nearby (5mm) Drawer -->
          {#if nearbyOpen}
            <div class="nearby-drawer">
              <div class="sub-head">
                <span class="mono">NEARBY ≤ 5.0 mm ({nearbyHits.length})</span>
              </div>
              {#if nearbyLoading}
                <div class="sub-empty mono">Querying spatial R-tree...</div>
              {:else if nearbyHits.length === 0}
                <div class="sub-empty">No other components within 5 mm.</div>
              {:else}
                <div class="nearby-list">
                  {#each nearbyHits as hit (hit.refdes)}
                    <button
                      type="button"
                      class="nearby-row"
                      onclick={() => onSelectComponent(hit.refdes, true)}
                    >
                      <span class="mono nearby-ref">{hit.refdes}</span>
                      <span class="nearby-val truncate">{hit.part_value || hit.footprint}</span>
                      <span
                        class={['side-tag', hit.side === 'TOP' ? 'top' : 'bottom']}
                      >
                        {hit.side === 'TOP' ? 'T' : 'B'}
                      </span>
                      <span class="mono nearby-dist">
                        {hit.distance_mm !== undefined ? `${hit.distance_mm.toFixed(1)}` : ''}
                      </span>
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}

          <!-- Dense Tabular Pinout Table -->
          <div class="pinout-section">
            <div class="pinout-bar">
              <span class="section-label mono">PINOUT ({filteredPins.length})</span>
              {#if componentDetails.pins.length > 8}
                <input
                  type="search"
                  class="compact-filter"
                  placeholder="Filter pin / net..."
                  bind:value={pinFilter}
                />
              {/if}
            </div>

            <div class="table-well" role="region" aria-label="Component Pinout" onmouseleave={() => onHoverPin(null, null)}>
              <table class="pin-table">
                <thead>
                  <tr>
                    <th class="col-pin">PIN</th>
                    <th class="col-net">NET</th>
                    <th class="col-type">TYPE</th>
                  </tr>
                </thead>
                <tbody>
                  {#each filteredPins as pin (`${pin.pin_number}-${pin.x_mm}-${pin.y_mm}`)}
                    <tr
                      onmouseenter={() => onHoverPin(componentDetails.refdes, pin.pin_number)}
                    >
                      <td class="col-pin mono">{pin.pin_number}</td>
                      <td class="col-net">
                        {#if pin.net_name}
                          <button
                            type="button"
                            class="net-link mono truncate"
                            title={`Highlight net ${pin.net_name}`}
                            onclick={() => onSelectNet(pin.net_name!)}
                          >
                            {pin.net_name}
                          </button>
                        {:else}
                          <span class="nc-label mono">NC</span>
                        {/if}
                      </td>
                      <td class="col-type mono">{pin.is_through_hole ? 'TH' : 'SMD'}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      {/if}
    {:else if activeTab === 'net'}
      {#if netLoading}
        <div class="empty-state"><p class="empty-copy mono">Tracing electrical net...</p></div>
      {:else if !netDetails}
        <div class="empty-state">
          <p class="empty-title">No Net Highlighted</p>
          <p class="empty-copy">
            Click any connected pad or via on the PCB, or choose a net from a component's pinout table.
          </p>
        </div>
      {:else}
        <div class="net-view">
          <div class="dossier-head">
            <div class="dossier-title-row">
              <div class="dossier-id min-w-0">
                <span class="net-title mono selectable truncate" title={netDetails.name}>
                  {netDetails.name}
                </span>
                <button
                  type="button"
                  class="copy-btn"
                  onclick={() => copyValue(netDetails.name)}
                  title="Copy Net Name"
                >
                  {@html iconSvg(copiedText === netDetails.name ? 'check' : 'copy', 12)}
                </button>
              </div>
              <button type="button" class="mini-clear" onclick={onClearNet} title="Clear net highlight">
                Clear
              </button>
            </div>

            <div class="metric-grid metric-4 mono">
              <div class="metric-cell">
                <span class="metric-k">PADS</span>
                <span class="metric-v">{netDetails.pad_count}</span>
              </div>
              <div class="metric-cell">
                <span class="metric-k">VIAS</span>
                <span class="metric-v">{netDetails.via_count}</span>
              </div>
              <div class="metric-cell">
                <span class="metric-k">TRKS</span>
                <span class="metric-v">{netDetails.track_count}</span>
              </div>
              <div class="metric-cell">
                <span class="metric-k">POURS</span>
                <span class="metric-v">{netDetails.pour_count}</span>
              </div>
            </div>

            <div class="action-row">
              <button
                type="button"
                class={['act-btn', 'full-width', soloNet && 'active']}
                onclick={onToggleSoloNet}
                aria-pressed={soloNet}
              >
                {@html iconSvg('solo', 13)}
                <span>{soloNet ? 'Solo Net Active' : 'Solo Net Mode'}</span>
                <span class="kbd">H</span>
              </button>
            </div>
          </div>

          <div class="filter-strip">
            <input
              type="search"
              class="full-filter"
              placeholder="Filter connected components..."
              bind:value={netMemberFilter}
            />
          </div>

          <div class="members-scroll">
            {#each filteredNetGroups as group (group.category)}
              <div class="member-group">
                <button
                  type="button"
                  class="group-header"
                  onclick={() => toggleCategory(`net:${group.category}`)}
                >
                  <span class="group-left">
                    {@html iconSvg(collapsedCategories[`net:${group.category}`] ? 'chevron-right' : 'chevron-down', 12)}
                    <span>{group.category}</span>
                  </span>
                  <span class="group-count mono">{group.pins.length}</span>
                </button>

                {#if !collapsedCategories[`net:${group.category}`]}
                  <div class="group-list">
                    {#each group.pins as ep (`${ep.component_refdes}-${ep.pin_number}-${ep.x_mm}-${ep.y_mm}`)}
                      <button
                        type="button"
                        class="member-row"
                        onclick={() => onFocusEndpoint(ep.component_refdes, ep.side, ep.x_mm, ep.y_mm)}
                        title={`Jump to ${ep.component_refdes} Pin ${ep.pin_number} (${ep.side})`}
                      >
                        <span class="mono mem-ref">{ep.component_refdes}</span>
                        <span class="mono mem-pin">.{ep.pin_number}</span>
                        <span class="mem-val truncate">{ep.part_value}</span>
                        <span
                          class={['side-tag', ep.side === 'TOP' ? 'top' : 'bottom']}
                        >
                          {ep.side === 'TOP' ? 'T' : 'B'}
                        </span>
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {/if}
    {:else}
      <!-- Power Landmarks Browser Tab -->
      {#if powerLoading}
        <div class="empty-state"><p class="empty-copy mono">Scanning power landmarks...</p></div>
      {:else if !filteredPower}
        <div class="empty-state">
          <p class="empty-title">No Power Landmarks</p>
          <p class="empty-copy">Heuristic power scan data is not available for this board.</p>
        </div>
      {:else}
        <div class="power-view">
          <div class="filter-strip">
            <input
              type="search"
              class="full-filter"
              placeholder="Filter coils, shunts, jumpers, rails..."
              bind:value={powerFilter}
            />
          </div>

          <div class="members-scroll">
            <!-- High-Fanout Power Rails -->
            <div class="member-group">
              <button
                type="button"
                class="group-header"
                onclick={() => toggleCategory('pwr:rails')}
              >
                <span class="group-left">
                  {@html iconSvg(collapsedCategories['pwr:rails'] ? 'chevron-right' : 'chevron-down', 12)}
                  <span>High-Fanout Power Rails</span>
                </span>
                <span class="group-count mono">{filteredPower.high_fanout_power_nets.length}</span>
              </button>
              {#if !collapsedCategories['pwr:rails']}
                <div class="group-list">
                  {#each filteredPower.high_fanout_power_nets as rail (rail.name)}
                    <button
                      type="button"
                      class="member-row"
                      onclick={() => onSelectNet(rail.name)}
                    >
                      <span class="mono rail-name truncate">{rail.name}</span>
                      <span class="mono rail-meta">{rail.pad_count}p · {rail.via_count}v</span>
                    </button>
                  {/each}
                </div>
              {/if}
            </div>

            <!-- Power Inductors / Ferrites -->
            <div class="member-group">
              <button
                type="button"
                class="group-header"
                onclick={() => toggleCategory('pwr:inductors')}
              >
                <span class="group-left">
                  {@html iconSvg(collapsedCategories['pwr:inductors'] ? 'chevron-right' : 'chevron-down', 12)}
                  <span>Inductors / Ferrites</span>
                </span>
                <span class="group-count mono">{filteredPower.inductors.length}</span>
              </button>
              {#if !collapsedCategories['pwr:inductors']}
                <div class="group-list">
                  {#each filteredPower.inductors as item (item.refdes)}
                    <button
                      type="button"
                      class="landmark-row"
                      onclick={() => onSelectComponent(item.refdes, true)}
                    >
                      <div class="landmark-top">
                        <span class="mono mem-ref">{item.refdes}</span>
                        <span class="mem-val truncate">{item.part_value || item.footprint}</span>
                        <span
                          class={['side-tag', item.side === 'TOP' ? 'top' : 'bottom']}
                        >
                          {item.side === 'TOP' ? 'T' : 'B'}
                        </span>
                      </div>
                      {#if item.connected_nets.length > 0}
                        <div class="landmark-nets mono truncate">
                          {item.connected_nets.join(' · ')}
                        </div>
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>

            <!-- Sense / Shunt Resistors -->
            <div class="member-group">
              <button
                type="button"
                class="group-header"
                onclick={() => toggleCategory('pwr:sense')}
              >
                <span class="group-left">
                  {@html iconSvg(collapsedCategories['pwr:sense'] ? 'chevron-right' : 'chevron-down', 12)}
                  <span>Current-Sense Resistors</span>
                </span>
                <span class="group-count mono">{filteredPower.sense_resistors.length}</span>
              </button>
              {#if !collapsedCategories['pwr:sense']}
                <div class="group-list">
                  {#each filteredPower.sense_resistors as item (item.refdes)}
                    <button
                      type="button"
                      class="landmark-row"
                      onclick={() => onSelectComponent(item.refdes, true)}
                    >
                      <div class="landmark-top">
                        <span class="mono mem-ref">{item.refdes}</span>
                        <span class="mem-val truncate">{item.part_value || item.footprint}</span>
                        <span
                          class={['side-tag', item.side === 'TOP' ? 'top' : 'bottom']}
                        >
                          {item.side === 'TOP' ? 'T' : 'B'}
                        </span>
                      </div>
                      {#if item.connected_nets.length > 0}
                        <div class="landmark-nets mono truncate">
                          {item.connected_nets.join(' · ')}
                        </div>
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>

            <!-- Jumpers & 0-Ohm Links -->
            <div class="member-group">
              <button
                type="button"
                class="group-header"
                onclick={() => toggleCategory('pwr:jumpers')}
              >
                <span class="group-left">
                  {@html iconSvg(collapsedCategories['pwr:jumpers'] ? 'chevron-right' : 'chevron-down', 12)}
                  <span>Jumpers / 0Ω Links</span>
                </span>
                <span class="group-count mono">{filteredPower.jumpers_and_zero_ohm.length}</span>
              </button>
              {#if !collapsedCategories['pwr:jumpers']}
                <div class="group-list">
                  {#each filteredPower.jumpers_and_zero_ohm as item (item.refdes)}
                    <button
                      type="button"
                      class="landmark-row"
                      onclick={() => onSelectComponent(item.refdes, true)}
                    >
                      <div class="landmark-top">
                        <span class="mono mem-ref">{item.refdes}</span>
                        <span class="mem-val truncate">{item.part_value || item.footprint}</span>
                        <span
                          class={['side-tag', item.side === 'TOP' ? 'top' : 'bottom']}
                        >
                          {item.side === 'TOP' ? 'T' : 'B'}
                        </span>
                      </div>
                      {#if item.connected_nets.length > 0}
                        <div class="landmark-nets mono truncate">
                          {item.connected_nets.join(' · ')}
                        </div>
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        </div>
      {/if}
    {/if}
  </div>
</aside>

<style>
  .inspector-pane {
    width: var(--right-pane-w);
    min-width: var(--right-pane-w);
    background-color: var(--bg-panel);
    border-left: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .tab-bar {
    height: 32px;
    min-height: 32px;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    border-bottom: 1px solid var(--border);
    background-color: var(--bg-well);
  }

  .tab-btn {
    height: 31px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-secondary);
    border: none;
    border-bottom: 2px solid transparent;
    border-radius: 0;
  }

  .tab-btn:hover {
    color: var(--text-primary);
    background-color: var(--bg-panel);
  }

  .tab-btn.active {
    color: var(--text-primary);
    background-color: var(--bg-panel);
    border-bottom-color: var(--accent);
  }

  .tab-body {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }

  .empty-state {
    padding: 28px 18px;
    text-align: left;
  }

  .empty-title {
    margin: 0 0 6px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .empty-copy {
    margin: 0;
    font-size: 11.5px;
    color: var(--text-secondary);
    line-height: 1.5;
  }

  .comp-view,
  .net-view,
  .power-view {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }

  .dossier-head {
    padding: 10px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .dossier-title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .dossier-id {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .min-w-0 {
    min-width: 0;
  }

  .refdes {
    font-size: 15px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .net-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--accent);
  }

  .copy-btn {
    width: 20px;
    height: 20px;
    color: var(--text-muted);
    border-radius: 2px;
  }

  .copy-btn:hover {
    color: var(--text-primary);
    background-color: var(--bg-raised);
  }

  .mini-clear {
    height: 20px;
    padding: 0 6px;
    font-size: 10.5px;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    background-color: var(--bg-raised);
    flex-shrink: 0;
  }

  .mini-clear:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .dossier-sub {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .part-val {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .footprint {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .metric-grid {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 1px;
    background-color: var(--border);
    border: 1px solid var(--border);
  }

  .metric-grid.metric-4 {
    grid-template-columns: repeat(4, 1fr);
  }

  .metric-cell {
    background-color: var(--bg-well);
    padding: 4px 6px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .metric-k {
    font-size: 9px;
    letter-spacing: 0.06em;
    color: var(--text-muted);
  }

  .metric-v {
    font-size: 11px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .action-row {
    display: flex;
    gap: 4px;
  }

  .act-btn {
    flex: 1 1 0;
    height: 25px;
    padding: 0 6px;
    font-size: 11px;
    color: var(--text-secondary);
    background-color: var(--bg-raised);
    border: 1px solid var(--border);
    white-space: nowrap;
  }

  .act-btn:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .act-btn.active {
    color: var(--text-primary);
    background-color: var(--accent-dim);
    border-color: var(--accent);
  }

  .act-btn.full-width {
    flex: 1 1 auto;
  }

  .nearby-drawer {
    border-bottom: 1px solid var(--border);
    background-color: var(--bg-well);
    max-height: 170px;
    display: flex;
    flex-direction: column;
  }

  .sub-head {
    padding: 5px 10px;
    font-size: 10px;
    color: var(--text-muted);
    border-bottom: 1px solid var(--border-subtle);
  }

  .sub-empty {
    padding: 8px 10px;
    font-size: 11px;
    color: var(--text-muted);
  }

  .nearby-list {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  .nearby-row {
    width: 100%;
    height: 24px;
    padding: 0 10px;
    justify-content: flex-start;
    gap: 6px;
    border-radius: 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .nearby-row:hover {
    background-color: var(--bg-raised);
  }

  .nearby-ref {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-primary);
    min-width: 46px;
    text-align: left;
  }

  .nearby-val {
    flex: 1 1 auto;
    font-size: 11px;
    color: var(--text-secondary);
    text-align: left;
  }

  .nearby-dist {
    font-size: 10.5px;
    color: var(--text-muted);
    min-width: 30px;
    text-align: right;
  }

  .pinout-section {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .pinout-bar {
    padding: 7px 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    border-bottom: 1px solid var(--border);
  }

  .section-label {
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.06em;
    color: var(--text-muted);
    white-space: nowrap;
  }

  .compact-filter {
    width: 132px;
    height: 22px;
    padding: 2px 6px;
    font-size: 11px;
  }

  .table-well {
    flex: 1 1 auto;
    overflow-y: auto;
    background-color: var(--bg-well);
  }

  .pin-table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }

  .pin-table thead {
    position: sticky;
    top: 0;
    z-index: 1;
    background-color: var(--bg-panel);
  }

  .pin-table th {
    padding: 5px 8px;
    font-family: var(--font-mono);
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: 0.06em;
    color: var(--text-muted);
    text-align: left;
    border-bottom: 1px solid var(--border);
  }

  .pin-table td {
    padding: 4px 8px;
    font-size: 11px;
    border-bottom: 1px solid var(--border-subtle);
    vertical-align: middle;
  }

  .pin-table tbody tr:hover {
    background-color: var(--bg-raised);
  }

  .col-pin {
    width: 52px;
    color: var(--text-primary);
    font-weight: 500;
  }

  .col-net {
    width: auto;
  }

  .col-type {
    width: 44px;
    text-align: right;
    color: var(--text-muted);
    font-size: 10px;
  }

  .pin-table th.col-type {
    text-align: right;
  }

  .net-link {
    max-width: 100%;
    justify-content: flex-start;
    color: var(--accent);
    font-size: 11px;
    padding: 1px 0;
  }

  .net-link:hover {
    color: var(--accent-hover);
    text-decoration: underline;
  }

  .nc-label {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .filter-strip {
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
  }

  .full-filter {
    width: 100%;
    height: 26px;
    font-size: 11.5px;
  }

  .members-scroll {
    flex: 1 1 auto;
    overflow-y: auto;
    background-color: var(--bg-well);
  }

  .member-group {
    border-bottom: 1px solid var(--border);
  }

  .group-header {
    width: 100%;
    height: 26px;
    padding: 0 10px;
    justify-content: space-between;
    background-color: var(--bg-panel);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 500;
    border-radius: 0;
  }

  .group-header:hover {
    color: var(--text-primary);
    background-color: var(--bg-raised);
  }

  .group-left {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .group-count {
    font-size: 10px;
    color: var(--text-muted);
  }

  .group-list {
    display: flex;
    flex-direction: column;
  }

  .member-row {
    width: 100%;
    height: 25px;
    padding: 0 10px;
    justify-content: flex-start;
    gap: 5px;
    border-radius: 0;
    border-top: 1px solid var(--border-subtle);
  }

  .member-row:hover {
    background-color: var(--bg-raised);
  }

  .mem-ref {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-primary);
    flex-shrink: 0;
  }

  .mem-pin {
    font-size: 10.5px;
    color: var(--accent);
    flex-shrink: 0;
  }

  .mem-val {
    flex: 1 1 auto;
    font-size: 11px;
    color: var(--text-secondary);
    text-align: left;
  }

  .rail-name {
    flex: 1 1 auto;
    font-size: 11px;
    font-weight: 500;
    color: var(--accent);
    text-align: left;
  }

  .rail-meta {
    font-size: 10px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .landmark-row {
    width: 100%;
    padding: 5px 10px;
    flex-direction: column;
    align-items: stretch;
    gap: 2px;
    border-radius: 0;
    border-top: 1px solid var(--border-subtle);
  }

  .landmark-row:hover {
    background-color: var(--bg-raised);
  }

  .landmark-top {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
  }

  .landmark-nets {
    font-size: 10px;
    color: var(--text-muted);
    text-align: left;
  }
</style>
