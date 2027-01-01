import { expect, test, type Page } from '@playwright/test';
import {
  basketLine,
  BILL,
  COUNTED_SHIFT,
  doorFor,
  mockApi,
  PAID_BILL,
  SHIFT,
  SPLIT_BILL,
} from './support/mock-api';

// What the bill, payment and shift screens send, and what they do with a "no".

const LEMAK = 'Nasi Lemak Ayam Berempah';
const LAKSA = 'Heritage Sarawak Laksa';
const tab = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

async function openBill(page: Page, number = 41) {
  await page.goto('/counter');
  await tab(page, 'Bills').click();
  await page.getByRole('button', { name: new RegExp(`Bill ${number}`) }).click();
}

test('a payment is recorded once, even after a lost reply', async ({ page }) => {
  const sent: { key: string | undefined; body: unknown }[] = [];
  let bill = BILL;
  await mockApi(page, {
    door: doorFor('cashier'),
    override: async (route, path) => {
      if (path === `/bills/${BILL.id}`) {
        await route.fulfill({ json: bill });
        return true;
      }
      if (path !== `/bills/${BILL.id}/payments`) return false;
      sent.push({
        key: route.request().headers()['idempotency-key'],
        body: route.request().postDataJSON(),
      });
      if (sent.length === 1) await route.abort();
      else {
        bill = PAID_BILL;
        await route.fulfill({ json: bill });
      }
      return true;
    },
  });
  await openBill(page);
  await page.getByRole('button', { name: 'Take Payment' }).click();
  await page.getByLabel('Cash received (RM)').fill('100');
  await page.getByRole('button', { name: 'Record RM 63.00' }).click();
  await expect(page.getByRole('alert')).toContainText('No connection');
  await page.getByRole('button', { name: 'Record RM 63.00' }).click();
  await expect(page.getByText('Give RM 37.00 change')).toBeVisible();
  await expect(page.getByText('Bill 41 is paid')).toBeVisible();
  expect(sent[0]!.key).toBeTruthy();
  expect(sent[1]!.key).toBe(sent[0]!.key);
  // No amount: what is due, and its rounding, is the server's business.
  expect(sent[1]!.body).toEqual({
    ...{ part: 0, method: 'cash', amountSen: null, tenderedSen: 10_000, reference: '', version: 1 },
  });
});

test('too little cash can not be recorded, and an e-wallet needs a reference', async ({ page }) => {
  await mockApi(page);
  await openBill(page);
  await page.getByRole('button', { name: 'Take Payment' }).click();
  await page.getByLabel('Cash received (RM)').fill('50');
  await expect(page.getByRole('button', { name: 'Record RM 63.00' })).toBeDisabled();
  await page.getByRole('button', { name: 'E-wallet', exact: true }).click();
  const reference = page.getByLabel('Reference from your bank app or terminal');
  await expect(reference).toHaveAttribute('required', '');
  await page.getByRole('button', { name: 'Card', exact: true }).click();
  await expect(reference).not.toHaveAttribute('required', '');
});

test('without a shift the counter says so, and shows the way', async ({ page }) => {
  await mockApi(page, {
    shift: null,
    override: async (route, path) => {
      if (!path.endsWith('/payments')) return false;
      await route.fulfill({
        status: 422,
        json: { code: 'rule_violation', message: '', field: 'no_shift' },
      });
      return true;
    },
  });
  await openBill(page);
  await page.getByRole('button', { name: 'Take Payment' }).click();
  await page.getByRole('button', { name: 'Record RM 63.00' }).click();
  await expect(page.getByRole('alert')).toHaveText('Open a shift before you take or give back money.');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Open Shift' }).click();
  await expect(page.getByLabel('Change in the drawer (RM)')).toBeVisible();
});

test('a refund waits for a manager, then goes through by itself', async ({ page }) => {
  const sent: unknown[] = [];
  let asked: unknown;
  await mockApi(page, {
    bills: [PAID_BILL],
    door: doorFor('cashier'),
    override: async (route, path) => {
      const body = route.request().method() === 'GET' ? null : route.request().postDataJSON();
      if (path === '/staff/approvals') {
        asked = body;
        await route.fulfill({ status: 201, json: { id: 'grant-1' } });
        return true;
      }
      if (path !== '/payments/payment-1/refunds') return false;
      sent.push(body);
      await route.fulfill(
        body.approvalId
          ? { json: PAID_BILL }
          : { status: 403, json: { code: 'approval_needed', message: '', amountSen: 1650 } },
      );
      return true;
    },
  });
  await openBill(page);
  await page.getByRole('button', { name: 'Refund', exact: true }).click();
  await page.getByLabel('Amount to give back (RM)').fill('16.50');
  await page.getByRole('button', { name: 'Refund', exact: true }).click();
  await expect(page.getByRole('alert')).toHaveText('Please say why.');
  await page.getByRole('button', { name: 'Problem with the food' }).click();
  await page.getByRole('button', { name: 'Refund', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Manager Approval' });
  await expect(dialog.getByText('This gives back RM 16.50.')).toBeVisible();
  await dialog.getByRole('button', { name: 'Aina' }).click();
  await page.keyboard.type('480213');
  await expect(page.getByText('RM 16.50 given back')).toBeVisible();
  expect(asked).toMatchObject({ action: 'refund', targetId: 'payment-1', amountSen: 1650 });
  const reason = 'Problem with the food';
  expect(sent).toEqual([
    { amountSen: 1650, reason },
    { amountSen: 1650, reason, approvalId: 'grant-1' },
  ]);
});

test('every dish has to belong to somebody before a split', async ({ page }) => {
  let sent: unknown;
  await mockApi(page, {
    override: async (route, path) => {
      if (!path.endsWith('/splits')) return false;
      sent = route.request().postDataJSON();
      await route.fulfill({ json: SPLIT_BILL });
      return true;
    },
  });
  await openBill(page);
  await page.getByRole('button', { name: 'Split Bill' }).click();
  await page.getByRole('radio', { name: 'By dish' }).check();
  await page.getByRole('button', { name: `One more ${LEMAK}` }).click();
  await page.getByRole('button', { name: 'Split', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('Every dish needs a person');
  await page.getByRole('button', { name: 'Person 2' }).click();
  await page.getByRole('button', { name: `One more ${LEMAK}` }).click();
  await expect(page.getByRole('button', { name: `One more ${LEMAK}` })).toBeDisabled();
  await page.getByRole('button', { name: `One more ${LAKSA}` }).click();
  await page.getByRole('button', { name: 'Split', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Split Bill' })).toBeVisible();
  expect(sent).toEqual({
    version: 1,
    split: 'by_item',
    people: 2,
    parts: [
      [{ lineId: 'bill-line-1', quantity: 1 }],
      [
        { lineId: 'bill-line-1', quantity: 1 },
        { lineId: 'bill-line-2', quantity: 1 },
      ],
    ],
  });
});

test('a bill is made at the table and opens at once', async ({ page }) => {
  let made = 0;
  await mockApi(page, {
    override: async (route, path, method) => {
      if (method !== 'POST' || path !== '/sessions/party-5/bill') return false;
      made += 1;
      if (made === 1) {
        await route.fulfill({
          status: 422,
          json: { code: 'rule_violation', message: '', field: 'new_orders' },
        });
      } else await route.fulfill({ status: 201, json: BILL });
      return true;
    },
  });
  await page.goto('/counter');
  await tab(page, 'Tables').click();
  await page.getByRole('button', { name: /^Table 5 / }).click();
  await page.getByRole('button', { name: 'Make Bill' }).click();
  await expect(page.getByText('An order is still waiting to be accepted.')).toBeVisible();
  await page.getByRole('button', { name: 'Make Bill' }).click();
  await expect(page.getByRole('dialog', { name: 'Bill 41' })).toBeVisible();
});

test('the count comes before the answer', async ({ page }) => {
  let shift = SHIFT;
  let sent: unknown;
  await mockApi(page, {
    door: doorFor('cashier'),
    override: async (route, path) => {
      if (path === '/shifts/current') {
        await route.fulfill({ json: { shift } });
        return true;
      }
      if (path !== `/shifts/${SHIFT.id}/count`) return false;
      sent = route.request().postDataJSON();
      shift = COUNTED_SHIFT;
      await route.fulfill({ json: shift });
      return true;
    },
  });
  page.on('dialog', (dialog) => dialog.accept());
  await page.goto('/counter');
  await tab(page, 'Shift').click();
  await page.getByRole('button', { name: 'Close the Shift' }).click();
  await expect(page.getByText('2 bills are not paid yet.')).toBeVisible();
  await expect(page.getByText(/512\.35|Should be there/)).toHaveCount(0);
  await page.getByLabel('Cash counted (RM)').fill('511.85');
  await page.getByRole('button', { name: 'Submit Count' }).click();
  await expect(page.getByText('RM 0.50 short')).toBeVisible();
  await expect(page.getByText('RM 512.35')).toBeVisible();
  expect(sent).toEqual({ countedSen: 51_185 });
});

test('waiters and the kitchen see no money tabs', async ({ page }) => {
  await mockApi(page, { door: doorFor('waiter') });
  await page.goto('/counter');
  await expect(tab(page, 'Tables')).toBeVisible();
  await expect(tab(page, 'Bills')).toHaveCount(0);
  await expect(tab(page, 'Shift')).toHaveCount(0);
  await tab(page, 'Tables').click();
  await page.getByRole('button', { name: /^Table 5 / }).click();
  await expect(page.getByRole('button', { name: 'Take Order' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Make Bill' })).toHaveCount(0);
});

test('a diner who orders after the bill is told to ask staff', async ({ page }) => {
  await mockApi(page, {
    basket: [basketLine(LEMAK)],
    override: async (route, path, method) => {
      if (method !== 'POST' || path !== '/guest/rounds') return false;
      await route.fulfill({
        status: 422,
        json: { code: 'rule_violation', message: '', field: 'bill_issued' },
      });
      return true;
    },
  });
  await page.goto('/menu');
  await page.getByRole('button', { name: /View Basket/ }).click();
  await page.getByRole('button', { name: /^Send Order/ }).click();
  await expect(page.getByText('Your bill is made. Please ask our staff to add more.')).toBeVisible();
});
