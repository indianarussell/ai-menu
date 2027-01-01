import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test, type Browser, type BrowserContext, type Locator, type Page } from '@playwright/test';

const LEMAK = 'Nasi Lemak Ayam Berempah';
const LAKSA = 'Heritage Sarawak Laksa';

const card = (page: Page, dish: string) => page.locator('article').filter({ hasText: dish }).last();
const orderTicket = (page: Page, number: number) =>
  page.locator('article').filter({ hasText: `#${number}` });

const OWNER = { name: 'Aina', pin: '480213' };

/** Types a code from `posctl` or the owner's screen on a new device. */
async function register(page: Page, code: string, deviceName: string) {
  await page.goto('/staff');
  await page.getByLabel('Device code').fill(code);
  await page.getByLabel('Name for this device').fill(deviceName);
}

async function enterPin(page: Page, name: string, pin: string) {
  await page.getByRole('button', { name, exact: true }).click();
  await page.keyboard.type(pin);
  await expect(page.getByText('Active Orders')).toBeVisible();
}

/** The owner's tablet. The first test sets the restaurant up with it. */
let ownerTablet: BrowserContext;
test.beforeAll(async ({ browser }) => {
  ownerTablet = await browser.newContext();
  const page = await ownerTablet.newPage();
  const code = readFileSync(join(process.env.LIVE_TEST_FOLDER!, 'setup-code.txt'), 'utf8').trim();
  await register(page, code, 'Counter');
  await page.getByLabel('Your name').fill(OWNER.name);
  await page.getByLabel('Choose a 6-digit PIN').fill(OWNER.pin);
  await page.getByRole('button', { name: 'Set Up Device' }).click();
  await expect(page.getByText('Active Orders')).toBeVisible();
  await page.close();
});

/** Another tablet for the same owner, added with a code from the first one. */
async function openCounter(browser: Browser) {
  const owner = await ownerTablet.newPage();
  const page = await (await browser.newContext()).newPage();
  await addDevice(owner, page, 'Second tablet');
  await owner.close();
  page.on('dialog', (dialog) => dialog.accept());
  await enterPin(page, OWNER.name, OWNER.pin);
  return page;
}

async function addDevice(owner: Page, page: Page, name: string) {
  await owner.goto('/admin/staff');
  await owner.getByRole('button', { name: 'Add a Device' }).click();
  const code = await owner.getByText(/^[A-Z2-9]{4}-[A-Z2-9]{4}$/).textContent();
  await register(page, code ?? '', name);
  await page.getByRole('button', { name: 'Set Up Device' }).click();
  await expect(page.getByText('Who Is Using This?')).toBeVisible();
}

/** What the code on that table holds, as the owner's tablet sees it. */
async function qrKey(table: number): Promise<string> {
  const floor = await (await ownerTablet.request.get('/api/tables')).json();
  return floor.tables.find((other: { label: string }) => other.label === String(table)).qrKey;
}

/** A new phone scans the code on a table. */
async function openMenu(browser: Browser, table: number) {
  const page = await (await browser.newContext()).newPage();
  await page.goto(`/t/${await qrKey(table)}`);
  await expect(card(page, LEMAK)).toBeVisible();
  return page;
}

async function order(page: Page, dish: string) {
  await card(page, dish).getByRole('button', { name: 'Add', exact: true }).click();
  await page.getByRole('button', { name: /View Basket/ }).click();
  await page.getByRole('button', { name: /^Send Order/ }).click();
  await expect(page.getByText(/^Order #\d+ sent to kitchen!/)).toBeVisible();
}

// No test reloads a page: every change below has to arrive by itself.

test('an order goes from the table to served, live on both screens', async ({ browser }) => {
  const [counter, diner, neighbour] = [
    await openCounter(browser),
    await openMenu(browser, 4),
    await openMenu(browser, 5),
  ];
  await order(diner, LEMAK);

  await expect(counter.getByText(/New order received! Order #\d+ from Table 4/)).toBeVisible();
  const status = diner.getByText(/^Order #\d+ · /);
  const number = Number(/#(\d+)/.exec((await status.textContent()) ?? '')?.[1]);
  const ticket = orderTicket(counter, number);

  await ticket.getByRole('button', { name: /Accept & Prepare/ }).click();
  await expect(status).toContainText('Preparing Now');

  await ticket.getByRole('button', { name: /Edit \/ Override/ }).click();
  await counter.getByRole('button', { name: 'Swap item' }).click();
  await counter.getByLabel('Replace with another in-stock dish:').selectOption({ label: `${LAKSA} (RM 16.50)` });
  await counter.getByRole('button', { name: 'Save Changes' }).click();
  await expect(diner.getByText('Updated by Counter')).toBeVisible();
  await expect(ticket).toContainText('Swapped from');
  await expect(ticket).toContainText('RM 16.50');

  await ticket.getByRole('button', { name: /Mark Ready/ }).click();
  await expect(status).toContainText('Ready to Serve!');
  await ticket.getByRole('button', { name: /Mark Served/ }).click();
  await expect(status).toContainText('Served');
  await expect(neighbour.getByText(/^Order #\d+ · /)).toHaveCount(0);
});

test('two counters: the second to accept is told, and nothing breaks', async ({ browser }) => {
  const [first, second, diner] = [
    await openCounter(browser),
    await openCounter(browser),
    await openMenu(browser, 6),
  ];
  // The second counter hears nothing, as if its connection had stalled.
  await second.route('**/api/events', (route) => route.abort());
  await second.reload();
  await order(diner, LAKSA);
  const accept = { name: /Accept & Prepare/ };
  await second.reload();
  await expect(second.getByRole('button', accept)).toBeVisible();
  await first.getByRole('button', accept).click();
  await expect(first.getByRole('button', accept)).toHaveCount(0);
  await second.getByRole('button', accept).click();
  await expect(second.getByText(/Someone else just changed this/)).toBeVisible();
  await expect(second.getByRole('button', accept)).toHaveCount(0);
});

test('menu changes reach a diner who is looking at the menu', async ({ browser }) => {
  const [counter, diner] = [await openCounter(browser), await openMenu(browser, 7)];
  await counter.getByRole('button', { name: 'Menu Manager', exact: true }).click();

  await card(counter, LAKSA).getByRole('button', { name: 'Mark Sold Out' }).click();
  await expect(card(diner, LAKSA).getByText('Sold Out')).toBeVisible();

  // Another price, saved while the dish is sold out: it must stay sold out.
  await card(counter, LAKSA).getByRole('button', { name: 'Edit' }).click();
  await counter.getByLabel('Price (RM) *').fill('17.20');
  await counter.getByLabel('Halal status').selectOption('certified');
  await counter.getByRole('button', { name: 'Save Changes' }).click();
  await expect(card(diner, LAKSA)).toContainText('RM 17.20');
  await expect(card(diner, LAKSA)).toContainText('Halal certified');
  await expect(card(diner, LAKSA).getByText('Sold Out')).toBeVisible();

  await diner.getByRole('button', { name: 'Halal/No Pork' }).click();
  await expect(diner.getByText('1 dish', { exact: true })).toBeVisible();
});

test('a new dish with a photo, and a chip that promises a price', async ({ browser }) => {
  const [counter, diner] = [await openCounter(browser), await openMenu(browser, 8)];
  await counter.getByRole('button', { name: 'Menu Manager', exact: true }).click();
  await counter.getByRole('button', { name: 'Add New Food' }).click();
  await counter.getByLabel('Upload Photo').setInputFiles('public/images/nasi-lemak-640.webp');
  await expect(counter.getByAltText('Dish preview')).toBeVisible();
  await counter.getByLabel('Dish Name *').fill('Ujian Roti');
  await counter.getByLabel('Price (RM) *').fill('4.50');
  await counter.getByLabel(/Quick-Tap Remark Chips/).fill('Add egg +RM 2.00');
  await counter.getByRole('button', { name: 'Add to Live Menu' }).click();
  await expect(counter.getByText(/they can’t mention a price/)).toBeVisible();
  await counter.getByLabel(/Quick-Tap Remark Chips/).fill('Add egg');
  await counter.getByRole('button', { name: 'Add to Live Menu' }).click();
  await expect(card(diner, 'Ujian Roti')).toContainText('RM 4.50');
  const photo = card(diner, 'Ujian Roti').locator('img');
  await expect.poll(() => photo.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  expect(await photo.getAttribute('src')).toMatch(/^\/api\/photos\/[\da-f]+-640\.webp$/);
});

test('settings change the name and add SST on an open basket', async ({ browser }) => {
  const [counter, diner] = [await openCounter(browser), await openMenu(browser, 3)];
  await card(diner, LEMAK).getByRole('button', { name: 'Add', exact: true }).click();
  await diner.getByRole('button', { name: /View Basket/ }).click();
  await expect(diner.getByText(/^SST/)).toHaveCount(0);

  await counter.getByRole('link', { name: 'Settings' }).click();
  await counter.getByLabel('Outlet name').fill('Kedai Ujian');
  await counter.getByLabel('SST number').fill('W10-0000-00000000');
  await counter.getByRole('button', { name: 'Save Settings' }).click();
  await expect(diner.getByText('SST (6%)')).toBeVisible();
  await expect(diner.getByText('Kedai Ujian')).toBeVisible();
  await expect(diner.getByText('Total to Pay').locator('..')).toContainText('RM 20.03');
});

test('the AI waiter fills the basket with its built-in rules', async ({ browser }) => {
  const diner = await openMenu(browser, 2);
  await diner.getByRole('button', { name: 'Ask AI Waiter' }).click();
  await diner.getByPlaceholder(/Something spicy/).fill('Add two iced teh tarik');
  await diner.getByRole('button', { name: 'Send message' }).click();
  await expect(diner.getByText('Added 2× Iced Teh Tarik Gula Apong', { exact: true })).toBeVisible();
  await expect(diner.getByText('Simple answers for now.')).toBeVisible();
  await diner.getByRole('button', { name: /View basket & send order/ }).click();
  await expect(diner.getByRole('button', { name: /^Send Order/ })).toBeVisible();
});

test('a cashier needs the owner for a void, and the log shows both', async ({ browser }) => {
  const [owner, tablet, diner] = [
    await ownerTablet.newPage(),
    await (await browser.newContext()).newPage(),
    await openMenu(browser, 9),
  ];
  await owner.goto('/admin/staff');
  await owner.getByRole('button', { name: 'Add a Person' }).click();
  await owner.getByLabel('Name', { exact: true }).fill('Ben');
  await owner.getByLabel('PIN (6 digits)').fill('123456');
  await owner.getByRole('button', { name: 'Save' }).click();
  await expect(owner.getByText(/too easy to guess/)).toBeVisible();
  await owner.getByLabel('PIN (6 digits)').fill('770155');
  await owner.getByRole('button', { name: 'Save' }).click();
  await expect(owner.getByText('Saved Ben')).toBeVisible();

  await addDevice(owner, tablet, 'Waiter phone');
  await enterPin(tablet, 'Ben', '770155');
  await expect(tablet.getByRole('link', { name: 'Settings' })).toHaveCount(0);

  await order(diner, LEMAK);
  const ticket = tablet.locator('article').filter({ hasText: 'Table 9' });
  await ticket.getByRole('button', { name: /Accept & Prepare/ }).click();
  await ticket.getByRole('button', { name: 'Cancel order' }).click();
  await tablet.getByRole('button', { name: 'Out of stock' }).click();
  await tablet.getByRole('button', { name: 'Cancel Order', exact: true }).click();
  await expect(tablet.getByRole('dialog', { name: 'Manager Approval' })).toBeVisible();
  await tablet.keyboard.type('480214');
  await expect(tablet.getByText('That PIN is not right. 4 tries left.')).toBeVisible();
  await tablet.keyboard.type(OWNER.pin);
  await expect(tablet.getByText(/^Order #\d+ cancelled$/)).toBeVisible();
  await expect(diner.getByText(/Order Cancelled/)).toBeVisible();

  await owner.goto('/admin/audit');
  const entry = owner.locator('li').filter({ hasText: 'Voided accepted order' }).first();
  await expect(entry).toContainText('Ben');
  await expect(entry).toContainText('Approved by Aina');
  await expect(entry).toContainText('Out of stock');

  // The phone is lost. The owner cancels it, and it locks itself.
  await owner.goto('/admin/staff');
  owner.on('dialog', (dialog) => dialog.accept());
  await owner
    .locator('li')
    .filter({ hasText: 'Waiter phone' })
    .getByRole('button', { name: 'Cancel Device' })
    .click();
  await expect(tablet.getByRole('heading', { name: 'Set Up This Device' })).toBeVisible();
});

// The Laksa is sold out by now.
const CHICKEN = 'Salted Egg Buttermilk Chicken';
const basketBar = (page: Page, text: string) => page.getByText(text, { exact: true });
const addDish = (page: Page, dish: string) =>
  card(page, dish).getByRole('button', { name: 'Add', exact: true }).click();

/** When a text appears, by the page's own clock, so the test's own steps don't count. */
const whenShown = (page: Page, text: string) =>
  page.evaluate(
    (wanted) =>
      new Promise<number>((resolve) => {
        const observer = new MutationObserver(() => {
          if (!document.body.innerText.includes(wanted)) return;
          observer.disconnect();
          resolve(Date.now());
        });
        observer.observe(document.body, { subtree: true, childList: true, characterData: true });
      }),
    text,
  );

test('two phones at one table share a basket within a second', async ({ browser }) => {
  const [first, second] = [await openMenu(browser, 10), await openMenu(browser, 10)];
  // The first tap also proves that both streams are open.
  await addDish(first, LEMAK);
  await expect(basketBar(second, '1 item · Table 10')).toBeVisible();

  const waits: number[] = [];
  await addDish(second, CHICKEN);
  await expect(basketBar(first, '2 items · Table 10')).toBeVisible();
  for (let count = 3; count <= 8; count += 1) {
    const [from, to, dish] =
      count % 2 === 0 ? [second, first, CHICKEN] : ([first, second, LEMAK] as const);
    const seen = whenShown(to, `${count} items · Table 10`);
    const tapped = await card(from, dish)
      .getByRole('button', { name: /^Add one more/ })
      .evaluate((button: HTMLElement) => {
        const now = Date.now();
        button.click();
        return now;
      });
    waits.push((await seen) - tapped);
  }
  expect(Math.max(...waits)).toBeLessThan(1_000);
  console.log(`The other phone saw the change after ${waits.join(', ')} ms`);

  await first.getByRole('button', { name: /View Basket/ }).click();
  await expect(first.getByText('Guest 2', { exact: true })).toBeVisible();
  await second.getByRole('button', { name: /View Basket/ }).click();
  await second.getByRole('button', { name: /^You: Guest 2/ }).click();
  await second.getByLabel('Your nickname').fill('Mei');
  await second.getByRole('button', { name: 'Save nickname' }).click();
  await expect(first.getByText('Mei', { exact: true })).toBeVisible();

  // One of them sends for both. The other's basket empties and shows the order.
  await first.getByRole('button', { name: /^Send Order/ }).click();
  await expect(second.getByText(/^Order #\d+ · Sent to Kitchen · Table 10/)).toBeVisible();
  await expect(basketBar(second, 'Table 10 · Tap any dish to add')).toBeVisible();
});

test('move, join and close: the phones follow, and a closed table can not order', async ({ browser }) => {
  const [counter, diner, friend] = [
    await openCounter(browser),
    await openMenu(browser, 11),
    await openMenu(browser, 12),
  ];
  const table = (label: number | string) =>
    counter.getByRole('button', { name: new RegExp(`^Table ${label} `) });
  await addDish(diner, LEMAK);
  await counter.getByRole('button', { name: 'Tables', exact: true }).click();

  await table(11).click();
  await counter.getByRole('button', { name: 'Move', exact: true }).click();
  await counter.getByRole('dialog').getByRole('button', { name: '1', exact: true }).click();
  await expect(basketBar(diner, '1 item · Table 1')).toBeVisible();

  await counter.getByRole('button', { name: 'Merge', exact: true }).click();
  await counter.getByRole('dialog').getByRole('button', { name: '12', exact: true }).click();
  await expect(basketBar(friend, '1 item · Table 1 + 12')).toBeVisible();
  // The friend's phone now hears this table's news, not the old one's.
  await addDish(friend, CHICKEN);
  await expect(basketBar(diner, '2 items · Table 1 + 12')).toBeVisible();
  await diner.getByRole('button', { name: /^Add one more/ }).first().click();
  await expect(basketBar(friend, '3 items · Table 1 + 12')).toBeVisible();

  await counter.getByRole('button', { name: 'Close Table' }).click();
  await expect(diner.getByText('This table has been closed')).toBeVisible();
  await expect(friend.getByText('This table has been closed')).toBeVisible();
  await expect(table(1)).toContainText('Cleaning');
  await diner.goto('/menu?table=1');
  await expect(diner.getByText('This table has been closed')).toBeVisible();
});

test('a request rings at the counter, and the table sees the answer', async ({ browser }) => {
  const [counter, diner] = [await openCounter(browser), await openMenu(browser, 8)];
  await diner.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await diner.getByRole('button', { name: 'Water' }).click();
  const wish = counter.locator('li').filter({ hasText: 'Table 8 asks for: water' });
  await wish.getByRole('button', { name: 'On My Way' }).click();
  await expect(wish).toHaveCount(0);
  await diner.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await expect(diner.getByText('On the way')).toBeVisible();
});

test('staff take an order for a takeaway, and a new QR code ends the old one', async ({ browser }) => {
  const counter = await openCounter(browser);
  await counter.getByRole('button', { name: 'Tables', exact: true }).click();
  await counter.getByRole('button', { name: 'New Takeaway' }).click();
  await counter.getByLabel('Name to call (optional)').fill('Encik Lim');
  await counter.getByRole('dialog').getByRole('button', { name: 'New Takeaway' }).click();
  await counter.getByRole('button', { name: 'Take Order' }).click();
  await counter.getByLabel('Choose a dish…').selectOption({ label: `${LEMAK} — RM 18.90` });
  await counter.getByRole('button', { name: /^Send Order/ }).click();
  await expect(counter.getByText(/^Order #\d+ sent for Encik Lim$/)).toBeVisible();
  await counter.getByRole('button', { name: 'Close', exact: true }).click();
  await counter.getByRole('button', { name: 'Live Orders' }).click();
  const ticket = counter.locator('article').filter({ hasText: 'Encik Lim' });
  await expect(ticket).toContainText('Taken by Staff');

  const oldKey = await qrKey(2);
  await counter.getByRole('button', { name: 'Table QRs' }).click();
  await counter.getByRole('button', { name: 'Table 2', exact: true }).click();
  await counter.getByRole('button', { name: 'New Code' }).click();
  await expect.poll(() => qrKey(2)).not.toBe(oldKey);
  const late = await (await browser.newContext()).newPage();
  await late.goto(`/t/${oldKey}`);
  await expect(late.getByText('This QR code is no longer in use.')).toBeVisible();
});

const SET = 'Hearth Lunch Set';
const LATTE = 'Gula Melaka Pandan Latte';
const CAKE = 'Basque Burnt Cheesecake';
const addToBasket = (page: Page) => page.getByRole('button', { name: /^Add to Basket/ }).click();
const sendBasket = async (page: Page) => {
  await page.getByRole('button', { name: /View Basket/ }).click();
  await page.getByRole('button', { name: /^Send Order/ }).click();
  await expect(page.getByText(/^Order #\d+ sent to kitchen!/)).toBeVisible();
};

test('a set goes to two stations, and is ready with the last of them', async ({ browser }) => {
  test.slow();
  const [counter, diner] = [await openCounter(browser), await openMenu(browser, 5)];
  await counter.getByRole('link', { name: 'Settings' }).click();
  await counter.getByLabel(/^The kitchen uses a screen/).check();
  await counter.getByRole('button', { name: 'Save Settings' }).click();
  await expect(counter.getByText('Settings saved')).toBeVisible();
  await counter.getByRole('link', { name: 'Back to Order Board' }).click();
  // The same tablet in two tabs: one for the kitchen, one for the bar.
  const [kitchen, bar] = [await counter.context().newPage(), await counter.context().newPage()];
  await kitchen.goto('/kitchen');
  await kitchen.getByRole('button', { name: 'Kitchen', exact: true }).click();
  await bar.goto('/kitchen');
  await bar.getByRole('button', { name: 'Bar', exact: true }).click();

  await addDish(diner, SET);
  await diner.getByRole('button', { name: LEMAK, exact: true }).click();
  await diner.getByRole('button', { name: 'Hot Ginger Lemongrass Tea', exact: true }).click();
  await addToBasket(diner);
  await addDish(diner, LATTE);
  await diner.getByRole('button', { name: /^Large/ }).click();
  await diner.getByRole('button', { name: /^Iced/ }).click();
  await addToBasket(diner);
  await sendBasket(diner);
  // RM 24.90 for the set, RM 15.50 for a large iced latte, and 6% SST.
  await expect(diner.getByText('RM 42.82')).toBeVisible();
  await expect(diner.getByText(/^Ready in about \d+ to \d+ min \(estimate\)$/)).toBeVisible();

  // Nothing reaches the kitchen before the counter accepts it.
  const ticket = counter.locator('article').filter({ hasText: 'Table 5' });
  await expect(ticket).toContainText('Large · Iced +RM 1.00');
  const [food, drinks] = [kitchen, bar].map((page) =>
    page.locator('main article').filter({ hasText: 'Table 5' }),
  ) as [Locator, Locator];
  await expect(kitchen.getByRole('button', { name: 'All Stations' })).toBeVisible();
  await expect(food).toHaveCount(0);
  await ticket.getByRole('button', { name: /Accept & Prepare/ }).click();

  await expect(food).toContainText(LEMAK);
  await expect(food).toContainText(SET);
  await expect(food).not.toContainText('Latte');
  await expect(drinks).toContainText('Hot Ginger Lemongrass Tea');
  await expect(drinks).toContainText('Large · Iced');

  await ticket.getByRole('button', { name: 'Mark as Rush' }).click();
  await expect(food).toContainText('Rush');

  await drinks.getByRole('button', { name: 'Start' }).click();
  await drinks.getByRole('button', { name: 'Ready' }).click();
  await expect(drinks).toHaveCount(0);
  await expect(diner.getByText(/^Order #\d+ · Preparing Now/)).toBeVisible();
  await food.getByRole('button', { name: 'Start' }).click();
  await food.getByRole('button', { name: 'Ready' }).click();
  await expect(diner.getByText(/^Order #\d+ · Ready to Serve!/)).toBeVisible();
  await ticket.getByRole('button', { name: /Mark Served/ }).click();

  // The same again: the set and the latte come back with their choices.
  await diner.getByRole('button', { name: 'Order again' }).click();
  await expect(diner.getByText(`${LEMAK} · Hot Ginger Lemongrass Tea`)).toBeVisible();
  await expect(diner.getByText('Large · Iced +RM 1.00')).toBeVisible();
  await diner.getByRole('button', { name: /^Send Order/ }).click();
  await ticket.getByRole('button', { name: /Accept & Prepare/ }).click();

  // The counter takes the set off. The kitchen sees what it no longer has to make.
  await expect(food).toContainText(LEMAK);
  await ticket.getByRole('button', { name: /Edit \/ Override/ }).click();
  await counter.getByRole('button', { name: 'Remove', exact: true }).first().click();
  await counter.getByRole('button', { name: 'Save Changes' }).click();
  await expect(food).toContainText('Cancelled');
  await expect(drinks).toContainText('Taken off');
  await food.getByRole('button', { name: 'Seen, Remove' }).click();
  await expect(food).toHaveCount(0);
});

test('portions count down on every phone, and nobody gets one too many', async ({ browser }) => {
  const [counter, diner, friend] = [
    await openCounter(browser),
    await openMenu(browser, 6),
    await openMenu(browser, 7),
  ];
  await counter.getByRole('button', { name: 'Menu Manager', exact: true }).click();
  await counter.getByRole('button', { name: `Portions of ${CAKE}` }).click();
  await counter.getByLabel('Left right now').fill('3');
  await counter.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(card(diner, CAKE)).toContainText('3 left');

  for (const page of [diner, friend]) {
    await addDish(page, CAKE);
    await card(page, CAKE).getByRole('button', { name: /^Add one more/ }).click();
  }
  await sendBasket(diner);
  await expect(card(friend, CAKE)).toContainText('1 left');
  await friend.getByRole('button', { name: /View Basket/ }).click();
  await expect(friend.getByText(`Not enough left: ${CAKE}`)).toBeVisible();
  await expect(friend.getByRole('button', { name: /^Send Order/ })).toBeDisabled();
  await friend.getByLabel(`Decrease ${CAKE}`).click();
  await friend.getByRole('button', { name: /^Send Order/ }).click();
  await expect(friend.getByText(/^Order #\d+ sent to kitchen!/)).toBeVisible();
  await expect(card(diner, CAKE)).toContainText('Sold Out');
});

test('a paused kitchen takes no orders from phones', async ({ browser }) => {
  const [counter, diner] = [await openCounter(browser), await openMenu(browser, 4)];
  await addDish(diner, LEMAK);
  await diner.getByRole('button', { name: /View Basket/ }).click();
  const send = diner.getByRole('button', { name: /^Send Order/ });
  await expect(send).toBeEnabled();
  const setPace = async (from: string, to: string) => {
    await counter.getByRole('button', { name: `Kitchen pace: ${from}` }).click();
    await counter.getByRole('radio', { name: new RegExp(`^${to}`) }).check();
    await counter.getByRole('button', { name: 'Set', exact: true }).click();
  };
  await setPace('Normal', 'Paused');
  await expect(diner.getByText('The kitchen is taking a short break.')).toBeVisible();
  await expect(send).toBeDisabled();
  await setPace('Paused', 'Normal');
  await expect(send).toBeEnabled();
  await send.click();
  await expect(diner.getByText(/^Order #\d+ sent to kitchen!/)).toBeVisible();
});

test('the owner adds options and a Malay name, and a diner sees both', async ({ browser }) => {
  const [counter, diner] = [await openCounter(browser), await openMenu(browser, 8)];
  await counter.getByRole('button', { name: 'Menu Manager', exact: true }).click();
  await counter.getByRole('button', { name: 'Options', exact: true }).click();
  await counter.getByRole('button', { name: 'New Options' }).click();
  await counter.getByLabel('What diners choose').fill('Bread');
  await counter.getByLabel('At least').fill('1');
  await counter.getByLabel('Choice', { exact: true }).fill('White');
  await counter.getByRole('button', { name: 'Add a Choice' }).click();
  await counter.getByLabel('Choice', { exact: true }).nth(1).fill('Sourdough');
  await counter.getByLabel('Adds (RM)').nth(1).fill('2.00');
  await counter.getByRole('button', { name: 'Save Options' }).click();
  await expect(counter.getByText('White · Sourdough')).toBeVisible();
  await counter.keyboard.press('Escape');

  const melt = 'Roasted Chicken & Pesto Melt';
  await card(counter, melt).getByRole('button', { name: 'Edit', exact: true }).click();
  await counter.getByRole('button', { name: 'Bread', exact: true }).click();
  await counter.getByLabel('Name in Malay', { exact: true }).fill('Roti Ayam Pesto');
  await counter.getByRole('button', { name: 'Save Changes' }).click();
  await expect(counter.getByText(`Updated "${melt}"`, { exact: false })).toBeVisible();

  await addDish(diner, melt);
  await diner.getByRole('button', { name: /^Sourdough/ }).click();
  await addToBasket(diner);
  await diner.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await diner.getByRole('button', { name: 'Bahasa Melayu' }).click();
  await expect(card(diner, 'Roti Ayam Pesto')).toBeVisible();
  await diner.getByRole('button', { name: /Lihat Bakul/ }).click();
  await expect(diner.getByRole('heading', { name: 'Roti Ayam Pesto' }).last()).toBeVisible();
  await expect(diner.getByText('Sourdough +RM 2.00')).toBeVisible();
});

/** Opens a shift when the counter has none yet. */
async function withShift(counter: Page) {
  await counter.getByRole('button', { name: 'Shift', exact: true }).click();
  const open = counter.getByRole('button', { name: 'Open Shift' });
  await expect(open.or(counter.getByText('Payments Taken'))).toBeVisible();
  if (await open.isVisible()) {
    await counter.getByLabel('Change in the drawer (RM)').fill('200');
    await open.click();
  }
  await expect(counter.getByText('Payments Taken')).toBeVisible();
}

/** Accepts an order and brings it to the table. */
async function serve(counter: Page, number: number) {
  await counter.getByRole('button', { name: 'Live Orders', exact: true }).click();
  const ticket = orderTicket(counter, number);
  for (const step of [/Accept & Prepare/, /Mark Ready/, /Mark Served/]) {
    await ticket.getByRole('button', { name: step }).click();
  }
  await expect(ticket).toContainText('Served');
}

test('from the last dish to an empty table: bill, split, cash, QR and change', async ({ browser }) => {
  test.slow();
  const [counter, mei, ben] = [
    await openCounter(browser),
    await openMenu(browser, 3),
    await openMenu(browser, 3),
  ];
  await withShift(counter);
  await addDish(mei, LEMAK);
  await expect(basketBar(ben, '1 item · Table 3')).toBeVisible();
  await order(ben, CHICKEN);
  const status = ben.getByText(/^Order #\d+ · /);
  const number = Number(/#(\d+)/.exec((await status.textContent()) ?? '')?.[1]);

  await mei.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await mei.getByRole('button', { name: 'View Bill' }).click();
  await expect(mei.getByText('Estimate', { exact: true })).toBeVisible();

  await serve(counter, number);
  await counter.getByRole('button', { name: 'Tables', exact: true }).click();
  await counter.getByRole('button', { name: /^Table 3 / }).click();
  await counter.getByRole('button', { name: 'Make Bill' }).click();
  // The open sheet on Mei's phone hears about it by itself.
  await expect(mei.getByText('Ready to pay')).toBeVisible();

  const bill = counter.getByRole('dialog');
  await bill.getByRole('button', { name: 'Split Bill' }).click();
  await bill.getByRole('radio', { name: /^By phone/ }).check();
  await bill.getByRole('button', { name: 'Split', exact: true }).click();
  await expect(bill.getByText('Guest 2')).toBeVisible();
  await expect(mei.getByText('Divided between you')).toBeVisible();

  await bill.getByRole('button', { name: 'Take Payment' }).first().click();
  await bill.getByLabel('Cash received (RM)').fill('50');
  await bill.getByRole('button', { name: /^Record RM/ }).click();
  await expect(bill.getByText(/^Give RM \d+\.\d\d change$/)).toBeVisible();
  await expect(mei.getByText('Still to pay')).toBeVisible();

  await bill.getByRole('button', { name: 'Take Payment' }).click();
  await bill.getByRole('button', { name: 'DuitNow QR', exact: true }).click();
  await bill.getByLabel('Reference from your bank app or terminal').fill('MBB 8812');
  await bill.getByRole('button', { name: /^Record RM/ }).click();
  await expect(bill.getByText(/^Bill \d+ is paid$/)).toBeVisible();
  await expect(mei.getByText('This table has been closed')).toBeVisible();
  await expect(ben.getByText('This table has been closed')).toBeVisible();
  await bill.getByRole('button', { name: 'Done' }).click();
  await expect(counter.getByRole('button', { name: /^Table 3 / })).toContainText('Cleaning');
  await counter.getByRole('button', { name: 'Live Orders', exact: true }).click();
  await expect(orderTicket(counter, number)).toContainText('Paid');
});

test('a cashier refunds with the owner, counts blind, and the Z-report adds up', async ({ browser }) => {
  test.slow();
  const owner = await openCounter(browser);
  await withShift(owner);
  await owner.goto('/admin/staff');
  await owner.getByRole('button', { name: 'Add a Person' }).click();
  await owner.getByLabel('Name', { exact: true }).fill('Ravi');
  await owner.getByLabel('Role').selectOption('cashier');
  await owner.getByLabel('PIN (6 digits)').fill('592716');
  await owner.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(owner.getByText('Saved Ravi')).toBeVisible();
  const cashier = await (await browser.newContext()).newPage();
  await addDevice(owner, cashier, 'Till');
  cashier.on('dialog', (dialog) => dialog.accept());
  await enterPin(cashier, 'Ravi', '592716');

  const diner = await openMenu(browser, 2);
  await order(diner, CHICKEN);
  const status = diner.getByText(/^Order #\d+ · /);
  await serve(cashier, Number(/#(\d+)/.exec((await status.textContent()) ?? '')?.[1]));
  await cashier.getByRole('button', { name: 'Tables', exact: true }).click();
  await cashier.getByRole('button', { name: /^Table 2 / }).click();
  await cashier.getByRole('button', { name: 'Make Bill' }).click();
  const bill = cashier.getByRole('dialog').first();
  await bill.getByRole('button', { name: 'Take Payment' }).click();
  await bill.getByRole('button', { name: /^Record RM/ }).click();
  await bill.getByRole('button', { name: 'Refund', exact: true }).click();
  await bill.getByLabel('Amount to give back (RM)').fill('5');
  await bill.getByRole('button', { name: 'Problem with the food' }).click();
  await bill.getByRole('button', { name: 'Refund', exact: true }).click();
  const approval = cashier.getByRole('dialog', { name: 'Manager Approval' });
  await expect(approval.getByText('This gives back RM 5.00.')).toBeVisible();
  await cashier.keyboard.type(OWNER.pin);
  await expect(cashier.getByText('RM 5.00 given back')).toBeVisible();
  await bill.getByRole('button', { name: 'Done' }).click();

  await cashier.getByRole('button', { name: 'Shift', exact: true }).click();
  await expect(cashier.getByText('Should be there')).toHaveCount(0);
  await cashier.getByRole('button', { name: 'Close the Shift' }).click();
  await cashier.getByLabel('Cash counted (RM)').fill('0');
  await cashier.getByRole('button', { name: 'Submit Count' }).click();
  await expect(cashier.getByText(/^RM \d+\.\d\d short$/)).toBeVisible();
  const expected = await cashier.locator('div').filter({ hasText: /^Should be there/ }).last().textContent();
  // The owner's Shift tab shows the same report, live, and corrects the count.
  await owner.goto('/counter');
  await owner.getByRole('button', { name: 'Shift', exact: true }).click();
  await owner.getByRole('button', { name: 'Correct the Count' }).click();
  await owner.getByLabel('Cash counted (RM)').fill(/RM (\d+\.\d\d)/.exec(expected ?? '')?.[1] ?? '');
  await owner.getByLabel('Reason').fill('Typed zero by mistake');
  await owner.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(owner.getByText('Exactly right')).toBeVisible();
  await expect(cashier.getByText('Exactly right')).toBeVisible();
  await cashier.getByRole('button', { name: 'Close Shift' }).click();
  await expect(cashier.getByText('No shift is open')).toBeVisible();

  await owner.goto('/admin/reports');
  await expect(owner.getByText('By Dish')).toBeVisible();
  await expect(owner.getByRole('cell', { name: CHICKEN })).toBeVisible();
});
