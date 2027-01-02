import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import type { Job, Snapshot } from '../src/core';

const PICTURE = readFileSync(
  new URL('../../backend/crates/print-protocol/tests/pictures/order-en-80mm.png', import.meta.url),
).toString('base64');

export const JOB: Job = {
  id: 'job-3',
  at: '2027-01-05T04:31:00Z',
  orderNumber: 111,
  table: '2',
  isTakeaway: false,
  kind: 'order',
  station: '',
  printer: 'Kitchen printer',
  outcome: 'printed',
  state: 'ready',
  isCopy: false,
  isDuplicate: false,
  isBackup: false,
};
export const FINE: Snapshot = {
  isConnected: true,
  server: 'https://kopi.example.com',
  outlet: 'Kopi & Hearth',
  line: 'online',
  light: 'green',
  printers: [
    {
      id: 'printer-1',
      name: 'Kitchen printer',
      paperDots: 576,
      connection: { kind: 'network', host: '192.168.1.50', port: 9100 },
      state: 'ready',
      waiting: 0,
    },
    {
      id: 'printer-2',
      name: 'Bar printer',
      paperDots: 384,
      connection: { kind: 'network', host: '192.168.1.51', port: 9100 },
      state: 'unknown',
      waiting: 0,
    },
  ],
  lastPrinted: JOB,
  needsUpdate: false,
};
export const NEW: Snapshot = {
  ...{ isConnected: false, server: '', outlet: '', line: 'connecting', light: 'amber' },
  ...{ printers: [], lastPrinted: null, needsUpdate: false },
};

type Answers = Record<string, unknown>;
type Call = { command: string; args: Record<string, unknown> };
declare global {
  interface Window {
    calls: Call[];
    /** Changes what the core answers, and tells the page. */
    change: (answers: Answers) => void;
    send: (event: string, payload: unknown) => void;
  }
}

/** Plays the Rust side. An answer `{ fault }` is a refusal. */
export async function playCore(page: Page, answers: Answers) {
  const all = {
    jobs: [],
    managers: [{ id: 'aina', name: 'Aina' }, { id: 'siti', name: 'Siti' }],
    preview: `data:image/png;base64,${PICTURE}`,
    test_print: `data:image/png;base64,${PICTURE}`,
    find_printers: [],
    ...answers,
  };
  await page.addInitScript((given) => {
    const known: Record<string, unknown> = given;
    const callbacks = new Map<number, (message: unknown) => void>();
    const listeners = new Map<string, number[]>();
    let last = 0;
    window.calls = [];
    window.send = (event, payload) => {
      for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload });
    };
    window.change = (fresh) => {
      Object.assign(known, fresh);
      window.send('changed', null);
    };
    const invoke = async (command: string, args: Record<string, unknown> = {}) => {
      if (command === 'plugin:event|listen') {
        const event = args.event as string;
        listeners.set(event, [...(listeners.get(event) ?? []), args.handler as number]);
        return args.handler;
      }
      if (command.startsWith('plugin:event')) return null;
      window.calls.push({ command, args });
      const answer = known[command] as { fault?: unknown } | undefined;
      if (answer?.fault) throw answer.fault;
      return answer ?? null;
    };
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        invoke,
        transformCallback: (callback: (message: unknown) => void) => {
          callbacks.set(++last, callback);
          return last;
        },
        unregisterCallback: (id: number) => callbacks.delete(id),
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    });
    // In the program this is the notification of the operating system.
    window.Notification = class {
      static permission = 'granted';
      constructor(title: string, { body }: { body: string }) {
        window.calls.push({ command: 'notification', args: { title, body } });
      }
    } as unknown as typeof Notification;
    document.addEventListener('DOMContentLoaded', () => {
      const style = document.createElement('style');
      style.textContent = '*, *::before, *::after { animation: none !important; }';
      document.head.append(style);
    });
  }, all as Answers);
  await page.goto('/');
  await page.evaluate(() => document.fonts.ready);
}

/** What the page asked the core to do, without the questions. */
export const actions = (page: Page) =>
  page.evaluate(() =>
    window.calls.filter(
      ({ command }) => !['snapshot', 'jobs', 'managers', 'set_tray_words'].includes(command),
    ),
  );
