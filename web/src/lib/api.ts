/**
 * Local HTTP REST & WebSocket Live-Sync Client for E.I.S.L.E.R.
 *
 * Strictly communicates with the local Rust server hosting this page (`window.location.host`).
 * Zero outbound network requests, zero analytics, zero accounts.
 */

import type {
  BoardSide,
  ComponentDetails,
  ComponentHit,
  ConnectionStatus,
  HealthResponse,
  HitTarget,
  NetDetails,
  NetSummary,
  PowerLandmarksReport,
  RenderPayload,
  ViewerFocusPayload,
  WsEvent,
} from './types';

/** Internal helper that parses JSON responses and throws descriptive local API errors. */
async function fetchJson<T>(url: string, init?: RequestInit): Promise<T> {
  const response = await fetch(url, init);
  if (!response.ok) {
    let message = `Request failed (${response.status})`;
    try {
      const text = await response.text();
      if (text) {
        try {
          const parsed = JSON.parse(text) as { error?: string; message?: string };
          message = parsed.error ?? parsed.message ?? text;
        } catch {
          message = text;
        }
      }
    } catch {
      // Fall back to HTTP status text when body cannot be read.
    }
    throw new Error(message);
  }
  return (await response.json()) as T;
}

/** Queries `/api/health` to verify backend readiness and check if a board is loaded. */
export async function fetchHealth(): Promise<HealthResponse> {
  return fetchJson<HealthResponse>('/api/health');
}

/**
 * Fetches the full active board geometry payload from `GET /api/board`.
 * Returns `null` when no board is currently loaded (HTTP 204 or 404).
 */
export async function fetchBoard(): Promise<RenderPayload | null> {
  const response = await fetch('/api/board');
  if (response.status === 204 || response.status === 404) {
    return null;
  }
  if (!response.ok) {
    const text = await response.text().catch(() => '');
    throw new Error(text || `Failed to load board (${response.status})`);
  }
  const data = (await response.json()) as RenderPayload | { board?: RenderPayload | null };
  if (data && 'summary' in data && 'components' in data) {
    return data as RenderPayload;
  }
  if (data && 'board' in data) {
    return data.board ?? null;
  }
  return null;
}

/**
 * Uploads a local `.brd` or `.zip` board archive to `POST /api/upload` (multipart field `file`).
 * After upload succeeds, fetches the freshly parsed `RenderPayload` (or uses the returned payload
 * directly if the endpoint responds with a full `RenderPayload`).
 */
export async function uploadBoardFile(file: File): Promise<RenderPayload> {
  const form = new FormData();
  form.append('file', file, file.name);
  const response = await fetch('/api/upload', {
    method: 'POST',
    body: form,
  });

  if (!response.ok) {
    let message = `Upload failed (${response.status})`;
    try {
      const text = await response.text();
      if (text) {
        try {
          const parsed = JSON.parse(text) as { error?: string; message?: string };
          message = parsed.error ?? parsed.message ?? text;
        } catch {
          message = text;
        }
      }
    } catch {
      // Ignore body decode error.
    }
    throw new Error(message);
  }

  // Some server implementations return the full RenderPayload immediately; others return BoardSummary.
  try {
    const body = (await response.json()) as Partial<RenderPayload>;
    if (body && body.summary && Array.isArray(body.components) && Array.isArray(body.pads)) {
      return body as RenderPayload;
    }
  } catch {
    // Response may be empty or summary-only; proceed to GET /api/board.
  }

  const loaded = await fetchBoard();
  if (!loaded) {
    throw new Error('Board uploaded, but /api/board returned no geometry.');
  }
  return loaded;
}

/**
 * Loads the built-in synthetic reference motherboard (Atlas-M1) via `POST /api/load-demo`.
 */
export async function loadDemoBoard(): Promise<RenderPayload> {
  const response = await fetch('/api/load-demo', { method: 'POST' });
  if (!response.ok) {
    const text = await response.text().catch(() => '');
    throw new Error(text || `Failed to load reference board (${response.status})`);
  }

  try {
    const body = (await response.json()) as Partial<RenderPayload>;
    if (body && body.summary && Array.isArray(body.components) && Array.isArray(body.pads)) {
      return body as RenderPayload;
    }
  } catch {
    // Fall through to GET /api/board.
  }

  const loaded = await fetchBoard();
  if (!loaded) {
    throw new Error('Reference board loaded, but /api/board returned no geometry.');
  }
  return loaded;
}

/** Searches components by RefDes, part value, or footprint (`GET /api/search/components`). */
export async function searchComponents(
  query: string,
  limit = 25,
  side?: BoardSide,
): Promise<ComponentHit[]> {
  const params = new URLSearchParams();
  params.set('q', query);
  params.set('limit', String(limit));
  if (side) {
    params.set('side', side);
  }
  const data = await fetchJson<
    ComponentHit[] | { components?: ComponentHit[]; results?: ComponentHit[]; hits?: ComponentHit[] }
  >(`/api/search/components?${params.toString()}`);
  if (Array.isArray(data)) return data;
  return data.components ?? data.results ?? data.hits ?? [];
}

/** Fetches complete component dossier and pin-to-net table (`GET /api/component/{refdes}`). */
export async function fetchComponent(refdes: string): Promise<ComponentDetails> {
  return fetchJson<ComponentDetails>(`/api/component/${encodeURIComponent(refdes)}`);
}

/** Searches electrical nets by name substring or pattern (`GET /api/search/nets`). */
export async function searchNets(query: string, limit = 25, minPads = 0): Promise<NetSummary[]> {
  const params = new URLSearchParams();
  params.set('q', query);
  params.set('limit', String(limit));
  if (minPads > 0) {
    params.set('min_pads', String(minPads));
  }
  const data = await fetchJson<NetSummary[] | { results?: NetSummary[]; nets?: NetSummary[] }>(
    `/api/search/nets?${params.toString()}`,
  );
  if (Array.isArray(data)) return data;
  return data.results ?? data.nets ?? [];
}

/**
 * Fetches full net connectivity report with grouped member categories
 * (`GET /api/net/{net_name}?group_by_type=true`).
 * Always URL-encodes `netName` because PCB net names often contain `+`, `/`, `#`, or spaces.
 */
export async function fetchNet(netName: string, groupByType = true): Promise<NetDetails> {
  const qs = groupByType ? '?group_by_type=true' : '?group_by_type=false';
  return fetchJson<NetDetails>(`/api/net/${encodeURIComponent(netName)}${qs}`);
}

/** Lists components within `radiusMm` of `refdes` (`GET /api/nearby`). */
export async function fetchNearbyComponents(
  refdes: string,
  radiusMm = 5,
  side?: BoardSide,
): Promise<ComponentHit[]> {
  const params = new URLSearchParams();
  params.set('refdes', refdes);
  params.set('radius_mm', String(radiusMm));
  if (side) {
    params.set('side', side);
  }
  const data = await fetchJson<
    ComponentHit[] | { components?: ComponentHit[]; results?: ComponentHit[]; nearby?: ComponentHit[] }
  >(`/api/nearby?${params.toString()}`);
  if (Array.isArray(data)) return data;
  return data.components ?? data.results ?? data.nearby ?? [];
}

/** Loads heuristic power landmarks (inductors, sense resistors, jumpers, power nets). */
export async function fetchPowerLandmarks(): Promise<PowerLandmarksReport> {
  return fetchJson<PowerLandmarksReport>('/api/power-landmarks');
}

/** Server-backed R-tree spatial hit-test (`GET /api/hit-test`). */
export async function hitTestPoint(
  x: number,
  y: number,
  side?: BoardSide,
  tolerance = 0.8,
): Promise<HitTarget | null> {
  const params = new URLSearchParams();
  params.set('x', x.toFixed(4));
  params.set('y', y.toFixed(4));
  if (side) {
    params.set('side', side);
  }
  params.set('tolerance', tolerance.toFixed(4));
  const data = await fetchJson<HitTarget | { hit?: HitTarget | null } | null>(
    `/api/hit-test?${params.toString()}`,
  );
  if (!data) return null;
  if ('kind' in data) return data;
  return data.hit ?? null;
}

/** Fetches the local `DISCLAIMERS.md` text served by `GET /api/disclaimers`. */
export async function fetchDisclaimers(): Promise<string> {
  const response = await fetch('/api/disclaimers');
  if (!response.ok) {
    throw new Error(`Could not load local disclaimers (${response.status})`);
  }
  const contentType = response.headers.get('content-type') ?? '';
  if (contentType.includes('application/json')) {
    const data = (await response.json()) as {
      markdown?: string;
      content?: string;
      text?: string;
      disclaimers?: string;
    };
    return data.markdown ?? data.content ?? data.text ?? data.disclaimers ?? '';
  }
  return response.text();
}

/**
 * Normalizes incoming WebSocket JSON frames into typed `WsEvent` objects.
 * Supports `{ event, ... }`, `{ type, ... }`, and `{ kind, ... }` envelopes
 * cleanly so live sync stays resilient across backend message formats.
 */
function parseWsMessage(raw: string): WsEvent | null {
  try {
    const msg = JSON.parse(raw) as Record<string, unknown>;
    const tag = String(msg.event ?? msg.type ?? msg.kind ?? '').toLowerCase();

    if (tag === 'board_loaded' || tag === 'boardloaded') {
      const boardName =
        typeof msg.board_name === 'string'
          ? msg.board_name
          : typeof (msg.payload as Record<string, unknown> | undefined)?.board_name === 'string'
            ? String((msg.payload as Record<string, unknown>).board_name)
            : undefined;
      return { kind: 'board_loaded', board_name: boardName };
    }

    if (tag === 'viewer_focus' || tag === 'viewerfocus' || tag === 'focus') {
      const src =
        msg.payload && typeof msg.payload === 'object'
          ? (msg.payload as Record<string, unknown>)
          : msg;
      const payload: ViewerFocusPayload = {
        refdes: typeof src.refdes === 'string' ? src.refdes : null,
        net_name: typeof src.net_name === 'string' ? src.net_name : null,
        side: typeof src.side === 'string' ? src.side : null,
        zoom: typeof src.zoom === 'number' ? src.zoom : null,
        visibility:
          src.visibility && typeof src.visibility === 'object'
            ? (src.visibility as ViewerFocusPayload['visibility'])
            : null,
      };
      return { kind: 'viewer_focus', payload };
    }

    return null;
  } catch {
    return null;
  }
}

/**
 * Persistent WebSocket client connecting to `ws(s)://${location.host}/ws`
 * for real-time MCP synchronization (`board_loaded` and `viewer_focus` events).
 */
export class LiveSyncClient {
  private socket: WebSocket | null = null;
  private reconnectTimer: number | null = null;
  private reconnectAttempts = 0;
  private closed = false;

  private readonly onStatus: (status: ConnectionStatus) => void;
  private readonly onEvent: (event: WsEvent) => void;

  constructor(
    onStatus: (status: ConnectionStatus) => void,
    onEvent: (event: WsEvent) => void,
  ) {
    this.onStatus = onStatus;
    this.onEvent = onEvent;
  }

  /** Opens the WebSocket connection and begins automatic reconnect supervision. */
  public connect(): void {
    this.closed = false;
    this.openSocket();
  }

  /** Cleanly closes the WebSocket and cancels pending reconnect timers. */
  public dispose(): void {
    this.closed = true;
    if (this.reconnectTimer !== null) {
      window.clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    if (this.socket) {
      this.socket.onopen = null;
      this.socket.onclose = null;
      this.socket.onerror = null;
      this.socket.onmessage = null;
      this.socket.close();
      this.socket = null;
    }
    this.onStatus('disconnected');
  }

  private openSocket(): void {
    if (this.closed) return;

    this.onStatus('connecting');
    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    const url = `${proto}//${window.location.host}/ws`;

    try {
      const ws = new WebSocket(url);
      this.socket = ws;

      ws.onopen = () => {
        this.reconnectAttempts = 0;
        this.onStatus('connected');
      };

      ws.onmessage = (ev: MessageEvent) => {
        if (typeof ev.data !== 'string') return;
        const parsed = parseWsMessage(ev.data);
        if (parsed) {
          this.onEvent(parsed);
        }
      };

      ws.onerror = () => {
        // Error is followed by onclose which handles backoff reconnection.
      };

      ws.onclose = () => {
        this.socket = null;
        if (this.closed) return;
        this.onStatus('disconnected');
        this.scheduleReconnect();
      };
    } catch {
      this.onStatus('disconnected');
      this.scheduleReconnect();
    }
  }

  private scheduleReconnect(): void {
    if (this.closed || this.reconnectTimer !== null) return;
    // Bounded exponential backoff: 1s, 1.5s, 2.25s, ... up to 8s.
    const delayMs = Math.min(8000, Math.round(1000 * Math.pow(1.5, this.reconnectAttempts)));
    this.reconnectAttempts += 1;
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = null;
      this.openSocket();
    }, delayMs);
  }
}
