import { expect, test, type Page } from '@playwright/test';
import { boardOf, MENU, mockApi, round } from './support/mock-api';

const LEMAK = 'Nasi Lemak Ayam Berempah';
const LAKSA = 'Heritage Sarawak Laksa';
const placed = round({
  number: 109,
  table: 4,
  status: 'new',
  minutesAgo: 0,
  lines: [{ dish: LEMAK, quantity: 1 }],
});

const card = (page: Page, dish: string) => page.locator('main article').filter({ hasText: dish });

async function openWithDish(page: Page, options: Parameters<typeof mockApi>[1] = {}) {
  await mockApi(page, { placed, ...options });
  await page.goto('/menu?table=4');
  await card(page, LEMAK).getByRole('button', { name: 'Add', exact: true }).click();
}

const openBasket = (page: Page) => page.getByRole('button', { name: /View Basket/ }).click();
const send = (page: Page) => page.getByRole('button', { name: /^Send Order/ }).click();

test('refresh keeps the basket and the orders', async ({ page }) => {
  await openWithDish(page, { mine: [placed] });
  await expect(page.getByText('Order #109 · Sent to Kitchen · Table 4')).toBeVisible();
  await page.reload();
  await expect(page.getByText('1 item · Table 4')).toBeVisible();
  await expect(page.getByText('Order #109 · Sent to Kitchen · Table 4')).toBeVisible();
});

test('the same dish with another note stays a separate line', async ({ page }) => {
  await openWithDish(page);
  await card(page, LEMAK).getByRole('button', { name: /Customize/ }).click();
  await page.getByRole('button', { name: 'Less spicy' }).click();
  await page.getByRole('button', { name: 'Add as a separate item' }).click();
  await openBasket(page);
  const notes = page.getByPlaceholder(/^Special instructions/);
  await expect(notes).toHaveCount(2);
  await expect(notes.nth(0)).toHaveValue('');
  await expect(notes.nth(1)).toHaveValue('Less spicy');
});

test('sending again after a lost connection uses the same key', async ({ page }) => {
  const keys: (string | undefined)[] = [];
  await openWithDish(page, {
    override: async (route, path, method) => {
      if (path !== '/guest/rounds' || method !== 'POST') return false;
      keys.push(route.request().headers()['idempotency-key']);
      if (keys.length > 1) return false;
      await route.abort();
      return true;
    },
  });
  await openBasket(page);
  await send(page);
  await expect(page.getByText(/No connection. Tap Send again/)).toBeVisible();
  await send(page);
  await expect(page.getByText('Order #109 sent to kitchen!')).toBeVisible();
  expect(keys).toHaveLength(2);
  expect(keys[0]).toBeTruthy();
  expect(keys[1]).toBe(keys[0]);
});

test('a dish that sells out while ordering is named and can be removed', async ({ page }) => {
  const dish = MENU.dishes.find((other) => other.name === LEMAK)!;
  let soldOut = false;
  await openWithDish(page, {
    override: async (route, path, method) => {
      if (path === '/menu' && soldOut) {
        const dishes = MENU.dishes.map((other) =>
          other.id === dish.id ? { ...other, isAvailable: false } : other,
        );
        await route.fulfill({ json: { ...MENU, dishes } });
        return true;
      }
      if (path !== '/guest/rounds' || method !== 'POST') return false;
      soldOut = true;
      const lines = [{ index: 0, dishId: dish.id, name: dish.name }];
      await route.fulfill({ status: 422, json: { code: 'lines_unavailable', message: '', lines } });
      return true;
    },
  });
  await card(page, LAKSA).getByRole('button', { name: 'Add', exact: true }).click();
  await openBasket(page);
  await send(page);
  await expect(page.getByText(`Just sold out: ${LEMAK}`)).toBeVisible();
  await expect(page.getByRole('button', { name: /^Send Order/ })).toBeDisabled();
  await page.getByRole('button', { name: 'Remove Sold-Out Dishes' }).click();
  await expect(page.getByRole('button', { name: /^Send Order/ })).toBeEnabled();
});

test('the menu never asks where the diner is', async ({ page }) => {
  await page.addInitScript(() => {
    navigator.geolocation.getCurrentPosition = () => {
      document.title = 'ASKED';
      throw new Error('asked for the location');
    };
  });
  await openWithDish(page);
  await page.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await expect(page).toHaveTitle('Kopi & Hearth · Menu');
});

test('diners see no way into the staff screens', async ({ page }) => {
  const scripts: string[] = [];
  page.on('response', (response) => {
    if (response.url().endsWith('.js')) scripts.push(response.url());
  });
  await openWithDish(page);
  await page.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await expect(page.getByText(/Counter Dashboard|Table QR/)).toHaveCount(0);
  await expect(page.locator('a[href*="/counter"], a[href*="/admin"]')).toHaveCount(0);
  expect(scripts.filter((url) => /CounterPage|SettingsPage|staff/.test(url))).toEqual([]);
});

test('the language stays chosen after a refresh', async ({ page }) => {
  await openWithDish(page);
  await page.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await page.getByRole('button', { name: 'Bahasa Melayu' }).click();
  await expect(page.getByPlaceholder('Cari menu...')).toBeVisible();
  await page.reload();
  await expect(page.getByPlaceholder('Cari menu...')).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'ms');
});

test('cancelling an order needs a reason', async ({ page }) => {
  const sent: unknown[] = [];
  await mockApi(page, {
    board: boardOf([placed]),
    override: async (route, path) => {
      if (path !== `/rounds/${placed.id}/cancel`) return false;
      sent.push(route.request().postDataJSON());
      await route.fulfill({ json: { ...placed, status: 'cancelled', version: 2 } });
      return true;
    },
  });
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Cancel order', exact: true }).click();
  const confirm = page.getByRole('button', { name: 'Cancel Order', exact: true });
  await expect(confirm).toBeDisabled();
  await page.getByRole('button', { name: 'Wrong table' }).click();
  await confirm.click();
  await expect(page.getByText('Order #109 cancelled')).toBeVisible();
  expect(sent).toEqual([{ version: 1, reason: 'Wrong table' }]);
});

test('staff hear when someone else changed the order first', async ({ page }) => {
  await mockApi(page, {
    board: boardOf([placed]),
    override: async (route, path) => {
      if (path !== `/rounds/${placed.id}/accept`) return false;
      await route.fulfill({ status: 409, json: { code: 'version_conflict', message: '' } });
      return true;
    },
  });
  await page.goto('/counter');
  await page.getByRole('button', { name: /Accept & Prepare/ }).click();
  await expect(page.getByText(/Someone else just changed this/)).toBeVisible();
});

test('closing the key question leaves a sign-in button, not more questions', async ({ page }) => {
  let questions = 0;
  page.on('dialog', async (dialog) => {
    questions += 1;
    await dialog.dismiss();
  });
  await mockApi(page, {
    override: async (route, path) => {
      if (path !== '/rounds') return false;
      await route.fulfill({ status: 401, json: { code: 'not_signed_in', message: '' } });
      return true;
    },
  });
  await page.goto('/counter');
  await expect(page.getByRole('button', { name: 'Sign In' })).toBeVisible();
  expect(questions).toBe(1);
});
