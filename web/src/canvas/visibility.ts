/**
 * Layer, Feature, and Preset Visibility Engine for E.I.S.L.E.R.
 *
 * Manages:
 * - Individual geometry class toggles, drafting colors, and opacities
 *   (Board Outline, Components, Pads, Vias, Tracks, Pours, Silkscreen,
 *   RefDes labels, Part Values, Pin Numbers, Pin-1 marker dot).
 * - Dynamically discovered copper layers populated directly from `board.summary.layers`
 *   (never hardcoded to a specific layer count).
 * - Six bench-oriented quick presets (`bench`, `top-only`, `bottom-only`,
 *   `power-vias`, `copper-trace`, `minimal`).
 * - Live MCP `viewer_focus` visibility override merging.
 */

import type { CopperLayer, VisibilityOverride } from '../lib/types';

/** Identifiers for all toggleable non-copper visual feature classes. */
export type FeatureKey =
  | 'outline'
  | 'components'
  | 'pads'
  | 'vias'
  | 'tracks'
  | 'pours'
  | 'silkscreen'
  | 'refdes'
  | 'partValues'
  | 'pinNumbers'
  | 'pin1Dot';

/** Configuration for one visual feature class in the Visibility Pane. */
export interface FeatureVisibility {
  key: FeatureKey;
  label: string;
  enabled: boolean;
  color: string;
  opacity: number;
}

/** Configuration for one dynamically discovered copper stackup layer. */
export interface CopperLayerVisibility {
  index: number;
  name: string;
  isTop: boolean;
  isBottom: boolean;
  isPlane: boolean;
  enabled: boolean;
  color: string;
  opacity: number;
}

/** Built-in workbench visibility preset identifiers. */
export type PresetId =
  | 'bench'
  | 'top-only'
  | 'bottom-only'
  | 'power-vias'
  | 'copper-trace'
  | 'minimal';

/** Metadata for a quick preset button in `VisibilityPane.svelte`. */
export interface VisibilityPresetMeta {
  id: PresetId;
  label: string;
  description: string;
}

/** Complete mutable visibility state passed to the Canvas2D renderer. */
export interface VisibilityState {
  activePreset: PresetId | null;
  features: Record<FeatureKey, FeatureVisibility>;
  copperLayers: CopperLayerVisibility[];
  /** When true, non-selected nets dim to 12% opacity so tracing a rail is effortless. */
  soloNet: boolean;
}

/** Ordered display list of feature toggles for `VisibilityPane.svelte`. */
export const FEATURE_ORDER: FeatureKey[] = [
  'outline',
  'components',
  'pads',
  'vias',
  'tracks',
  'pours',
  'refdes',
  'partValues',
  'pinNumbers',
  'pin1Dot',
  'silkscreen',
];

/** Bench preset descriptors rendered as flat segmented buttons in the left pane. */
export const VISIBILITY_PRESETS: VisibilityPresetMeta[] = [
  {
    id: 'bench',
    label: 'Bench',
    description: 'Balanced repair bench view: outline, components, pads, vias, RefDes, and outer copper',
  },
  {
    id: 'top-only',
    label: 'Top Only',
    description: 'Emphasizes TOP copper layer while hiding inner and BOTTOM copper routing',
  },
  {
    id: 'bottom-only',
    label: 'Bottom Only',
    description: 'Emphasizes BOTTOM copper layer while hiding TOP and inner copper routing',
  },
  {
    id: 'power-vias',
    label: 'Power & Vias',
    description: 'Highlights copper pours, vias, pads, and RefDes for power-rail continuity tracing',
  },
  {
    id: 'copper-trace',
    label: 'Copper Trace',
    description: 'Displays all copper layers, tracks, and vias at full clarity with quiet package outlines',
  },
  {
    id: 'minimal',
    label: 'Minimal',
    description: 'Clean probing view: board outline, pads, and RefDes labels only',
  },
];

/**
 * Distinct, non-neon drafting copper inks for dynamic inner stackup layers.
 * TOP is always warm copper (`#D97A36`) and BOTTOM is always cobalt (`#468CE0`).
 */
const INNER_COPPER_PALETTE: string[] = [
  '#8FA654', // Olive copper
  '#C99D3E', // Ochre brass
  '#489E96', // Muted teal
  '#877BB5', // Slate-violet
  '#C26B59', // Terracotta
  '#6C9E76', // Sage green
  '#6E8FA8', // Steel blue
  '#B58E4B', // Antique bronze
  '#A67387', // Dusty rose-slate
  '#7D998B', // Mineral patina
];

/** Assigns a consistent, non-neon drafting color to any dynamically discovered copper layer. */
export function copperLayerColor(layer: CopperLayer, innerCounter: number): string {
  if (layer.is_top) return '#D97A36';
  if (layer.is_bottom) return '#468CE0';
  return INNER_COPPER_PALETTE[innerCounter % INNER_COPPER_PALETTE.length];
}

/** Creates default feature visibility settings tuned for the matte carbon bench aesthetic. */
function createDefaultFeatures(): Record<FeatureKey, FeatureVisibility> {
  return {
    outline: {
      key: 'outline',
      label: 'Board Outline',
      enabled: true,
      color: '#9BA7B4',
      opacity: 0.95,
    },
    components: {
      key: 'components',
      label: 'Package Outlines',
      enabled: true,
      color: '#5B6775',
      opacity: 0.85,
    },
    pads: {
      key: 'pads',
      label: 'Pads',
      enabled: true,
      color: '#C8A464',
      opacity: 0.95,
    },
    vias: {
      key: 'vias',
      label: 'Vias',
      enabled: true,
      color: '#8EA2B5',
      opacity: 0.85,
    },
    tracks: {
      key: 'tracks',
      label: 'Copper Tracks',
      enabled: true,
      color: '#D97A36',
      opacity: 0.65,
    },
    pours: {
      key: 'pours',
      label: 'Copper Pours',
      enabled: false,
      color: '#5A7B6A',
      opacity: 0.25,
    },
    refdes: {
      key: 'refdes',
      label: 'RefDes Labels',
      enabled: true,
      color: '#E5E9EF',
      opacity: 0.92,
    },
    partValues: {
      key: 'partValues',
      label: 'Part Values',
      enabled: true,
      color: '#8F9BA8',
      opacity: 0.78,
    },
    pinNumbers: {
      key: 'pinNumbers',
      label: 'Pin Numbers',
      enabled: true,
      color: '#11161A',
      opacity: 0.95,
    },
    pin1Dot: {
      key: 'pin1Dot',
      label: 'Pin-1 Marker Dot',
      enabled: true,
      color: '#D9822B',
      opacity: 0.95,
    },
    silkscreen: {
      key: 'silkscreen',
      label: 'Silkscreen Text',
      enabled: false,
      color: '#7E8A96',
      opacity: 0.55,
    },
  };
}

/**
 * Builds the initial `VisibilityState` for a newly loaded board using its exact
 * dynamically discovered copper stackup (`layers`).
 */
export function createVisibilityForLayers(layers: CopperLayer[]): VisibilityState {
  let innerIdx = 0;
  const copperLayers: CopperLayerVisibility[] = layers.map((layer) => {
    const color = copperLayerColor(layer, innerIdx);
    if (!layer.is_top && !layer.is_bottom) {
      innerIdx += 1;
    }
    // In default Bench mode, outer TOP and BOTTOM copper layers are enabled;
    // inner planes/routing start disabled to keep the viewport crisp until toggled.
    const isOuter = layer.is_top || layer.is_bottom || layers.length <= 2;
    return {
      index: layer.index,
      name: layer.name,
      isTop: layer.is_top,
      isBottom: layer.is_bottom,
      isPlane: layer.is_plane,
      enabled: isOuter,
      color,
      opacity: isOuter ? 0.8 : 0.55,
    };
  });

  return {
    activePreset: 'bench',
    features: createDefaultFeatures(),
    copperLayers,
    soloNet: false,
  };
}

/** Creates an empty fallback visibility state before any board is loaded. */
export function createEmptyVisibility(): VisibilityState {
  return createVisibilityForLayers([]);
}

/**
 * Clones `state` and applies one of the six built-in repair-bench presets,
 * preserving the board's dynamically discovered copper stackup list.
 */
export function applyVisibilityPreset(state: VisibilityState, preset: PresetId): VisibilityState {
  const features = createDefaultFeatures();
  const copperLayers = state.copperLayers.map((l) => ({ ...l }));

  switch (preset) {
    case 'bench': {
      for (const l of copperLayers) {
        const isOuter = l.isTop || l.isBottom || copperLayers.length <= 2;
        l.enabled = isOuter;
        l.opacity = isOuter ? 0.8 : 0.55;
      }
      break;
    }
    case 'top-only': {
      features.tracks.enabled = true;
      features.tracks.opacity = 0.8;
      features.pours.enabled = false;
      for (const l of copperLayers) {
        l.enabled = l.isTop;
        l.opacity = l.isTop ? 0.9 : 0.4;
      }
      break;
    }
    case 'bottom-only': {
      features.tracks.enabled = true;
      features.tracks.opacity = 0.8;
      features.pours.enabled = false;
      for (const l of copperLayers) {
        l.enabled = l.isBottom;
        l.opacity = l.isBottom ? 0.9 : 0.4;
      }
      break;
    }
    case 'power-vias': {
      features.outline.enabled = true;
      features.components.enabled = true;
      features.components.opacity = 0.55;
      features.pads.enabled = true;
      features.pads.opacity = 0.95;
      features.vias.enabled = true;
      features.vias.opacity = 1.0;
      features.tracks.enabled = true;
      features.tracks.opacity = 0.55;
      features.pours.enabled = true;
      features.pours.opacity = 0.35;
      features.refdes.enabled = true;
      features.partValues.enabled = false;
      features.pinNumbers.enabled = false;
      features.pin1Dot.enabled = true;
      features.silkscreen.enabled = false;
      for (const l of copperLayers) {
        l.enabled = l.isPlane || l.isTop || l.isBottom;
        l.opacity = l.isPlane ? 0.75 : 0.7;
      }
      break;
    }
    case 'copper-trace': {
      features.outline.enabled = true;
      features.components.enabled = true;
      features.components.opacity = 0.38;
      features.pads.enabled = true;
      features.pads.opacity = 0.8;
      features.vias.enabled = true;
      features.vias.opacity = 0.95;
      features.tracks.enabled = true;
      features.tracks.opacity = 0.92;
      features.pours.enabled = true;
      features.pours.opacity = 0.22;
      features.refdes.enabled = true;
      features.refdes.opacity = 0.65;
      features.partValues.enabled = false;
      features.pinNumbers.enabled = false;
      features.pin1Dot.enabled = false;
      features.silkscreen.enabled = false;
      for (const l of copperLayers) {
        l.enabled = true;
        l.opacity = l.isTop || l.isBottom ? 0.9 : 0.72;
      }
      break;
    }
    case 'minimal': {
      features.outline.enabled = true;
      features.components.enabled = false;
      features.pads.enabled = true;
      features.pads.opacity = 0.95;
      features.vias.enabled = false;
      features.tracks.enabled = false;
      features.pours.enabled = false;
      features.refdes.enabled = true;
      features.refdes.opacity = 0.92;
      features.partValues.enabled = false;
      features.pinNumbers.enabled = true;
      features.pin1Dot.enabled = true;
      features.silkscreen.enabled = false;
      for (const l of copperLayers) {
        l.enabled = false;
      }
      break;
    }
  }

  return {
    activePreset: preset,
    features,
    copperLayers,
    soloNet: state.soloNet,
  };
}

/**
 * Merges a partial `VisibilityOverride` payload (typically pushed via live MCP `viewer_focus`)
 * onto the current visibility state without dropping unspecified settings.
 */
export function applyVisibilityOverride(
  state: VisibilityState,
  override: VisibilityOverride,
): VisibilityState {
  let next: VisibilityState = {
    activePreset: state.activePreset,
    soloNet: state.soloNet,
    features: Object.fromEntries(
      Object.entries(state.features).map(([k, v]) => [k, { ...v }]),
    ) as Record<FeatureKey, FeatureVisibility>,
    copperLayers: state.copperLayers.map((l) => ({ ...l })),
  };

  // Optional preset switch first so individual flags can refine it.
  if (override.preset) {
    const normalized = override.preset.trim().toLowerCase().replace(/_/g, '-');
    const valid = VISIBILITY_PRESETS.find((p) => p.id === normalized);
    if (valid) {
      next = applyVisibilityPreset(next, valid.id);
    }
  }

  let modifiedIndividual = false;
  const setFlag = (key: FeatureKey, val: boolean | undefined) => {
    if (typeof val === 'boolean') {
      next.features[key].enabled = val;
      modifiedIndividual = true;
    }
  };

  setFlag('outline', override.outline);
  setFlag('components', override.components);
  setFlag('pads', override.pads);
  setFlag('vias', override.vias);
  setFlag('tracks', override.tracks);
  setFlag('pours', override.pours);
  setFlag('silkscreen', override.silkscreen);
  setFlag('refdes', override.refdes);
  setFlag('partValues', override.part_values);
  setFlag('pinNumbers', override.pin_numbers);
  setFlag('pin1Dot', override.pin1_dot);

  if (typeof override.solo_net === 'boolean') {
    next.soloNet = override.solo_net;
  }

  if (override.layers && typeof override.layers === 'object') {
    for (const [key, enabled] of Object.entries(override.layers)) {
      if (typeof enabled !== 'boolean') continue;
      const numeric = Number(key);
      const upper = key.trim().toUpperCase();
      for (const layer of next.copperLayers) {
        if ((!Number.isNaN(numeric) && layer.index === numeric) || layer.name.toUpperCase() === upper) {
          layer.enabled = enabled;
          modifiedIndividual = true;
        }
      }
    }
  }

  if (Array.isArray(override.enabled_layers)) {
    const allowedIdx = new Set<number>();
    const allowedName = new Set<string>();
    for (const item of override.enabled_layers) {
      if (typeof item === 'number') {
        allowedIdx.add(item);
      } else if (typeof item === 'string') {
        const num = Number(item);
        if (!Number.isNaN(num)) allowedIdx.add(num);
        allowedName.add(item.trim().toUpperCase());
      }
    }
    for (const layer of next.copperLayers) {
      layer.enabled = allowedIdx.has(layer.index) || allowedName.has(layer.name.toUpperCase());
    }
    modifiedIndividual = true;
  }

  if (modifiedIndividual && !override.preset) {
    next.activePreset = null;
  }

  return next;
}
