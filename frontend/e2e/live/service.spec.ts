import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test, type Browser, type BrowserContext, type Page } from '@playwright/test';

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

async function openMenu(browser: Browser, table: number) {
  const page = await (await browser.newContext()).newPage();
  await page.goto(`/menu?table=${table}`);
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
