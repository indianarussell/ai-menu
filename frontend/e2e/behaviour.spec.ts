import { expect, test, type Page } from '@playwright/test';
import {
  basketLine,
  boardOf,
  DEEP_MENU,
  doorFor,
  FLOOR,
  MENU,
  mockApi,
  OUTLET,
  REQUESTS,
  round,
  SEAT,
  SHARED_SEAT,
} from './support/mock-api';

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
  const table = await mockApi(page, { placed, ...options });
  await page.goto('/menu');
  await card(page, LEMAK).getByRole('button', { name: 'Add', exact: true }).click();
  return table;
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
  const table = await openWithDish(page, {
    override: async (route, path, method) => {
      if (path !== '/guest/rounds' || method !== 'POST') return false;
      table.soldOut.add(dish.id);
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
      await has('Tables'),
      await has('Table QRs'),
    ];
  }
  //                 accept ready  cancel edit   menu   settings tables codes
  expect(seen).toEqual({
    owner: [true, true, true, true, true, true, true, true],
    cashier: [true, true, true, true, true, false, true, true],
    waiter: [true, false, true, true, false, false, true, true],
    kitchen: [false, true, false, false, true, false, false, false],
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
    dialog.getByText('This cancels an accepted order worth RM 18.90.'),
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

test('the table comes from the scan, never from the address', async ({ page }) => {
  const scanned: unknown[] = [];
  const table = await mockApi(page, {
    seat: null,
    override: async (route, path, method) => {
      if (path !== '/guest/session' || method !== 'POST') return false;
      scanned.push(route.request().postDataJSON());
      table.seat = SEAT;
      await route.fulfill({ status: 204 });
      return true;
    },
  });
  await page.goto('/menu?table=4');
  await expect(page.getByText('Please scan the QR on your table')).toBeVisible();
  await page.goto('/t/qrkeyoftable04');
  await expect(page.getByText('Table 4 · Tap any dish to add')).toBeVisible();
  await expect(page).toHaveURL(/\/menu$/);
  expect(scanned).toEqual([{ qrKey: 'qrkeyoftable04' }]);
});

test("a friend's dishes are in the basket, but only they can change them", async ({ page }) => {
  const sent: unknown[] = [];
  const friend = { guestId: 'mei', isMine: false };
  await mockApi(page, {
    placed,
    seat: SHARED_SEAT,
    basket: [basketLine(LEMAK), basketLine(LAKSA, friend)],
    override: (route, path, method) => {
      if (path === '/guest/rounds' && method === 'POST') sent.push(route.request().postDataJSON());
      return false;
    },
  });
  await page.goto('/menu');
  await expect(page.getByText('2 items · Table 4')).toBeVisible();
  // The card counts only what this phone added.
  await expect(card(page, LAKSA).getByRole('button', { name: 'Add', exact: true })).toBeVisible();
  await openBasket(page);
  await expect(page.getByRole('button', { name: `Increase ${LEMAK}` })).toBeVisible();
  await expect(page.getByRole('button', { name: `Increase ${LAKSA}` })).toHaveCount(0);
  await page.getByRole('button', { name: /^Send only mine/ }).click();
  await expect(page.getByText('Order #109 sent to kitchen!')).toBeVisible();
  await expect(page.getByText('1 item · Table 4')).toBeVisible();
  expect(sent).toEqual([{ lineIds: [basketLine(LEMAK).id] }]);
});

test('two people send at once: the second is told, and nothing is ordered twice', async ({ page }) => {
  await openWithDish(page, {
    override: async (route, path, method) => {
      if (path !== '/guest/rounds' || method !== 'POST') return false;
      await route.fulfill({ status: 409, json: { code: 'basket_already_sent', message: '' } });
      return true;
    },
  });
  await openBasket(page);
  await send(page);
  await expect(page.getByText('Already sent by someone at your table')).toBeVisible();
});

test('a table closed while the menu is open says so', async ({ page }) => {
  let isClosed = false;
  await mockApi(page, {
    override: async (route, path) => {
      if (!isClosed || !path.startsWith('/guest/')) return false;
      await route.fulfill({ status: 401, json: { code: 'session_closed', message: '' } });
      return true;
    },
  });
  await page.goto('/menu');
  await expect(card(page, LEMAK)).toBeVisible();
  isClosed = true;
  await card(page, LEMAK).getByRole('button', { name: 'Add', exact: true }).click();
  await expect(page.getByText('This table has been closed')).toBeVisible();
});

test('taps without a connection are kept and sent later', async ({ page }) => {
  let isDown = true;
  const table = await openWithDish(page, {
    override: async (route, path) => {
      if (!isDown || !path.startsWith('/guest/basket/lines/')) return false;
      await route.abort();
      return true;
    },
  });
  await expect(page.getByText('1 item · Table 4')).toBeVisible();
  await page.reload();
  await expect(page.getByText('1 item · Table 4')).toBeVisible();
  expect(table.lines).toEqual([]);
  isDown = false;
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect.poll(() => table.lines.map((line) => line.name)).toEqual([LEMAK]);
});

test('asking for the bill', async ({ page }) => {
  const asked: unknown[] = [];
  await mockApi(page, {
    override: async (route, path) => {
      if (path !== '/guest/service-requests') return false;
      asked.push(route.request().postDataJSON());
      await route.fulfill({ status: 204 });
      return true;
    },
  });
  await page.goto('/menu');
  await page.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await page.getByRole('button', { name: 'Ask for the bill' }).click();
  await expect(page.getByText('Our staff have been told')).toBeVisible();
  expect(asked).toEqual([{ kind: 'bill' }]);
});

test('staff answer a request, split a bill and close a table', async ({ page }) => {
  const calls: [string, unknown][] = [];
  let floor = { ...FLOOR, requests: REQUESTS };
  await mockApi(page, {
    door: doorFor('waiter'),
    override: async (route, path, method) => {
      if (path === '/tables') {
        await route.fulfill({ json: floor });
        return true;
      }
      if (method !== 'POST' || !/^\/(sessions|service-requests)\//.test(path)) return false;
      calls.push([path, route.request().postDataJSON()]);
      if (path.endsWith('/acknowledge')) floor = { ...floor, requests: [REQUESTS[1]!] };
      // Everything moved, so there is nothing left to pay here.
      if (path.endsWith('/split')) {
        const empty = { orders: 0, openOrders: 0, totalSen: 0, dueSen: 0 };
        floor = {
          ...floor,
          parties: floor.parties.map((party) =>
            party.id === 'party-4' ? { ...party, ...empty } : party,
          ),
        };
      }
      if (path.endsWith('/close')) {
        floor = { ...floor, parties: floor.parties.filter((party) => party.id !== 'party-4') };
      }
      await route.fulfill({ json: { id: 'party-4', label: '8' } });
      return true;
    },
  });
  page.on('dialog', (dialog) => dialog.accept());
  await page.goto('/counter');
  const bill = page.locator('li').filter({ hasText: 'Table 7 asks for: the bill' });
  await bill.getByRole('button', { name: 'On My Way' }).click();
  await expect(bill).toHaveCount(0);

  await page.getByRole('button', { name: 'Tables', exact: true }).click();
  await page.getByRole('button', { name: /^Table 4 / }).click();
  await page.getByRole('button', { name: 'Split', exact: true }).click();
  await page.getByRole('button', { name: `One more ${LEMAK}` }).click();
  await page.getByRole('button', { name: '8', exact: true }).click();
  await expect(page.getByText('1 moved to Table 8')).toBeVisible();

  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await page.getByRole('button', { name: 'Close Table' }).click();
  await expect(page.getByRole('button', { name: /^Table 4 Vacant/ })).toBeVisible();
  expect(calls).toEqual([
    ['/service-requests/wish-1/acknowledge', {}],
    [
      '/sessions/party-4/split',
      { lines: [{ lineId: 'round-108-0', quantity: 1 }], to: { tableId: 'table-8' } },
    ],
    ['/sessions/party-4/close', {}],
  ]);
});

test('an order staff take is sent once, even after a lost reply', async ({ page }) => {
  const keys: (string | undefined)[] = [];
  await mockApi(page, {
    override: async (route, path) => {
      if (path !== '/sessions/party-4/rounds') return false;
      keys.push(route.request().headers()['idempotency-key']);
      if (keys.length === 1) await route.abort();
      else await route.fulfill({ status: 201, json: placed });
      return true;
    },
  });
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Tables', exact: true }).click();
  await page.getByRole('button', { name: /^Table 4 / }).click();
  await page.getByRole('button', { name: 'Take Order' }).click();
  await page.getByLabel('Choose a dish…').selectOption({ label: `${LEMAK} — RM 18.90` });
  await page.getByRole('button', { name: /^Send Order/ }).click();
  await expect(page.getByRole('alert')).toBeVisible();
  await page.getByRole('button', { name: /^Send Order/ }).click();
  await expect(page.getByText('Order #109 sent for Table 4')).toBeVisible();
  expect(keys[0]).toBeTruthy();
  expect(keys[1]).toBe(keys[0]);
});

test('a diner picks a size once, and the next tap adds the same again', async ({ page }) => {
  const sent: unknown[] = [];
  await mockApi(page, {
    menu: DEEP_MENU,
    override: (route, path, method) => {
      if (method === 'PUT' && path.startsWith('/guest/basket')) {
        sent.push(route.request().postDataJSON());
      }
      return false;
    },
  });
  await page.goto('/menu');
  const latte = page.locator('main article').filter({ hasText: 'Pandan Latte' });
  await latte.getByRole('button', { name: 'Add', exact: true }).click();
  await page.getByRole('button', { name: /^Large/ }).click();
  await page.getByRole('button', { name: 'Hot', exact: true }).click();
  // One choice is allowed, so another tap swaps it.
  await page.getByRole('button', { name: /^Iced/ }).click();
  await page.getByRole('button', { name: /^Add to Basket/ }).click();
  await latte.getByRole('button', { name: /^Add one more/ }).click();
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByText('Large · Iced +RM 1.00')).toBeVisible();
  await expect(page.getByText('RM 31.00').first()).toBeVisible();
  expect(sent.at(-1)).toMatchObject({
    quantity: 2,
    wanted: { sizeId: 'size-large', optionIds: ['option-iced'], partIds: [] },
  });
});

test('the same dish with other extras is a separate line', async ({ page }) => {
  await mockApi(page, { menu: DEEP_MENU });
  await page.goto('/menu');
  const lemak = page.locator('main article').filter({ hasText: 'Nasi Lemak' });
  // Its extras are optional, so one tap is enough.
  await lemak.getByRole('button', { name: 'Add', exact: true }).click();
  await lemak.getByRole('button', { name: 'Customize / Add Note' }).click();
  await page.getByRole('button', { name: /^Fried egg/ }).click();
  await page.getByRole('button', { name: 'Add as a separate item' }).click();
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByText('Fried egg +RM 2.00')).toBeVisible();
  await expect(page.getByLabel('Increase Nasi Lemak Ayam Berempah')).toHaveCount(2);
  await expect(page.getByText('RM 42.19').first()).toBeVisible();
});

test('ordering again says what is missing and what costs more', async ({ page }) => {
  const served = round({
    number: 90,
    table: 4,
    status: 'served',
    minutesAgo: 30,
    lines: [{ dish: 'Nasi Lemak Ayam Berempah', quantity: 1 }],
  });
  await mockApi(page, {
    mine: [served],
    override: async (route, path) => {
      if (path !== '/guest/rounds/round-90/copy') return false;
      await route.fulfill({
        json: {
          added: 1,
          leftOut: [{ index: 1, dishId: 'x', name: 'Laksa', reason: 'sold_out' }],
          newPrices: [{ name: 'Nasi Lemak', oldSen: 1790, newSen: 1890 }],
        },
      });
      return true;
    },
  });
  await page.goto('/menu');
  await page.getByRole('button', { name: 'Order again' }).click();
  await expect(
    page.getByText('Added. Please check your basket before sending. Not available now: Laksa. New price: Nasi Lemak.'),
  ).toBeVisible();
  // Opened, never sent by itself.
  await expect(page.getByRole('heading', { name: 'Your Order Basket' })).toBeVisible();
});

test('the kitchen moves a ticket along at once, and takes it back when refused', async ({ page }) => {
  const taps: string[] = [];
  await mockApi(page, {
    outlet: { ...OUTLET, kitchenUsesScreen: true },
    door: doorFor('kitchen'),
    override: async (route, path, method) => {
      if (method !== 'POST' || !path.startsWith('/kitchen/')) return false;
      taps.push(path);
      await new Promise((done) => setTimeout(done, 400));
      await route.fulfill({ status: 409, json: { code: 'invalid_transition', message: '' } });
      return true;
    },
  });
  await page.goto('/kitchen');
  const ticket = page.locator('article').filter({ hasText: 'Salted Egg Buttermilk Chicken' });
  await ticket.getByRole('button', { name: 'Start' }).click();
  await expect(ticket.getByRole('button', { name: 'Ready' })).toBeVisible();
  await expect(page.getByText('Someone else just changed this.')).toBeVisible();
  await expect(ticket.getByRole('button', { name: 'Start' })).toBeVisible();
  expect(taps).toEqual(['/kitchen/tickets/ticket-109-kitchen/start']);
  // No prices in the kitchen.
  await expect(page.locator('main')).not.toContainText('RM');
});

test('a waiter cannot open the kitchen screen', async ({ page }) => {
  await mockApi(page, { outlet: { ...OUTLET, kitchenUsesScreen: true }, door: doorFor('waiter') });
  await page.goto('/kitchen');
  await expect(page.locator('main article')).toHaveCount(0);
  await page.goto('/counter');
  await expect(page.getByText('Active Orders')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Kitchen Screen' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: /^Kitchen pace/ })).toHaveCount(0);
});

test('an edit keeps the price of a dish that was ordered with choices', async ({ page }) => {
  const order = round({
    number: 91,
    table: 4,
    status: 'new',
    minutesAgo: 1,
    lines: [{ dish: 'Gula Melaka Pandan Latte', quantity: 1 }],
  });
  const wanted = { sizeId: 'size-regular', optionIds: ['option-hot'], partIds: [] };
  order.lines[0] = {
    ...order.lines[0]!,
    dishId: DEEP_MENU.dishes.find(({ name }) => name === 'Gula Melaka Pandan Latte')!.id,
    // It was cheaper when the diner ordered it.
    unitPriceSen: 1000,
    choices: [
      { kind: 'size', id: 'size-regular', name: 'Regular', priceSen: 0 },
      { kind: 'option', id: 'option-hot', name: 'Hot', priceSen: 0 },
    ],
  };
  let body: { lines: object[] } | undefined;
  await mockApi(page, {
    menu: DEEP_MENU,
    board: boardOf([order]),
    override: async (route, path, method) => {
      if (method !== 'PATCH' || path !== '/rounds/round-91') return false;
      body = route.request().postDataJSON();
      await route.fulfill({ json: order });
      return true;
    },
  });
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Edit / Swap Before Accepting' }).click();
  await expect(page.getByText('RM 10.00 each')).toBeVisible();
  await page.getByRole('button', { name: 'Change choices' }).click();
  await page.getByRole('button', { name: /^Large/ }).click();
  await expect(page.getByText('RM 14.50 each')).toBeVisible();
  await page.getByRole('button', { name: /^Regular/ }).click();
  await expect(page.getByText('RM 10.00 each')).toBeVisible();
  await page.getByRole('button', { name: 'Save Changes' }).click();
  await expect.poll(() => body?.lines[0]).toMatchObject({ id: 'round-91-0', wanted });
});

test('a dish from the AI waiter that needs a choice asks for it in front of the chat', async ({ page }) => {
  const latte = DEEP_MENU.dishes.find(({ sizes }) => sizes.length > 0)!;
  await mockApi(page, {
    menu: DEEP_MENU,
    aiReply: {
      text: 'Which size?',
      mode: 'live',
      addedItems: [],
      removedItems: [],
      suggestedItemIds: [latte.id],
    },
  });
  await page.goto('/menu');
  await page.getByRole('button', { name: 'Ask AI Waiter' }).click();
  await page.getByRole('button', { name: "What's popular today?" }).click();
  const chat = page.locator('aside');
  await expect(chat.getByText('from RM 12.50')).toBeVisible();
  await chat.getByRole('button', { name: 'Add', exact: true }).click();
  await page.getByRole('button', { name: /^Large/ }).click({ timeout: 3_000 });
  await page.getByRole('button', { name: 'Hot', exact: true }).click();
  await page.getByRole('button', { name: /^Add to Basket/ }).click();
  await expect(chat.getByText('In Basket (1)')).toBeVisible();
  await page.getByRole('button', { name: 'Minimize AI Waiter' }).click();
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByText('AI Waiter Assisted')).toBeVisible();
});
