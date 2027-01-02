import { expect, test } from '@playwright/test';
import { doorFor, mockApi, NO_PRINTING, OUTLET, PRINT_TROUBLE, shoot } from './support/mock-api';

// The Printing page and the warnings about paper, new in P1.

test('the printing page', async ({ page }) => {
  await mockApi(page);
  await page.goto('/admin/printing');
  await expect(page.getByText('Out of paper')).toBeVisible();
  await expect(page.getByText('Status not available')).toBeVisible();
  await expect(page.getByLabel('Desserts')).toHaveValue('');
  await shoot(page, 'printing', true);
});

test('connecting a computer', async ({ page }) => {
  await mockApi(page, {
    printers: { agents: [], printers: [], routes: [] },
    override: (route, path, method) => {
      if (method !== 'POST' || path !== '/admin/printing/code') {
        return false;
      }
      void route.fulfill({ json: { code: 'KP4T-9WX2', expiresAt: '2026-12-29T04:40:00Z' } });
      return true;
    },
  });
  await page.goto('/admin/printing');
  await expect(page.getByText('No computer yet')).toBeVisible();
  await page.getByRole('button', { name: 'Connect a Computer' }).click();
  await expect(page.getByRole('dialog').getByText('KP4T-9WX2')).toBeVisible();
  await shoot(page, 'printing-code');
});

test('a printer without paper, on the counter', async ({ page }) => {
  await mockApi(page, { printing: PRINT_TROUBLE });
  await page.goto('/counter');
  await expect(page.getByText('Kitchen printer: Out of paper')).toBeVisible();
  await expect(page.getByText('Not printed: #1041 · Table 7')).toBeVisible();
  await shoot(page, 'counter-print-trouble');
});

test('printing is offline, on the kitchen screen', async ({ page }) => {
  await mockApi(page, {
    door: doorFor('kitchen'),
    outlet: { ...OUTLET, kitchenUsesScreen: true },
    printing: { ...NO_PRINTING, isOn: true, isOffline: true },
  });
  await page.goto('/kitchen');
  await expect(page.getByText('Printing is offline. Use the kitchen screen.')).toBeVisible();
  await shoot(page, 'kitchen-print-offline');
});

test('a slip is printed again, or taken off the list', async ({ page }) => {
  const asked: string[] = [];
  let printing = PRINT_TROUBLE;
  await mockApi(page, {
    override: (route, path, method) => {
      if (method === 'GET' && path === '/printing') {
        void route.fulfill({ json: printing });
        return true;
      }
      if (method !== 'POST') return false;
      asked.push(path);
      const problems = printing.problems.filter(({ id }) => !path.includes(id));
      printing = { ...printing, problems };
      void route.fulfill({ status: 204 });
      return true;
    },
  });
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Print Again' }).first().click();
  await expect(page.getByText('Sent to the printer.')).toBeVisible();
  await expect(page.getByText('#1041 · Table 7')).toBeHidden();
  await page.getByRole('button', { name: /The kitchen knows about #1038/ }).click();
  await expect(page.getByText('#1038 · Table 2')).toBeHidden();
  await page.getByRole('button', { name: 'Print Kitchen Slip Again' }).first().click();
  await expect.poll(() => asked).toEqual([
    '/printing/jobs/job-1/print',
    '/printing/jobs/job-2/done',
    expect.stringMatching(/^\/rounds\/.+\/print$/),
  ]);
});

test('routing a printer', async ({ page }) => {
  const sent: unknown[] = [];
  await mockApi(page, {
    override: (route, path, method) => {
      if (method !== 'PUT') return false;
      sent.push([path, route.request().postDataJSON()]);
      void route.fulfill({ status: 204 });
      return true;
    },
  });
  await page.goto('/admin/printing');
  await page.getByLabel('Desserts').selectOption('Counter printer');
  await expect(page.getByText('Saved.')).toBeVisible();
  await page.getByLabel('Backup').selectOption('No backup');
  await expect.poll(() => sent).toEqual([
    ['/admin/printing/routes/station-dessert', { printerId: 'printer-3' }],
    ['/admin/printing/routes/backup', { printerId: null }],
  ]);
});
