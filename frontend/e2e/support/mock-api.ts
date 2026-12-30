import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, type Page } from '@playwright/test';
import { MENU_ITEMS } from '../../src/data/menuItems.js';

/** Screens show times and "x minutes ago", so the clock has to stand still. */
export const NOW = new Date('2026-12-30T12:30:00+08:00');

export type OrderStatus = 'new' | 'preparing' | 'ready' | 'completed' | 'cancelled';
type Json = Record<string, unknown>;

type OrderInput = {
  number: number;
  table: number;
  status: OrderStatus;
  minutesAgo: number;
  lines: { id: string; quantity: number; note?: string; swappedFrom?: string }[];
  source?: string;
  extra?: Json;
};

const round2 = (n: number) => Math.round((n + Number.EPSILON) * 100) / 100;

/** The same shape `legacy-backend/server/app.js` returns. */
export function order(input: OrderInput): Json {
  const orderId = `KH-${input.number}`;
  const items = input.lines.map((line, i) => {
    const dish = MENU_ITEMS.find((m) => m.id === line.id);
    if (!dish) throw new Error(`No dish called ${line.id} in the seed menu`);
    return {
      lineId: `${orderId}-L${i}`,
      menuItemId: dish.id,
      name: dish.name,
      unitPrice: dish.price,
      quantity: line.quantity,
      note: line.note ?? '',
      lineTotal: round2(dish.price * line.quantity),
      swappedFrom: line.swappedFrom ?? null,
    };
  });
  const subtotal = round2(items.reduce((sum, item) => sum + item.lineTotal, 0));
  const tax = round2(subtotal * 0.06);
  const at = new Date(NOW.getTime() - input.minutesAgo * 60_000).toISOString();
  return {
    orderId,
    orderNumber: input.number,
    tableNumber: input.table,
    items,
    subtotal,
    tax,
    serviceCharge: 0,
    total: round2(subtotal + tax),
    currency: 'MYR',
    status: input.status,
    source: input.source ?? 'QR Self-Order',
    createdAt: at,
    updatedAt: at,
    posSynced: false,
    ...input.extra,
  };
}

export const COUNTER_EDIT: Json = {
  modifiedByCounter: true,
  counterNote: 'Out of tiger prawns today',
  overrideHistory: [
    { at: NOW.toISOString(), previousTotal: 0, newTotal: 0, summary: 'Swapped 1 dish', note: '' },
  ],
};

export const BOARD: Json[] = [
  order({ number: 108, table: 4, status: 'new', minutesAgo: 0, lines: [
    { id: 'nasi-lemak-aym', quantity: 2, note: 'Less spicy' },
    { id: 'sarawak-laksa', quantity: 1 },
  ] }),
  order({ number: 107, table: 7, status: 'new', minutesAgo: 8, source: 'AI Waiter Assisted', lines: [
    { id: 'smoked-duck-aglio', quantity: 1 },
  ] }),
  order({ number: 106, table: 2, status: 'preparing', minutesAgo: 12, extra: COUNTER_EDIT, lines: [
    { id: 'buttermilk-chicken-bowl', quantity: 1, swappedFrom: 'Heritage Sarawak Laksa' },
  ] }),
  order({ number: 105, table: 1, status: 'ready', minutesAgo: 20, lines: [
    { id: 'sourdough-chicken-melt', quantity: 2 },
  ] }),
  order({ number: 104, table: 5, status: 'completed', minutesAgo: 75, lines: [
    { id: 'nasi-lemak-aym', quantity: 1 },
  ] }),
  order({ number: 103, table: 3, status: 'cancelled', minutesAgo: 90, lines: [
    { id: 'sarawak-laksa', quantity: 1 },
  ] }),
];

const font = (path: string) =>
  readFileSync(fileURLToPath(new URL(`../../node_modules/@fontsource-variable/${path}`, import.meta.url)));
const FRAUNCES = font('fraunces/files/fraunces-latin-opsz-normal.woff2');
const JAKARTA = font('plus-jakarta-sans/files/plus-jakarta-sans-latin-wght-normal.woff2');
const FONT_CSS = `
@font-face { font-family: 'Fraunces'; font-weight: 100 900; src: url(https://fonts.gstatic.com/fraunces.woff2) format('woff2'); }
@font-face { font-family: 'Plus Jakarta Sans'; font-weight: 200 800; src: url(https://fonts.gstatic.com/jakarta.woff2) format('woff2'); }
`;

type MockOptions = {
  menu?: Json[];
  board?: Json[];
  /** What the server answers when the diner sends their basket. */
  placedOrder?: Json;
};

/** Answers every request the page makes, so no test touches a network. */
export async function mockApi(page: Page, options: MockOptions = {}) {
  await page.clock.setFixedTime(NOW);
  await page.addInitScript(() => {
    sessionStorage.setItem('counterKey', 'test');
    // Smooth scrolling would still be moving when the picture is taken.
    document.addEventListener('DOMContentLoaded', () => {
      document.documentElement.style.setProperty('scroll-behavior', 'auto', 'important');
    });
  });

  await page.route('https://fonts.googleapis.com/**', (route) =>
    route.fulfill({ contentType: 'text/css', body: FONT_CSS }));
  await page.route('https://fonts.gstatic.com/**', (route) =>
    route.fulfill({
      contentType: 'font/woff2',
      headers: { 'access-control-allow-origin': '*' },
      body: route.request().url().includes('fraunces') ? FRAUNCES : JAKARTA,
    }));
  await page.route('https://api.open-meteo.com/**', (route) =>
    route.fulfill({
      json: { current: { temperature_2m: 31, relative_humidity_2m: 74, weather_code: 1 } },
      headers: { 'access-control-allow-origin': '*' },
    }));

  await page.route('**/api/**', async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;
    if (path === '/api/menu') return route.fulfill({ json: options.menu ?? MENU_ITEMS });
    if (path === '/api/orders' && request.method() === 'POST') {
      return route.fulfill({ status: 201, json: { ...options.placedOrder, token: 'token-1' } });
    }
    if (path === '/api/orders') return route.fulfill({ json: options.board ?? BOARD });
    if (path === '/api/my-orders') {
      return route.fulfill({ json: options.placedOrder ? [options.placedOrder] : [] });
    }
    // The AI answers from its built-in rules when the model can't be reached.
    if (path === '/api/gemini') return route.fulfill({ status: 503, json: {} });
    throw new Error(`The page called ${request.method()} ${path}, which has no mock`);
  });
}

/** Waits for fonts and pictures, so a screenshot never catches them half loaded. */
export async function settled(page: Page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all(
      [...document.images].map((img) => {
        img.loading = 'eager';
        return img.decode().catch(() => undefined);
      }),
    );
  });
}

/**
 * Compares the page with its baseline picture. It goes back to the top first,
 * because a click can scroll the page behind a pop-up by a varying amount.
 */
export async function shoot(page: Page, name: string, fullPage = false) {
  await settled(page);
  await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }));
  await expect(page).toHaveScreenshot(`${name}.png`, { fullPage });
}
