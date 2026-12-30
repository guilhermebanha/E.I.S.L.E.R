/**
 * Vite configuration for the E.I.S.L.E.R. Web UI.
 *
 * - Compiles Svelte 5 + TypeScript into a self-contained offline bundle in `web/dist/`,
 *   which the Rust `eisler-cli` binary embeds directly via `rust-embed`.
 * - During local frontend development (`npm run dev`), proxies `/api`, `/ws`, and `/mcp`
 *   to the local Rust server running on `http://127.0.0.1:4173`.
 * - Zero external CDNs: all fonts and SVG icons are bundled directly into `web/dist/`.
 */
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

export default defineConfig({
  plugins: [svelte()],
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:4173',
        changeOrigin: true,
      },
      '/ws': {
        target: 'ws://127.0.0.1:4173',
        ws: true,
      },
      '/mcp': {
        target: 'http://127.0.0.1:4173',
        changeOrigin: true,
      },
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    target: 'es2022',
  },
});
