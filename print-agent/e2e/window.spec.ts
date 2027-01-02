import { expect, test, type Page } from '@playwright/test';
import { actions, FINE, JOB, NEW, playCore } from './core';

const shoot = (page: Page, name: string) => expect(page).toHaveScreenshot(`${name}.png`);
const open = (page: Page, tab: string) => page.getByRole('button', { name: tab, exact: true }).click();
async function pin(page: Page, digits: string) {
  for (const digit of digits) await page.getByRole('button', { name: digit, exact: true }).click();
}

test('connecting with the code from the owner', async ({ page }) => {
  await playCore(page, { snapshot: NEW, connect: { fault: { code: 'wrong_code' } } });
  await page.getByLabel('Address').fill('kopi.example.com');
  await page.getByLabel('Code').fill('kp4t-9wx2');
  await shoot(page, 'connect');
  await page.getByRole('button', { name: 'Connect' }).click();
  await expect(page.getByRole('alert')).toHaveText(/wrong, used or too old/);
  expect(await actions(page)).toEqual([
    {
      command: 'connect',
      args: { address: 'kopi.example.com', code: 'KP4T-9WX2', name: 'Counter computer' },
    },
  ]);
  await page.evaluate((snapshot) => window.change({ snapshot }), FINE);
  await expect(page.getByRole('heading', { name: 'Everything prints' })).toBeVisible();
});

test('the status in three colours', async ({ page }) => {
  await playCore(page, { snapshot: FINE });
  await expect(page.getByText('Status not available')).toBeVisible();
  await expect(page.getByText('Order #111 · Table 2')).toBeVisible();
  await shoot(page, 'status-green');

  const [kitchen, bar] = FINE.printers;
  const stuck = {
    ...FINE,
    light: 'red' as const,
    printers: [{ ...kitchen!, state: 'paper_out' as const, waiting: 2 }, bar!],
  };
  await page.evaluate((snapshot) => window.change({ snapshot }), stuck);
  const heading = page.getByRole('heading', { name: 'Kitchen printer: Out of paper' });
  await expect(heading).toBeVisible();
  await expect(page.getByText('2 waiting')).toBeVisible();
  await shoot(page, 'status-red');

  // No line is worse than no paper.
  await page.evaluate((snapshot) => window.change({ snapshot }), {
    ...stuck,
    line: 'offline' as const,
  });
  await expect(page.getByRole('heading', { name: /No connection/ })).toBeVisible();
  const empty = { ...FINE, light: 'amber' as const, printers: [], lastPrinted: null };
  await page.evaluate((snapshot) => window.change({ snapshot }), empty);
  await expect(page.getByRole('heading', { name: 'No printer yet' })).toBeVisible();
  await shoot(page, 'status-amber');
});

test('adding a printer takes a manager', async ({ page }) => {
  await playCore(page, {
    snapshot: FINE,
    find_printers: ['192.168.1.50', '192.168.1.77'],
    add_printer: { fault: { code: 'wrong_pin', triesLeft: 4 } },
  });
  await open(page, 'Printers');
  await shoot(page, 'printers');
  await page.getByRole('button', { name: 'Add a Printer' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Name').fill('Dessert printer');
  await dialog.getByRole('button', { name: 'Find Printers' }).click();
  await dialog.getByRole('button', { name: '192.168.1.77' }).click();
  await dialog.getByLabel('Paper width').selectOption('58 mm (narrow)');
  await shoot(page, 'printer-new');
  await dialog.getByRole('button', { name: /Manager’s PIN/ }).click();
  await page.getByRole('button', { name: 'Siti' }).click();
  await pin(page, '582913');
  await expect(page.getByRole('alert')).toHaveText('That PIN is not right. 4 tries left.');
  await shoot(page, 'printer-approval');
  const [, asked] = await actions(page);
  expect(asked).toMatchObject({
    command: 'add_printer',
    args: {
      printer: {
        name: 'Dessert printer',
        paperDots: 384,
        connection: { kind: 'network', host: '192.168.1.77', port: 9100 },
      },
      approval: { staffId: 'siti', pin: '582913' },
    },
  });
});

test('a test print and a new name need nobody', async ({ page }) => {
  await playCore(page, { snapshot: FINE });
  await open(page, 'Printers');
  await page.getByRole('button', { name: 'Test Print' }).first().click();
  await expect(page.getByText('Sent. Look at the printer.')).toBeVisible();
  await page.evaluate(() => window.change({ test_print: { fault: { code: 'cover_open' } } }));
  await page.getByRole('button', { name: 'Test Print' }).first().click();
  await expect(page.getByRole('alert')).toHaveText('The cover is open.');
  await page.getByRole('button', { name: 'Change' }).first().click();
  await page.getByLabel('Name').fill('Big kitchen');
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByRole('dialog')).toBeHidden();
  const commands = (await actions(page)).map(({ command }) => command);
  expect(commands).toEqual(['test_print', 'test_print', 'edit_printer']);
});

test('the slips of the last day', async ({ page }) => {
  const jobs = [
    JOB,
    { ...JOB, id: 'job-2', orderNumber: 110, table: 'Encik Lim', isTakeaway: true, outcome: null },
    { ...JOB, id: 'job-1b', orderNumber: 109, table: '4', isBackup: true, printer: 'Bar printer' },
    {
      ...{ ...JOB, id: 'job-1', orderNumber: 109, table: '4' },
      ...{ outcome: 'failed' as const, state: 'paper_out' as const },
    },
    { ...JOB, id: 'job-0', orderNumber: 108, kind: 'void' as const, isDuplicate: true },
  ];
  await playCore(page, { snapshot: FINE, jobs });
  await open(page, 'Jobs');
  await expect(page.getByText('Not printed · Out of paper')).toBeVisible();
  await shoot(page, 'jobs');
  await page.getByRole('button', { name: 'Print Again' }).first().click();
  await expect(page.getByText('Coming out again, marked COPY.')).toBeVisible();
  await page.getByRole('button', { name: 'Preview' }).first().click();
  await expect(page.getByRole('img', { name: 'Preview' })).toBeVisible();
  await expect(page.getByText('Coming out again')).toBeHidden({ timeout: 8_000 });
  await shoot(page, 'job-preview');
});

test('a failed slip tells people even when nobody looks at the window', async ({ page }) => {
  await playCore(page, { snapshot: FINE });
  await page.evaluate((alert) => window.send('alert', alert), {
    printer: 'Kitchen printer',
    job: { ...JOB, outcome: 'failed' as const, state: 'offline' as const },
  });
  await expect
    .poll(async () => JSON.stringify(await actions(page)))
    .toContain('Kitchen printer: Off or not connected');
});

test('every screen in Malay and Chinese', async ({ page }) => {
  await playCore(page, { snapshot: FINE, jobs: [JOB] });
  await page.getByLabel('Language').selectOption('ms');
  await expect(page.getByRole('heading', { name: 'Semuanya boleh dicetak' })).toBeVisible();
  await page.getByLabel('Bahasa').selectOption('zh');
  await expect(page.getByRole('heading', { name: '一切正常' })).toBeVisible();
  const words = await page.evaluate(() => window.calls.filter((c) => c.command === 'set_tray_words'));
  expect(words.at(-1)?.args).toEqual({ tooltip: '一切正常', open: '打开', quit: '停止打印并退出' });
});
