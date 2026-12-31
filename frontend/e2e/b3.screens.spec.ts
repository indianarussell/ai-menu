import { expect, test, type Page } from '@playwright/test';
import {
  basketLine,
  FLOOR,
  mockApi,
  PARTY,
  REQUESTS,
  SHARED_SEAT,
  shoot,
} from './support/mock-api';

// Tables, QR codes and the shared basket, new in B3.

const LEMAK = 'Nasi Lemak Ayam Berempah';
const LAKSA = 'Heritage Sarawak Laksa';
const FRIEND = { guestId: 'mei', isMine: false };
const SHARED = {
  seat: SHARED_SEAT,
  basket: [basketLine(LEMAK, { quantity: 2 }), basketLine(LAKSA, { ...FRIEND, note: 'Extra lime' })],
};

const refuse = (code: string, status: number) => ({
  override: async (route: Parameters<NonNullable<Parameters<typeof mockApi>[1]>['override'] & object>[0], path: string) => {
    if (path !== '/guest/session') return false;
    await route.fulfill({ status, json: { code, message: '' } });
    return true;
  },
});

test('a phone that has not scanned', async ({ page }) => {
  await mockApi(page, { seat: null });
  await page.goto('/menu?table=4');
  await expect(page.getByText('Please scan the QR on your table')).toBeVisible();
  await expect(page.locator('main article')).toHaveCount(0);
  await shoot(page, 'notice-scan');
});

test('a table that has been closed', async ({ page }) => {
  await mockApi(page, refuse('session_closed', 401));
  await page.goto('/menu');
  await expect(page.getByText('This table has been closed')).toBeVisible();
  await shoot(page, 'notice-closed');
});

test('a table only staff may open', async ({ page }) => {
  await mockApi(page, refuse('ask_staff', 403));
  await page.goto('/t/qrkeyoftable04');
  await expect(page.getByText('Please ask our staff to open this table')).toBeVisible();
  await shoot(page, 'notice-ask-staff');
});

test('a basket shared by two phones', async ({ page }) => {
  await mockApi(page, SHARED);
  await page.goto('/menu');
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByText('Mei', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: /^Send only mine/ })).toBeVisible();
  await shoot(page, 'basket-shared');
});

test('what a table asked for', async ({ page }) => {
  const askedAt = '2026-12-30T04:29:00Z';
  await mockApi(page, {
    seat: {
      ...SHARED_SEAT,
      requests: [
        { kind: 'water', askedAt, isAcknowledged: true },
        { kind: 'bill', askedAt, isAcknowledged: false },
      ],
    },
  });
  await page.goto('/menu');
  await page.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await expect(page.getByText('On the way')).toBeVisible();
  await shoot(page, 'ask-staff');
});

async function openFloor(page: Page, options: Parameters<typeof mockApi>[1] = {}) {
  await mockApi(page, options);
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Tables', exact: true }).click();
  await expect(page.getByRole('button', { name: /^Table 12/ })).toBeVisible();
}

test('floor plan with requests', async ({ page }) => {
  await openFloor(page, { floor: { ...FLOOR, requests: REQUESTS } });
  await expect(page.getByText('Table 7 asks for: the bill')).toBeVisible();
  await shoot(page, 'floor', true);
});

test('floor plan without tables', async ({ page }) => {
  await mockApi(page, { floor: { zones: [], tables: [], parties: [], requests: [] } });
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Tables', exact: true }).click();
  await expect(page.getByText('No tables yet')).toBeVisible();
  await shoot(page, 'floor-empty');
});

test('a free table', async ({ page }) => {
  await openFloor(page);
  await page.getByRole('button', { name: /^Table 1 / }).click();
  await expect(page.getByRole('button', { name: 'Open Table' })).toBeVisible();
  await shoot(page, 'table-free');
});

test('a table with guests', async ({ page }) => {
  await openFloor(page);
  await page.getByRole('button', { name: /^Table 4 / }).click();
  const dialog = page.getByRole('dialog', { name: 'Table 4' });
  await expect(dialog.getByText(`#${PARTY.rounds[0]!.orderNumber}`)).toBeVisible();
  await shoot(page, 'party');

  await dialog.getByRole('button', { name: 'Move', exact: true }).click();
  await shoot(page, 'party-move');
  await page.getByRole('button', { name: 'Back', exact: true }).click();

  await page.getByRole('button', { name: 'Merge', exact: true }).click();
  await shoot(page, 'party-merge');
  await page.getByRole('button', { name: 'Back', exact: true }).click();

  await page.getByRole('button', { name: 'Split', exact: true }).click();
  await page.getByRole('button', { name: `One more ${LEMAK}` }).click();
  await shoot(page, 'party-split');
  await page.getByRole('button', { name: 'Back', exact: true }).click();

  await page.getByRole('button', { name: 'Take Order' }).click();
  await page.getByLabel('Choose a dish…').selectOption({ label: `${LEMAK} — RM 18.90` });
  await expect(page.getByRole('button', { name: /^Send Order/ })).toBeEnabled();
  await shoot(page, 'take-order');
});

test('QR cards for printing', async ({ page }) => {
  await mockApi(page);
  await page.goto('/counter/qr-cards');
  await expect(page.locator('article')).toHaveCount(12);
  await shoot(page, 'qr-cards', true);
  await page.emulateMedia({ media: 'print' });
  await expect(page.getByRole('button', { name: 'Print' })).toBeHidden();
  await page.emulateMedia({ media: 'screen' });
  await page.goto('/counter/qr-cards?table=table-4');
  await expect(page.locator('article')).toHaveCount(1);
});

test('setting up tables', async ({ page }) => {
  await mockApi(page);
  await page.goto('/admin/tables');
  await expect(page.getByRole('button', { name: 'Edit Table 12' })).toBeVisible();
  await shoot(page, 'admin-tables', true);
  await page.getByRole('button', { name: 'Add Tables' }).click();
  await page.getByPlaceholder('1-12').fill('13-20');
  await shoot(page, 'admin-tables-add');
});
