import { expect, test, type Page } from '@playwright/test';
import {
  basketLine,
  boardOf,
  DEEP_MENU,
  KITCHEN,
  mockApi,
  OUTLET,
  round,
  shoot,
} from './support/mock-api';

// Sizes, options, sets, the kitchen screen and busy mode, new in B4.

const LATTE = 'Gula Melaka Pandan Latte';
const SET = 'Hearth Lunch Set';
const LEMAK = 'Nasi Lemak Ayam Berempah';
const LAKSA = 'Heritage Sarawak Laksa';

const ALMOST_GONE = {
  ...DEEP_MENU,
  dishes: DEEP_MENU.dishes.map((dish) =>
    dish.name === LAKSA ? { ...dish, portionsLeft: 3 } : dish,
  ),
};
const card = (page: Page, dish: string) => page.locator('main article').filter({ hasText: dish });

const LARGE_ICED = {
  name: LATTE,
  unitPriceSen: 1550,
  choices: [
    { kind: 'size' as const, id: 'size-large', name: 'Large', priceSen: 0 },
    { kind: 'option' as const, id: 'option-iced', name: 'Iced', priceSen: 100 },
  ],
};
const WITH_EGG = {
  quantity: 2,
  unitPriceSen: 2090,
  choices: [{ kind: 'option' as const, id: 'option-fried-egg', name: 'Fried egg', priceSen: 200 }],
};

test('sizes and portions on the menu', async ({ page }) => {
  await mockApi(page, { menu: ALMOST_GONE });
  await page.goto('/menu');
  await expect(card(page, LATTE)).toContainText('from RM 12.50');
  await expect(card(page, LAKSA)).toContainText('3 left');
  await page.getByRole('button', { name: 'Drinks', exact: true }).click();
  await shoot(page, 'menu-sizes');
});

test('choosing a size and an option', async ({ page }) => {
  await mockApi(page, { menu: DEEP_MENU });
  await page.goto('/menu');
  await card(page, LATTE).getByRole('button', { name: 'Add', exact: true }).click();
  const send = page.getByRole('button', { name: 'Please choose: Size, Hot or iced' });
  await expect(send).toBeDisabled();
  await shoot(page, 'choose-size');
  await page.getByRole('button', { name: /^Large/ }).click();
  await page.getByRole('button', { name: /^Iced/ }).click();
  await expect(page.getByRole('button', { name: 'Add to Basket · RM 15.50' })).toBeEnabled();
  await shoot(page, 'size-chosen');
});

test('choosing the parts of a set', async ({ page }) => {
  await mockApi(page, { menu: DEEP_MENU });
  await page.goto('/menu');
  await card(page, SET).getByRole('button', { name: 'Add', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Please choose: Main, Drink' })).toBeDisabled();
  await shoot(page, 'choose-set');
});

test('a basket with choices and a wait', async ({ page }) => {
  await mockApi(page, {
    menu: ALMOST_GONE,
    wait: { from: 15, to: 20 },
    basket: [
      basketLine(LEMAK, WITH_EGG),
      basketLine(LAKSA),
    ],
  });
  await page.goto('/menu');
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByText('Ready in about 15 to 20 min (estimate)')).toBeVisible();
  await shoot(page, 'basket-choices');
});

test('fewer portions left than in the basket', async ({ page }) => {
  await mockApi(page, {
    menu: ALMOST_GONE,
    basket: [basketLine(LAKSA, { quantity: 4, problem: 'not_enough' })],
  });
  await page.goto('/menu');
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByText(`Not enough left: ${LAKSA}`)).toBeVisible();
  await expect(page.getByRole('button', { name: /^Send Order/ })).toBeDisabled();
  await shoot(page, 'basket-not-enough');
});

test('a paused kitchen', async ({ page }) => {
  await mockApi(page, {
    outlet: {
      ...OUTLET,
      service: { mode: 'paused', extraMinutes: 0, until: '2026-12-30T05:00:00Z' },
    },
    basket: [basketLine(LEMAK)],
  });
  await page.goto('/menu');
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByText('The kitchen is taking a short break.')).toBeVisible();
  await expect(page.getByRole('button', { name: /^Send Order/ })).toBeDisabled();
  await shoot(page, 'basket-paused');
});

test('the menu in Malay', async ({ page }) => {
  await mockApi(page, { menu: DEEP_MENU });
  await page.addInitScript(() => localStorage.setItem('kopi-language', '"ms"'));
  await page.goto('/menu');
  await expect(page.getByRole('button', { name: 'Hidangan Utama' })).toBeVisible();
  await expect(card(page, 'Set Tengah Hari Hearth')).toBeVisible();
  await shoot(page, 'menu-malay');
});

const ORDER = round({
  number: 109,
  table: 4,
  status: 'preparing',
  minutesAgo: 4,
  extra: { expectedAt: '2026-12-30T04:42:00Z', isRush: true },
  lines: [
    { dish: LEMAK, quantity: 1 },
    { dish: LATTE, quantity: 2 },
  ],
});
ORDER.lines[1] = { ...ORDER.lines[1]!, ...LARGE_ICED, lineTotalSen: 3100 };
ORDER.totals = {
  ...{ netSen: 4990, serviceChargeSen: 0, totalSen: 5289 },
  taxes: [{ class: 'fnb', rateBp: 600, amountSen: 299 }],
};

test('an order with its remaining wait', async ({ page }) => {
  await mockApi(page, { mine: [ORDER] });
  await page.goto('/menu');
  await expect(page.getByText('Ready in about 10 to 15 min (estimate)')).toBeVisible();
  await shoot(page, 'tracker-wait');
});

test('a rush order with choices on the board', async ({ page }) => {
  await mockApi(page, {
    menu: DEEP_MENU,
    board: boardOf([ORDER]),
    outlet: {
      ...OUTLET,
      kitchenUsesScreen: true,
      service: { mode: 'busy', extraMinutes: 10, until: '2026-12-30T05:30:00Z' },
    },
  });
  await page.goto('/counter');
  await expect(page.getByText('Large · Iced +RM 1.00')).toBeVisible();
  await shoot(page, 'board-rush');
  await page.getByRole('button', { name: 'Kitchen pace: Busy' }).click();
  await shoot(page, 'kitchen-pace');
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'Edit / Override Order' }).click();
  await page.getByLabel('+ Add another dish to this order…').selectOption({ label: `${LATTE} — RM 12.50` });
  await page.getByRole('button', { name: 'Add', exact: true }).click();
  await expect(page.getByText('Still to choose: Size, Hot or iced')).toBeVisible();
  await shoot(page, 'override-choices');
});

const SCREEN_ON = { outlet: { ...OUTLET, kitchenUsesScreen: true } };

test('the kitchen screen', async ({ page }) => {
  await mockApi(page, SCREEN_ON);
  await page.goto('/kitchen');
  await expect(page.locator('main article')).toHaveCount(4);
  await shoot(page, 'kitchen', true);
  await page.getByRole('button', { name: 'Bar', exact: true }).click();
  await expect(page.locator('main article')).toHaveCount(1);
  await shoot(page, 'kitchen-bar');
});

test('the kitchen screen with nothing to do, and switched off', async ({ page }) => {
  await mockApi(page, { ...SCREEN_ON, kitchen: { ...KITCHEN, tickets: [] } });
  await page.goto('/kitchen');
  await expect(page.getByText('Nothing to make right now.')).toBeVisible();
  await shoot(page, 'kitchen-empty');
  await page.unrouteAll();
  await mockApi(page);
  await page.goto('/kitchen');
  await expect(page.getByText('The kitchen screen is switched off')).toBeVisible();
  await shoot(page, 'kitchen-off');
});

test('editing sizes, options and a set', async ({ page }) => {
  await mockApi(page, { menu: ALMOST_GONE });
  await page.goto('/counter');
  await page.getByRole('button', { name: 'Menu Manager' }).click();
  await page.getByRole('button', { name: `Portions of ${LAKSA}` }).click();
  await shoot(page, 'portions');
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'Options', exact: true }).click();
  await shoot(page, 'options');
  await page.getByRole('button', { name: /^Extras/ }).click();
  await shoot(page, 'options-edit');
  await page.keyboard.press('Escape');

  await card(page, LATTE).getByRole('button', { name: 'Edit', exact: true }).click();
  await expect(page.getByLabel('Price (RM) *')).toBeDisabled();
  await page.getByText('Sizes, Options & Station').scrollIntoViewIfNeeded();
  await shoot(page, 'editor-sizes');
  await page.getByRole('button', { name: 'Close food editor' }).first().click({ position: { x: 5, y: 5 } });

  await card(page, SET).getByRole('button', { name: 'Edit', exact: true }).click();
  await page.getByText('Malay & Chinese').scrollIntoViewIfNeeded();
  await shoot(page, 'editor-set');
});
