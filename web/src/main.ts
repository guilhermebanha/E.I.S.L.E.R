/**
 * Application entry point for the E.I.S.L.E.R. Web UI.
 *
 * Mounts the root Svelte 5 workbench into `#app` after loading our bundled
 * offline typography and precision CAD theme stylesheet.
 */
import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';

const target = document.getElementById('app');
if (!target) {
  throw new Error('E.I.S.L.E.R. Web UI mount root #app not found.');
}

const app = mount(App, { target });

export default app;
