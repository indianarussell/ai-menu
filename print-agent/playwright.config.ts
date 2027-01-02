import { defineConfig } from '@playwright/test';

const PORT = 5181;

// The window's pages in a browser, with a stand-in for the Rust side. What the
// Rust side does is tested in core/tests.
export default defineConfig({
  testDir: 'e2e',
  snapshotPathTemplate: 'e2e/baseline/{arg}{ext}',
  workers: 1,
  forbidOnly: !!process.env.CI,
  expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.002 } },
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    viewport: { width: 560, height: 760 },
    timezoneId: 'Asia/Kuala_Lumpur',
    locale: 'en-GB',
    trace: 'retain-on-failure',
  },
  webServer: {
    command: `npm run build && npm run preview -- --port ${PORT} --strictPort --host 127.0.0.1`,
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: !process.env.CI,
  },
});
