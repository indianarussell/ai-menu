import { expect, test, type Page } from '@playwright/test';
import { MENU, mockApi, OUTLET, shoot } from './support/mock-api';

// Screens and states that didn't exist before B1.

async function basketShot(page: Page, name: string) {
  await page.goto('/menu?table=4');
  await page.locator('main article').first().getByRole('button', { name: 'Add', exact: true }).click();
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByRole('button', { name: 'Close basket drawer' })).toBeVisible();
  await shoot(page, name);
}

test('basket without an SST number', async ({ page }) => {
  await mockApi(page, { outlet: { ...OUTLET, taxes: [] } });
  await basketShot(page, 'basket-no-sst');
});

test('basket with a service charge', async ({ page }) => {
  await mockApi(page, { outlet: { ...OUTLET, serviceChargeBp: 1000 } });
  await basketShot(page, 'basket-service-charge');
});

test('recorded halal dishes', async ({ page }) => {
  const statuses = ['certified', 'muslim_friendly', 'non_halal', 'unspecified'] as const;
  const dishes = MENU.dishes.map((dish, i) => ({ ...dish, halalStatus: statuses[i % 4]! }));
  await mockApi(page, { menu: { ...MENU, dishes } });
  await page.goto('/menu?table=4');
  await page.getByRole('button', { name: 'Halal/No Pork' }).click();
  await expect(page.getByText('8 dishes')).toBeVisible();
  await shoot(page, 'halal-recorded', true);
});

async function openIn(page: Page, language: string) {
  await mockApi(page);
  await page.addInitScript((code) => {
    localStorage.setItem('kopi-language', JSON.stringify(code));
  }, language);
  await page.goto('/menu?table=4');
  await expect(page.locator('main article')).toHaveCount(15);
}

test('menu in Malay', async ({ page }) => {
  await openIn(page, 'ms');
  await shoot(page, 'menu-ms');
});

// No picture: Chinese letters come from the computer's own fonts, which differ.
test('menu in Chinese fits the screen', async ({ page }) => {
  await openIn(page, 'zh');
  await expect(page.getByPlaceholder('搜索菜单...')).toBeVisible();
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
});

test('menu can not be loaded', async ({ page }) => {
  await mockApi(page, {
    override: async (route, path) => {
      if (path !== '/menu') return false;
      await route.fulfill({ status: 404, json: { code: 'not_found', message: '' } });
      return true;
    },
  });
  await page.goto('/menu?table=4');
  await expect(page.getByRole('button', { name: 'Try Again' })).toBeVisible();
  await shoot(page, 'menu-down');
});

test('cancel an order', async ({ page }) => {
  await mockApi(page);
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Cancel order', exact: true }).first().click();
  await page.getByRole('button', { name: 'Out of stock' }).click();
  await shoot(page, 'cancel-order');
});

test('halal and allergens in the food editor', async ({ page }) => {
  await mockApi(page);
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Menu Manager', exact: true }).click();
  await page.getByRole('button', { name: /^Edit/ }).first().click();
  await page.getByLabel('We have checked this dish for allergens').check();
  await shoot(page, 'editor-halal');
});

test('outlet settings', async ({ page }) => {
  await mockApi(page);
  await page.goto('/admin/settings');
  await expect(page.getByLabel('Outlet name')).toHaveValue('Kopi & Hearth');
  await shoot(page, 'settings', true);
});
