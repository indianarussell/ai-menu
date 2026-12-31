import { expect, test, type Page } from '@playwright/test';
import type { Round, RoundStatus } from '../src/api/client';
import { COUNTER_EDIT, MENU, mockApi, round, settled, shoot } from './support/mock-api';

async function openMenu(page: Page, options: Parameters<typeof mockApi>[1] = {}) {
  await mockApi(page, options);
  await page.goto('/menu?table=4');
  await expect(page.getByText('31°C')).toBeVisible();
  await settled(page);
}

const card = (page: Page, dish: string) => page.locator('main article').filter({ hasText: dish });

async function fillBasket(page: Page) {
  for (const dish of ['Nasi Lemak Ayam Berempah', 'Heritage Sarawak Laksa']) {
    await card(page, dish).getByRole('button', { name: 'Add', exact: true }).click();
  }
  await card(page, 'Nasi Lemak Ayam Berempah')
    .getByRole('button', { name: /^Add one more/ })
    .click();
  // The basket shows a toast on some actions; wait so it is never in shot.
  await expect(page.getByText('3 items · Table 4')).toBeVisible();
}

test('menu', async ({ page }) => {
  await openMenu(page);
  await shoot(page, 'menu', true);
});

test('menu with sold-out dishes', async ({ page }) => {
  const dishes = MENU.dishes.map((dish, i) => ({ ...dish, isAvailable: i % 3 !== 1 }));
  await openMenu(page, { menu: { ...MENU, dishes } });
  await shoot(page, 'menu-sold-out', true);
});

test('search', async ({ page }) => {
  await openMenu(page);
  await page.getByPlaceholder('Search menu...').fill('laksa');
  await shoot(page, 'search');
  await page.getByPlaceholder('Search menu...').fill('pizza');
  await shoot(page, 'search-nothing-found');
});

for (const pill of ['Spicy', 'Veg', 'Halal/No Pork']) {
  test(`dietary filter: ${pill}`, async ({ page }) => {
    await openMenu(page);
    await page.getByRole('button', { name: pill, exact: true }).click();
    await shoot(page, `diet-${pill.toLowerCase().replace(/\W+/g, '-')}`, true);
  });
}

for (const category of ['Best Sellers', 'Specials', 'Mains', 'Sides', 'Drinks', 'Desserts']) {
  test(`category: ${category}`, async ({ page }) => {
    await openMenu(page);
    await page
      .getByRole('navigation', { name: 'Menu categories' })
      .getByRole('button', { name: category, exact: true })
      .click();
    await shoot(page, `category-${category.toLowerCase().replace(/\W+/g, '-')}`, true);
  });
}

test('weather popover', async ({ page }) => {
  await openMenu(page);
  await page.getByRole('button', { name: 'Weather and quick menu options' }).click();
  await shoot(page, 'weather-popover');
});

test('customise sheet', async ({ page }) => {
  await openMenu(page);
  await card(page, 'Nasi Lemak Ayam Berempah').getByRole('button', { name: /note|customi[sz]e/i }).first().click();
  await expect(page.getByText('Customize Dish')).toBeVisible();
  await shoot(page, 'customise');
  await page.getByRole('button', { name: 'Less spicy' }).first().click();
  await page.getByRole('button', { name: 'Increase quantity' }).click();
  await shoot(page, 'customise-with-choices');
});

test('empty basket', async ({ page }) => {
  await openMenu(page);
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByRole('button', { name: 'Close basket drawer' })).toBeVisible();
  await shoot(page, 'basket-empty');
});

test('full basket', async ({ page }) => {
  await openMenu(page);
  await fillBasket(page);
  await shoot(page, 'menu-with-basket');
  await page.getByRole('button', { name: /View Basket/ }).click();
  await expect(page.getByRole('button', { name: 'Close basket drawer' })).toBeVisible();
  await shoot(page, 'basket-full');
});

test('AI waiter', async ({ page }) => {
  const tea = MENU.dishes.find((dish) => dish.name.startsWith('Iced Teh'))!;
  await openMenu(page, {
    aiReply: {
      text: "Done! I've added Iced Teh Tarik Gula Apong to your basket.",
      addedItems: [
        { dishId: tea.id, name: tea.name, quantity: 1, note: '', unitPriceSen: tea.priceSen },
      ],
      removedItems: [],
      suggestedItemIds: [],
      mode: 'live',
    },
  });
  await page.getByRole('button', { name: 'Ask AI Waiter' }).click();
  await shoot(page, 'ai-waiter');
  await page.getByPlaceholder(/Something spicy/).fill('Add one iced teh tarik');
  await page.getByRole('button', { name: 'Send message' }).click();
  await expect(page.getByText(/^Done!/)).toBeVisible();
  await expect(page.getByText(/^Added \d item/)).toBeHidden();
  await shoot(page, 'ai-waiter-reply');
});

const steps: { name: string; status: RoundStatus; extra?: Partial<Round> }[] = [
  { name: 'sent', status: 'new' },
  { name: 'preparing', status: 'preparing' },
  { name: 'ready', status: 'ready' },
  { name: 'completed', status: 'completed' },
  { name: 'cancelled', status: 'cancelled' },
  { name: 'edited-by-counter', status: 'preparing', extra: COUNTER_EDIT },
];
for (const { name, status, extra } of steps) {
  test(`order tracker: ${name}`, async ({ page }) => {
    const placed = round({
      number: 109, table: 4, status, minutesAgo: 0, extra,
      lines: [
        { dish: 'Nasi Lemak Ayam Berempah', quantity: 2 },
        { dish: 'Heritage Sarawak Laksa', quantity: 1 },
      ],
    });
    await openMenu(page, { placed });
    await fillBasket(page);
    await page.getByRole('button', { name: /View Basket/ }).click();
    await page.getByRole('button', { name: /Send|Submit|Place/ }).click();
    const toast = page.getByText('Order #109 sent to kitchen!');
    await expect(toast).toBeVisible();
    await expect(toast).toBeHidden();
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
    await shoot(page, `tracker-${name}`);
  });
}
