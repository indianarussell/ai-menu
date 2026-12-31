import { expect, test, type Page } from '@playwright/test';
import { boardOf, doorFor, MENU, mockApi, round } from './support/mock-api';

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

test('a PIN opens the board, and a wrong one says how many tries are left', async ({ page }) => {
  let door = doorFor(null);
  const pins: string[] = [];
  await mockApi(page, {
    override: async (route, path) => {
      if (path === '/staff/door') {
        await route.fulfill({ json: door });
        return true;
      }
      if (path !== '/staff/sign-in') return false;
      const { pin, staffId } = route.request().postDataJSON();
      pins.push(pin);
      expect(staffId).toBe('ben');
      if (pin !== '480213') {
        await route.fulfill({
          status: 401,
          json: { code: 'wrong_pin', message: '', triesLeft: 4 },
        });
      } else {
        door = doorFor('cashier');
        await route.fulfill({ status: 204 });
      }
      return true;
    },
  });
  await page.goto('/staff');
  await page.getByRole('button', { name: 'Ben' }).click();
  for (const digit of '111222')
    await page.getByRole('button', { name: digit, exact: true }).click();
  await expect(page.getByText('That PIN is not right. 4 tries left.')).toBeVisible();
  // The dots are empty again, and a keyboard works too.
  await expect(page.getByRole('status', { name: '0 of 6 digits entered' })).toBeVisible();
  await page.keyboard.type('480213');
  await expect(page.getByRole('heading', { name: 'Counter Order Board' })).toBeVisible();
  await expect(page).toHaveURL(/\/counter$/);
  expect(pins).toEqual(['111222', '480213']);
});

test('each role sees only the buttons it may use', async ({ page }) => {
  const board = boardOf([
    placed,
    round({
      number: 110,
      table: 5,
      status: 'preparing',
      minutesAgo: 1,
      lines: [{ dish: LEMAK, quantity: 1 }],
    }),
  ]);
  const seen: Record<string, boolean[]> = {};
  for (const role of ['owner', 'cashier', 'waiter', 'kitchen'] as const) {
    await page.unrouteAll({ behavior: 'ignoreErrors' });
    await mockApi(page, { board, door: doorFor(role) });
    await page.goto('/counter');
    await expect(page.getByText('#110')).toBeVisible();
    const has = async (name: string | RegExp) =>
      (await page.getByRole('button', { name }).count()) +
        (await page.getByRole('link', { name }).count()) >
      0;
    seen[role] = [
      await has(/Accept & Prepare/),
      await has(/Mark Ready/),
      await has('Cancel order'),
      await has(/^Edit \//),
      await has('Menu Manager'),
      await has('Settings'),
    ];
  }
  //                 accept ready  cancel edit   menu   settings
  expect(seen).toEqual({
    owner: [true, true, true, true, true, true],
    cashier: [true, true, true, true, true, false],
    waiter: [true, false, true, true, false, false],
    kitchen: [false, true, false, false, true, false],
  });
});

test('a void waits for a manager, then goes through by itself', async ({ page }) => {
  const order = round({
    number: 110,
    table: 5,
    status: 'preparing',
    minutesAgo: 1,
    lines: [{ dish: LEMAK, quantity: 1 }],
  });
  const cancels: unknown[] = [];
  let asked: unknown;
  await mockApi(page, {
    board: boardOf([order]),
    door: doorFor('cashier'),
    override: async (route, path) => {
      if (path === '/staff/approvals') {
        asked = route.request().postDataJSON();
        await route.fulfill({ status: 201, json: { id: 'grant-1' } });
        return true;
      }
      if (path !== `/rounds/${order.id}/cancel`) return false;
      const body = route.request().postDataJSON();
      cancels.push(body);
      await route.fulfill(
        body.approvalId
          ? { json: { ...order, status: 'cancelled', version: 2 } }
          : { status: 403, json: { code: 'approval_needed', message: '', amountSen: 1890 } },
      );
      return true;
    },
  });
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Cancel order', exact: true }).click();
  await page.getByRole('button', { name: 'Out of stock' }).click();
  await page.getByRole('button', { name: 'Cancel Order', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Manager Approval' });
  await expect(
    dialog.getByText('This takes RM 18.90 off an order the kitchen already has.'),
  ).toBeVisible();
  // Aina owns the place and Siti is an approver. Ben and Raj can't approve.
  await expect(dialog.getByRole('button', { name: /^(Ben|Raj)$/ })).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Siti' }).click();
  await page.keyboard.type('480213');
  await expect(page.getByText('Order #110 cancelled')).toBeVisible();
  await expect(dialog).toBeHidden();
  expect(asked).toEqual({
    action: 'void_round',
    targetId: order.id,
    amountSen: 1890,
    staffId: 'siti',
    pin: '480213',
  });
  expect(cancels).toEqual([
    { version: 1, reason: 'Out of stock' },
    { version: 1, reason: 'Out of stock', approvalId: 'grant-1' },
  ]);
});

test('a cancelled device goes back to the start at its next tap', async ({ page }) => {
  let door = doorFor('owner');
  await mockApi(page, {
    board: boardOf([placed]),
    override: async (route, path) => {
      if (path === '/staff/door') {
        await route.fulfill({ json: door });
        return true;
      }
      if (!path.endsWith('/accept')) return false;
      door = { deviceName: null, signedIn: null, people: [], needsOwner: false };
      await route.fulfill({ status: 401, json: { code: 'not_signed_in', message: '' } });
      return true;
    },
  });
  await page.goto('/counter');
  await page.getByRole('button', { name: /Accept & Prepare/ }).click();
  await expect(page.getByRole('heading', { name: 'Set Up This Device' })).toBeVisible();
  await expect(page.getByText('#109')).toHaveCount(0);
});
