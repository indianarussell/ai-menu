import { beforeEach } from 'vitest';

/**
 * Minimal browser shim for the service-layer tests.
 *
 * `orderService` and `menuService` persist to `window.localStorage` and
 * fan out via `window.dispatchEvent` / `BroadcastChannel`. Unit tests run
 * in Node (no DOM), so we provide an in-memory `localStorage` and no-op
 * event hooks. `BroadcastChannel` is intentionally left undefined — the
 * services treat that as "unsupported" and fall back to same-tab events.
 *
 * Storage is cleared before every test so each one starts from the
 * services' seeded demo state, exactly like a fresh browser profile.
 */
const store = new Map();

globalThis.window = {
  localStorage: {
    getItem: (key) => (store.has(key) ? store.get(key) : null),
    setItem: (key, value) => store.set(key, String(value)),
    removeItem: (key) => store.delete(key),
    clear: () => store.clear(),
  },
  dispatchEvent: () => true,
  addEventListener: () => {},
  removeEventListener: () => {},
};

beforeEach(() => {
  store.clear();
});
