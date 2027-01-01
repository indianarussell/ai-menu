import { expect, test, type Page } from '@playwright/test';
import {
  BILL,
  COUNTED_SHIFT,
  doorFor,
  GUEST_BILL,
  mockApi,
  PAID_BILL,
  shoot,
  SPLIT_BILL,
} from './support/mock-api';

// Bills, payments, the shift and the sales report, new in B5.

const tab = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

async function openBill(page: Page, number: number) {
  await page.goto('/counter');
  await tab(page, 'Bills').click();
  await page.getByRole('button', { name: new RegExp(`Bill ${number}`) }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
}

test('the bills of today', async ({ page }) => {
  await mockApi(page);
  await page.goto('/counter');
  await tab(page, 'Bills').click();
  await expect(page.getByText('RM 21.92 of RM 62.99 paid')).toBeVisible();
  await shoot(page, 'bills');
});

test('one bill', async ({ page }) => {
  await mockApi(page);
  await openBill(page, 41);
  await expect(page.getByRole('dialog').getByText('RM 62.99')).toBeVisible();
  await shoot(page, 'bill');
});

test('a bill with discounts', async ({ page }) => {
  const [first, second] = BILL.lines;
  const discounted = {
    ...BILL,
    lines: [
      first!,
      { ...second!, discount: { percentBp: 5000, reason: 'Problem with the food' }, discountSen: 825 },
    ],
    discount: { amountSen: 460, reason: 'Regular customer' },
    discountSen: 1285,
    totals: {
      ...{ netSen: 4145, serviceChargeSen: 415, totalSen: 4809 },
      taxes: [{ class: 'fnb' as const, rateBp: 600, amountSen: 249 }],
    },
  };
  await mockApi(page, { bills: [discounted] });
  await openBill(page, 41);
  await expect(page.getByText('Discount 50% · Problem with the food')).toBeVisible();
  await shoot(page, 'bill-discounted');
});

test('cash and change', async ({ page }) => {
  await mockApi(page);
  await openBill(page, 41);
  await page.getByRole('button', { name: 'Take Payment' }).click();
  await page.getByRole('button', { name: 'RM 100' }).click();
  await expect(page.getByText('RM 37.00')).toBeVisible();
  await shoot(page, 'pay-cash');
});

test('a DuitNow QR payment', async ({ page }) => {
  await mockApi(page);
  await openBill(page, 41);
  await page.getByRole('button', { name: 'Take Payment' }).click();
  await page.getByRole('button', { name: 'DuitNow QR', exact: true }).click();
  await expect(page.getByText('is not proof')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Record RM 62.99' })).toBeVisible();
  await shoot(page, 'pay-qr');
});

test('a bill that is paid', async ({ page }) => {
  await mockApi(page, { bills: [PAID_BILL] });
  await openBill(page, 41);
  await expect(page.getByRole('button', { name: 'Refund' })).toBeVisible();
  await shoot(page, 'bill-paid');
});

test('a bill divided by phone', async ({ page }) => {
  await mockApi(page, { bills: [SPLIT_BILL] });
  await openBill(page, 41);
  await expect(page.getByText('Shared dishes')).toBeVisible();
  await shoot(page, 'bill-split');
});

test('dividing a bill by dish', async ({ page }) => {
  await mockApi(page);
  await openBill(page, 41);
  await page.getByRole('button', { name: 'Split Bill' }).click();
  await page.getByRole('radio', { name: 'By dish' }).check();
  await page.getByRole('button', { name: 'One more Nasi Lemak Ayam Berempah' }).click();
  await shoot(page, 'split-by-dish');
});

test('giving a discount', async ({ page }) => {
  await mockApi(page);
  await openBill(page, 41);
  await page.getByRole('button', { name: 'Discount', exact: true }).click();
  await page.getByLabel('How much (%)').fill('10');
  await page.getByRole('button', { name: 'Regular customer' }).click();
  await shoot(page, 'discount');
});

test('a table that is ready to pay', async ({ page }) => {
  await mockApi(page);
  await page.goto('/counter');
  await tab(page, 'Tables').click();
  await page.getByRole('button', { name: /Table 5/ }).click();
  await expect(page.getByRole('button', { name: 'Make Bill' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Close Table' })).toHaveCount(0);
  await shoot(page, 'party-to-pay');
});

test('no shift yet', async ({ page }) => {
  await mockApi(page, { shift: null });
  await page.goto('/counter');
  await tab(page, 'Shift').click();
  await page.getByLabel('Change in the drawer (RM)').fill('200');
  await shoot(page, 'shift-closed');
});

test('an open shift says nothing about the expected cash', async ({ page }) => {
  await mockApi(page, { door: doorFor('cashier') });
  await page.goto('/counter');
  await tab(page, 'Shift').click();
  await expect(page.getByText('Change from the bank')).toBeVisible();
  await expect(page.getByText('Should be there')).toHaveCount(0);
  await shoot(page, 'shift-open');
});

test('the count and the Z-report', async ({ page }) => {
  await mockApi(page, { shift: COUNTED_SHIFT });
  await page.goto('/counter');
  await tab(page, 'Shift').click();
  await expect(page.getByText('RM 0.50 short')).toBeVisible();
  await shoot(page, 'shift-counted', true);
});

test('the sales report', async ({ page }) => {
  await mockApi(page);
  await page.goto('/admin/reports');
  await expect(page.getByText('RM 482.30').first()).toBeVisible();
  await shoot(page, 'reports', true);
});

test("the diner's estimate", async ({ page }) => {
  await mockApi(page, { guestBill: { bills: [], estimate: BILL.totals } });
  await page.goto('/menu');
  await page.locator('header button').first().click();
  await shoot(page, 'menu-popover-bill');
  await page.getByRole('button', { name: 'View Bill' }).click();
  await expect(page.getByText('Estimate', { exact: true })).toBeVisible();
  await shoot(page, 'guest-estimate');
});

test("the diner's bill, divided", async ({ page }) => {
  await mockApi(page, { guestBill: GUEST_BILL });
  await page.goto('/menu');
  await page.locator('header button').first().click();
  await page.getByRole('button', { name: 'View Bill' }).click();
  await expect(page.getByText('Divided between you')).toBeVisible();
  await shoot(page, 'guest-bill');
});
