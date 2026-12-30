/**
 * Original, single-color custom inline SVG icons for the E.I.S.L.E.R. workbench.
 *
 * Every icon uses a consistent `24x24` viewBox and `1.5px` stroke width so
 * toolbars, sidebars, and inspector actions look like a cohesive precision CAD
 * instrument. Zero emojis or Unicode symbols are used as icons anywhere.
 */

export type IconName =
  | 'logo'
  | 'mirror'
  | 'select'
  | 'measure'
  | 'fit'
  | 'search'
  | 'open'
  | 'layers'
  | 'inspector'
  | 'close'
  | 'flip'
  | 'crosshair'
  | 'nearby'
  | 'net'
  | 'power'
  | 'chip'
  | 'solo'
  | 'reset'
  | 'copy'
  | 'check'
  | 'info'
  | 'upload'
  | 'board'
  | 'chevron-down'
  | 'chevron-right'
  | 'sidebar-left'
  | 'sidebar-right';

/**
 * Returns the inner SVG markup for a given `IconName` (designed for `viewBox="0 0 24 24"`).
 * Pair with `<svg class="icon-svg" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter">`.
 */
export const ICON_PATHS: Record<IconName, string> = {
  // Minimalist PCB-trace monogram mark for E.I.S.L.E.R.
  logo: `
    <rect x="2.5" y="2.5" width="19" height="19" rx="2" stroke="currentColor" stroke-width="1.5" />
    <path d="M7 8h4.5l2 2H17" stroke="currentColor" stroke-width="1.6" />
    <path d="M7 16h3.5l3-3H17" stroke="currentColor" stroke-width="1.6" />
    <circle cx="7" cy="8" r="1.35" fill="currentColor" stroke="none" />
    <circle cx="17" cy="10" r="1.35" fill="currentColor" stroke="none" />
    <circle cx="7" cy="16" r="1.35" fill="currentColor" stroke="none" />
    <circle cx="17" cy="13" r="1.35" fill="currentColor" stroke="none" />
  `,
  // Horizontal X-mirror flip axis
  mirror: `
    <line x1="12" y1="3.5" x2="12" y2="20.5" stroke-dasharray="2.5 2.5" />
    <polygon points="9,7 4,12 9,17" />
    <polygon points="15,7 20,12 15,17" />
  `,
  // Precision pointer cursor for Select mode
  select: `
    <path d="M5.5 4L18.5 11.2L12.6 13L10.3 19.2L5.5 4Z" stroke-linejoin="round" />
  `,
  // Drafting ruler / caliper for Pad-to-Pad Measure mode
  measure: `
    <path d="M4 16L16 4L20 8L8 20L4 16Z" stroke-linejoin="miter" />
    <path d="M9.5 10.5L11.5 12.5" />
    <path d="M12.5 7.5L14 9" />
    <path d="M6.5 13.5L8 15" />
  `,
  // Fit board to viewport frame
  fit: `
    <path d="M4 9V4H9" />
    <path d="M15 4H20V9" />
    <path d="M20 15V20H15" />
    <path d="M9 20H4V15" />
    <rect x="9" y="9" width="6" height="6" />
  `,
  // Search lens
  search: `
    <circle cx="10.5" cy="10.5" r="6" />
    <path d="M15.2 15.2L20 20" />
  `,
  // Open local file folder
  open: `
    <path d="M3.5 6.5H9.5L11.5 8.5H20.5V18.5H3.5V6.5Z" />
  `,
  // Copper stackup layers
  layers: `
    <polygon points="12,4 20.5,8.5 12,13 3.5,8.5" />
    <polyline points="3.5,12.5 12,17 20.5,12.5" />
    <polyline points="3.5,16.5 12,21 20.5,16.5" />
  `,
  // Right inspector properties icon
  inspector: `
    <rect x="3.5" y="4" width="17" height="16" />
    <line x1="14" y1="4" x2="14" y2="20" />
    <line x1="6.5" y1="8.5" x2="11" y2="8.5" />
    <line x1="6.5" y1="12" x2="11" y2="12" />
    <line x1="6.5" y1="15.5" x2="10" y2="15.5" />
  `,
  // Crisp close cross
  close: `
    <path d="M6 6L18 18" />
    <path d="M18 6L6 18" />
  `,
  // Flip board TOP <-> BOTTOM
  flip: `
    <path d="M7 7H18L15 4" />
    <path d="M17 17H6L9 20" />
    <line x1="3.5" y1="12" x2="20.5" y2="12" stroke-dasharray="2 2.5" />
  `,
  // Center viewport reticle
  crosshair: `
    <circle cx="12" cy="12" r="5.5" />
    <line x1="12" y1="3" x2="12" y2="7" />
    <line x1="12" y1="17" x2="12" y2="21" />
    <line x1="3" y1="12" x2="7" y2="12" />
    <line x1="17" y1="12" x2="21" y2="12" />
  `,
  // Radial proximity ring (Nearby components)
  nearby: `
    <circle cx="12" cy="12" r="2" />
    <circle cx="12" cy="12" r="7.5" stroke-dasharray="3 2.5" />
    <circle cx="17.5" cy="7.5" r="1.4" fill="currentColor" stroke="none" />
    <circle cx="7" cy="16" r="1.4" fill="currentColor" stroke="none" />
  `,
  // Electrical net node graph
  net: `
    <circle cx="5.5" cy="12" r="2" />
    <circle cx="18.5" cy="6.5" r="2" />
    <circle cx="18.5" cy="17.5" r="2" />
    <path d="M7.5 11.2L16.5 7.3" />
    <path d="M7.5 12.8L16.5 16.7" />
  `,
  // Power rail / inductor schematic bolt
  power: `
    <path d="M13 3.5L6.5 13H12L11 20.5L17.5 11H12L13 3.5Z" stroke-linejoin="round" />
  `,
  // IC / component package outline with pins
  chip: `
    <rect x="7" y="7" width="10" height="10" />
    <path d="M9.5 3.5V7M14.5 3.5V7M9.5 17V20.5M14.5 17V20.5" />
    <path d="M3.5 9.5H7M3.5 14.5H7M17 9.5H20.5M17 14.5H20.5" />
  `,
  // Solo Net isolation focus
  solo: `
    <circle cx="12" cy="12" r="3" />
    <path d="M3 12C5.2 7.8 8.3 6 12 6C15.7 6 18.8 7.8 21 12C18.8 16.2 15.7 18 12 18C8.3 18 5.2 16.2 3 12Z" />
  `,
  // Reset visibility / view
  reset: `
    <path d="M5.5 8A7 7 0 1 1 5 12" />
    <polyline points="5.5,4 5.5,8.5 10,8.5" />
  `,
  // Copy value to clipboard
  copy: `
    <rect x="9" y="9" width="11" height="11" />
    <path d="M15 9V4.5H4.5V15H9" />
  `,
  // Checkmark
  check: `
    <polyline points="5,12.5 10,17.5 19,7" />
  `,
  // Info / Disclaimers badge
  info: `
    <circle cx="12" cy="12" r="8.5" />
    <line x1="12" y1="11" x2="12" y2="16.5" />
    <circle cx="12" cy="8" r="0.9" fill="currentColor" stroke="none" />
  `,
  // Upload board archive
  upload: `
    <path d="M12 16V5" />
    <polyline points="7.5,9.5 12,5 16.5,9.5" />
    <path d="M4 16.5V19.5H20V16.5" />
  `,
  // Reference motherboard schematic card
  board: `
    <rect x="3.5" y="4.5" width="17" height="15" />
    <rect x="6.5" y="7.5" width="5" height="5" />
    <line x1="14" y1="8.5" x2="17.5" y2="8.5" />
    <line x1="14" y1="11.5" x2="17.5" y2="11.5" />
    <line x1="6.5" y1="16" x2="17.5" y2="16" />
  `,
  'chevron-down': `
    <polyline points="6.5,9.5 12,15 17.5,9.5" />
  `,
  'chevron-right': `
    <polyline points="9.5,6.5 15,12 9.5,17.5" />
  `,
  'sidebar-left': `
    <rect x="3.5" y="4" width="17" height="16" />
    <line x1="9" y1="4" x2="9" y2="20" />
  `,
  'sidebar-right': `
    <rect x="3.5" y="4" width="17" height="16" />
    <line x1="15" y1="4" x2="15" y2="20" />
  `,
};

/**
 * Generates a complete standalone inline `<svg>` string for rendering inside `{@html icon(...)}`.
 * Always crisp, single-color (`currentColor`), and consistent `1.5px` stroke width.
 */
export function iconSvg(name: IconName, size = 14): string {
  return `<svg class="icon-svg" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter" aria-hidden="true">${ICON_PATHS[name]}</svg>`;
}
