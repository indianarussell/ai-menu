import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, type Page, type Route } from '@playwright/test';
import type { AiReply, Board, Menu, Outlet, Round, RoundStatus, Settings, Weather } from '../../src/api/client';
import menuFile from './menu.json' with { type: 'json' };

/** Screens show times and "x minutes ago", so the clock has to stand still. */
export const NOW = new Date('2026-12-30T12:30:00+08:00');

/** What the server answers after `posctl seed-demo`. */
export const MENU = menuFile as Menu;

export const OUTLET: Outlet = {
  name: 'Kopi & Hearth',
  address: '',
  openingHours: '',
  serviceChargeBp: 0,
  taxes: [{ class: 'fnb', rateBp: 600 }],
  kitchenUsesScreen: false,
};

export const SETTINGS: Settings = {
  name: 'Kopi & Hearth',
  address: '12 Jalan Contoh, 94300 Kota Samarahan',
  openingHours: '8 am to 10 pm',
  receiptNote: 'Terima kasih!',
  locationLabel: 'Kota Samarahan',
  latitude: 1.4596,
  longitude: 110.4272,
  sstNumber: 'W10-1808-32000001',
  foodTaxBp: 600,
  alcoholTaxBp: 800,
  serviceChargeBp: 0,
  kitchenUsesScreen: false,
  version: 1,
};

const WEATHER: Weather = {
  condition: 'Hot & Sunny',
  mood: 'hot',
  tempC: 31,
  humidity: 74,
  locationLabel: 'Kota Samarahan',
  isLive: true,
};

type RoundInput = {
  number: number;
  table: number;
  status: RoundStatus;
  minutesAgo: number;
  lines: { dish: string; quantity: number; note?: string; swappedFrom?: string }[];
  extra?: Partial<Round>;
};

export function round(input: RoundInput): Round {
  const id = `round-${input.number}`;
  const lines = input.lines.map((line, i) => {
    const dish = MENU.dishes.find((other) => other.name === line.dish);
    if (!dish) throw new Error(`No dish called ${line.dish} in menu.json`);
    return {
      id: `${id}-${i}`,
      dishId: dish.id,
      name: dish.name,
      unitPriceSen: dish.priceSen,
      quantity: line.quantity,
      note: line.note ?? '',
      lineTotalSen: dish.priceSen * line.quantity,
      swappedFrom: line.swappedFrom ?? null,
    };
  });
  const netSen = lines.reduce((sum, line) => sum + line.lineTotalSen, 0);
  const amountSen = Math.round(netSen * 0.06);
  const at = new Date(NOW.getTime() - input.minutesAgo * 60_000).toISOString();
  return {
    id,
    orderNumber: input.number,
    tableLabel: String(input.table),
    status: input.status,
    source: 'qr',
    lines,
    totals: {
      netSen,
      serviceChargeSen: 0,
      taxes: [{ class: 'fnb', rateBp: 600, amountSen }],
      totalSen: netSen + amountSen,
    },
    counterNote: '',
    createdAt: at,
    updatedAt: at,
    version: 1,
    ...input.extra,
  };
}

export const COUNTER_EDIT: Partial<Round> = {
  counterNote: 'Out of tiger prawns today',
  lastEdit: { at: NOW.toISOString(), summary: 'Swapped 1 dish' },
};

const ROUNDS: Round[] = [
  round({ number: 108, table: 4, status: 'new', minutesAgo: 0, lines: [
    { dish: 'Nasi Lemak Ayam Berempah', quantity: 2, note: 'Less spicy' },
    { dish: 'Heritage Sarawak Laksa', quantity: 1 },
  ] }),
  round({ number: 107, table: 7, status: 'new', minutesAgo: 8, extra: { source: 'ai_waiter' }, lines: [
    { dish: 'Smoked Duck Aglio Olio', quantity: 1 },
  ] }),
  round({ number: 106, table: 2, status: 'preparing', minutesAgo: 12, extra: COUNTER_EDIT, lines: [
    { dish: 'Salted Egg Buttermilk Chicken', quantity: 1, swappedFrom: 'Heritage Sarawak Laksa' },
  ] }),
  round({ number: 105, table: 1, status: 'ready', minutesAgo: 20, lines: [
    { dish: 'Roasted Chicken & Pesto Melt', quantity: 2 },
  ] }),
  round({ number: 104, table: 5, status: 'served', minutesAgo: 75, lines: [
    { dish: 'Nasi Lemak Ayam Berempah', quantity: 1 },
  ] }),
  round({ number: 103, table: 3, status: 'cancelled', minutesAgo: 90, extra: { voidReason: 'Wrong table' }, lines: [
    { dish: 'Heritage Sarawak Laksa', quantity: 1 },
  ] }),
];

/** Figures as the server counts them: before tax, without cancelled orders. */
export function boardOf(rounds: Round[]): Board {
  const count = (...states: RoundStatus[]) =>
    rounds.filter((other) => states.includes(other.status)).length;
  return {
    businessDate: '2026-12-30',
    figures: {
      active: count('new', 'confirmed', 'preparing', 'ready'),
      waiting: count('new'),
      served: count('served', 'completed'),
      orderValueSen: rounds
        .filter((other) => other.status !== 'cancelled')
        .reduce((sum, other) => sum + other.totals.netSen, 0),
    },
    rounds,
  };
}
export const BOARD = boardOf(ROUNDS);

const font = (path: string) =>
  readFileSync(fileURLToPath(new URL(`../../node_modules/@fontsource-variable/${path}`, import.meta.url)));
const FRAUNCES = font('fraunces/files/fraunces-latin-opsz-normal.woff2');
const JAKARTA = font('plus-jakarta-sans/files/plus-jakarta-sans-latin-wght-normal.woff2');
const FONT_CSS = `
@font-face { font-family: 'Fraunces'; font-weight: 100 900; src: url(https://fonts.gstatic.com/fraunces.woff2) format('woff2'); }
@font-face { font-family: 'Plus Jakarta Sans'; font-weight: 200 800; src: url(https://fonts.gstatic.com/jakarta.woff2) format('woff2'); }
`;

type MockOptions = {
  menu?: Menu;
  outlet?: Outlet;
  board?: Board;
  /** What the server answers when the diner sends their basket. */
  placed?: Round;
  /** Orders this phone already has. */
  mine?: Round[];
  aiReply?: AiReply;
  /** Answers first. Return false to use the usual answer. */
  override?: (route: Route, path: string, method: string) => Promise<boolean> | boolean;
};

/** Answers every request the page makes, so no test touches a network. */
export async function mockApi(page: Page, options: MockOptions = {}) {
  await page.clock.setFixedTime(NOW);
  await page.addInitScript(() => {
    // Anything still moving when the picture is taken would shift it by a pixel.
    document.addEventListener('DOMContentLoaded', () => {
      const style = document.createElement('style');
      style.textContent =
        '*, *::before, *::after { animation: none !important; scroll-behavior: auto !important; }';
      document.head.append(style);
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

  let mine = options.mine ?? [];
  await page.route('**/api/**', async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace('/api', '');
    const method = request.method();
    if (await options.override?.(route, path, method)) return;
    switch (`${method} ${path}`) {
      case 'GET /menu':
        return route.fulfill({ json: options.menu ?? MENU });
      case 'GET /outlet':
        return route.fulfill({ json: options.outlet ?? OUTLET });
      case 'GET /weather':
        return route.fulfill({ json: WEATHER });
      case 'GET /events':
        return route.fulfill({ contentType: 'text/event-stream', body: 'event: hello\ndata: {}\n\n' });
      case 'GET /guest/rounds':
        return route.fulfill({ json: mine });
      case 'POST /guest/rounds':
        mine = options.placed ? [options.placed] : [];
        return route.fulfill({ status: 201, json: options.placed });
      case 'POST /guest/basket/quote':
        return route.fulfill({ json: quote(request.postDataJSON().lines, options.outlet ?? OUTLET) });
      case 'POST /guest/ai/messages':
        return route.fulfill({ json: options.aiReply });
      case 'POST /guest/ai/added':
        return route.fulfill({ status: 204 });
      case 'GET /rounds':
        return route.fulfill({ json: options.board ?? BOARD });
      case 'GET /admin/settings':
        return route.fulfill({ json: SETTINGS });
      default:
        throw new Error(`The page called ${method} ${path}, which has no mock`);
    }
  });
}

function quote(lines: { dishId: string; quantity: number }[], outlet: Outlet) {
  const netSen = lines.reduce(
    (sum, line) =>
      sum + line.quantity * (MENU.dishes.find((dish) => dish.id === line.dishId)?.priceSen ?? 0),
    0,
  );
  const serviceChargeSen = Math.round((netSen * outlet.serviceChargeBp) / 10_000);
  const taxes = outlet.taxes
    .filter((tax) => tax.class === 'fnb')
    .map((tax) => ({ ...tax, amountSen: Math.round((netSen * tax.rateBp) / 10_000) }));
  const totalSen = netSen + serviceChargeSen + taxes.reduce((sum, tax) => sum + tax.amountSen, 0);
  return { totals: { netSen, serviceChargeSen, taxes, totalSen }, unavailable: [] };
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
  // Chinese letters come from the computer's own fonts, so they are covered.
  await expect(page).toHaveScreenshot(`${name}.png`, {
    fullPage,
    mask: [page.locator('button[lang=zh]')],
    maskColor: '#ffffff',
  });
}
