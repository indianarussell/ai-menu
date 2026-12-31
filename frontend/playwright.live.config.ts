import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { defineConfig } from '@playwright/test';

// The real server, a new SQLite file and two real browsers. Nothing is mocked.

const API_PORT = 3101;
const WEB_PORT = 4174;
// Playwright reads this file once in each worker, so the folder is remembered.
const folder = (process.env.LIVE_TEST_FOLDER ??= mkdtempSync(join(tmpdir(), 'kopi-live-')));

export default defineConfig({
  testDir: './e2e/live',
  workers: 1,
  // Every counter in a test first registers as a new device.
  timeout: 60_000,
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  use: {
    baseURL: `http://127.0.0.1:${WEB_PORT}`,
    timezoneId: 'Asia/Kuala_Lumpur',
    viewport: { width: 1280, height: 800 },
    trace: 'retain-on-failure',
  },
  webServer: [
    {
      command:
        'cargo build -p posctl -p server && ' +
        'cargo run -q -p posctl -- migrate && ' +
        'cargo run -q -p posctl -- outlet-init --name "Kopi & Hearth" && ' +
        'cargo run -q -p posctl -- seed-demo && ' +
        `cargo run -q -p posctl -- setup-code --quiet > ${folder}/setup-code.txt && ` +
        'cargo run -q -p server',
      cwd: '../backend',
      url: `http://127.0.0.1:${API_PORT}/api/health/ready`,
      timeout: 600_000,
      env: {
        APP_ENV: 'development',
        DATABASE_URL: `sqlite://${folder}/test.db?mode=rwc`,
        EVENT_BUS: 'memory',
        OUTLET_CODE: 'live-test',
        OUTLET_TIMEZONE: 'Asia/Kuala_Lumpur',
        PORT: String(API_PORT),
        STORAGE_KIND: 'folder',
        STORAGE_FOLDER: `${folder}/photos`,
      },
    },
    {
      // CI also runs these tests through the Docker image.
      command:
        process.env.LIVE_WEB_COMMAND ??
        `npm run dev -- --port ${WEB_PORT} --strictPort --host 127.0.0.1`,
      url: `http://127.0.0.1:${WEB_PORT}`,
      env: { BACKEND_URL: `http://127.0.0.1:${API_PORT}`, PORT: String(WEB_PORT) },
    },
  ],
});
