import '@testing-library/jest-dom/vitest';
import { afterEach } from 'vitest';
import { cleanup } from '@testing-library/react';
import { clearMocks } from '@tauri-apps/api/mocks';

// The offline harness: every test runs against Tauri's IPC mock — no core, no
// provider, no network. Real network is refused outright.
afterEach(async () => {
  cleanup();
  // Unmounting unsubscribes event listeners asynchronously; let that finish
  // before the mock (and its event plugin) is removed.
  await new Promise((r) => setTimeout(r, 0));
  clearMocks();
});
globalThis.fetch = (() => Promise.reject(new Error('network is off in UI tests'))) as typeof fetch;
// jsdom has no layout; drops are routed by elementFromPoint (stubbed per test).
if (!document.elementFromPoint) document.elementFromPoint = () => null;
