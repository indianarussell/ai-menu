import { expect, test, type Page } from '@playwright/test';
import { doorFor, mockApi, shoot } from './support/mock-api';

// The staff entrance and the owner's pages, new in B2.

test('the first device', async ({ page }) => {
  await mockApi(page, { door: { deviceName: null, signedIn: null, people: [], needsOwner: true } });
  await page.goto('/staff');
  await expect(page.getByLabel('Your name')).toBeVisible();
  await shoot(page, 'register-first');
});

test('who is using this', async ({ page }) => {
  await mockApi(page, { door: doorFor(null) });
  await page.goto('/staff');
  await expect(page.getByRole('button', { name: 'Ben' })).toBeVisible();
  await shoot(page, 'choose-person');
  await page.getByRole('button', { name: 'Ben' }).click();
  await page.keyboard.type('4802');
  await shoot(page, 'pin-pad');
});

test('the kitchen sees fewer buttons', async ({ page }) => {
  await mockApi(page, { door: doorFor('kitchen') });
  await page.goto('/counter');
  await expect(page.getByText('#108')).toBeVisible();
  await shoot(page, 'board-kitchen', true);
});

const openAdmin = async (page: Page, path: string, name: string) => {
  await mockApi(page);
  await page.goto(path);
  await expect(page.getByRole('heading', { name, level: 1 })).toBeVisible();
};

test('staff and devices', async ({ page }) => {
  await openAdmin(page, '/admin/staff', 'Staff & Devices');
  await expect(page.getByText('Kitchen screen')).toBeVisible();
  await shoot(page, 'staff', true);
  await page.getByRole('button', { name: 'Add a Person' }).click();
  await shoot(page, 'add-person');
});

test('activity log', async ({ page }) => {
  await openAdmin(page, '/admin/audit', 'Activity Log');
  await expect(page.getByText('Approved by Aina')).toBeVisible();
  await shoot(page, 'activity-log', true);
});
