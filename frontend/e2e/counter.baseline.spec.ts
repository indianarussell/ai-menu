import { expect, test, type Page } from '@playwright/test';
import { boardOf, mockApi, shoot } from './support/mock-api';

async function openCounter(page: Page, options: Parameters<typeof mockApi>[1] = {}) {
  await mockApi(page, options);
  await page.goto('/counter');
  await expect(page.getByRole('heading', { name: 'Counter Order Board' })).toBeVisible();
}

const ticket = (page: Page, number: number) =>
  page.locator('article').filter({ hasText: `#${number}` });

test('order board', async ({ page }) => {
  await openCounter(page);
  await expect(ticket(page, 108)).toBeVisible();
  await shoot(page, 'board', true);
});

test('empty order board', async ({ page }) => {
  await openCounter(page, { board: boardOf([]) });
  await shoot(page, 'board-empty', true);
});

for (const filter of ['New', 'Preparing', 'Ready / Completed', 'Cancelled']) {
  test(`board filter: ${filter}`, async ({ page }) => {
    await openCounter(page);
    await expect(ticket(page, 108)).toBeVisible();
    await page.getByRole('button', { name: filter, exact: true }).click();
    await shoot(page, `board-${filter.toLowerCase().replace(/\W+/g, '-')}`, true);
  });
}

test('edit an order', async ({ page }) => {
  await openCounter(page);
  await ticket(page, 108).getByRole('button', { name: 'Edit / Swap Before Accepting' }).click();
  await expect(page.getByRole('button', { name: 'Close order override' })).toBeAttached();
  await shoot(page, 'override');
  await page.getByRole('button', { name: /^Swap/ }).first().click();
  await shoot(page, 'override-swap');
});

test('menu manager', async ({ page }) => {
  await openCounter(page);
  await page.getByRole('button', { name: 'Menu Manager', exact: true }).click();
  await expect(page.getByText(/^15 dishes/)).toBeVisible();
  await shoot(page, 'menu-manager', true);
});

test('food editor', async ({ page }) => {
  await openCounter(page);
  await page.getByRole('button', { name: 'Menu Manager', exact: true }).click();
  await page.getByRole('button', { name: 'Add New Food' }).click();
  await shoot(page, 'editor-new');
  await page.getByRole('button', { name: 'Close food editor' }).click({ position: { x: 5, y: 5 } });
  await page.getByRole('button', { name: /^Edit/ }).first().click();
  await shoot(page, 'editor-existing');
});

test('table QR codes', async ({ page }) => {
  await openCounter(page);
  await page.getByRole('button', { name: 'Table QRs' }).click();
  await expect(page.getByRole('button', { name: 'Close QR modal' })).toBeAttached();
  await shoot(page, 'table-qr');
});
