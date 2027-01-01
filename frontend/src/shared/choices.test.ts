import { expect, test } from 'vitest';
import type { Dish, Menu } from '../api/client';
import { describe, firstWanted, needsChoice, priceOf, sameWanted, stillOpen, wantedOf } from './choices';
import { localMenu } from './localMenu';

const none = { ms: '', zh: '' };
const choice = (id: string, priceSen: number) => ({
  id,
  name: id,
  nameIn: { ms: `${id} (ms)`, zh: '' },
  priceSen,
  isAvailable: true,
});
const dish = (id: string, more: Partial<Dish> = {}): Dish => ({
  ...({ id, name: id, nameIn: none, description: 'Tasty', descriptionIn: none } as Dish),
  ...{ priceSen: 1000, sizes: [], optionGroupIds: [], combo: [], aliases: [], isAvailable: true },
  ...more,
});
const slot = (name: string, dishIds: string[]) => ({ name, nameIn: none, dishIds });
const latte = dish('latte', { sizes: [choice('small', 900), choice('large', 1200)], optionGroupIds: ['egg', 'gone'] });
const set = dish('set', { combo: [slot('Main', ['rice']), slot('Drink', ['tea', 'latte'])] });
const menu: Menu = {
  menuVersion: 1,
  categories: [{ id: 'c', name: 'Mains', nameIn: { ms: 'Utama', zh: '' } }],
  dishes: [latte, set, dish('rice', { nameIn: { ms: 'Nasi', zh: '饭' } }), dish('tea')],
  optionGroups: [
    { id: 'egg', name: 'Egg', nameIn: none, min: 1, max: 1, version: 1, choices: [choice('soft', 0), choice('fried', 200)] },
  ],
  stations: [],
};

test('a dish asks only for what is still open', () => {
  expect(needsChoice(latte, menu)).toBe(true);
  expect(needsChoice(dish('rice'), menu)).toBe(false);
  const wanted = firstWanted(latte, menu);
  expect(stillOpen(latte, wanted, menu, 'Size')).toEqual(['Size', 'Egg']);
  const chosen = { ...wanted, sizeId: 'large', optionIds: ['fried'] };
  expect(stillOpen(latte, chosen, menu, 'Size')).toEqual([]);
  expect(priceOf(latte, chosen, menu)).toBe(1400);
  expect(describe(latte, chosen, menu).map(({ name }) => name)).toEqual(['large', 'fried']);
  expect(sameWanted(wantedOf(describe(latte, chosen, menu)), chosen)).toBe(true);
});

test('a combo fills in the parts that have only one dish', () => {
  const wanted = firstWanted(set, menu);
  expect(wanted.partIds).toEqual(['rice', '']);
  expect(stillOpen(set, wanted, menu, 'Size')).toEqual(['Drink']);
  const noTea = { ...menu, dishes: menu.dishes.map((d) => (d.id === 'tea' ? { ...d, isAvailable: false } : d)) };
  expect(firstWanted(set, noTea).partIds).toEqual(['rice', 'latte']);
  expect(needsChoice(set, noTea)).toBe(false);
});

test('the menu in Malay falls back to English, and still finds the English name', () => {
  const malay = localMenu(menu, 'ms');
  const names = malay.dishes.map(({ name }) => name);
  expect(names).toEqual(['latte', 'set', 'Nasi', 'tea']);
  expect(malay.dishes[2]!.aliases).toEqual(['rice']);
  expect(malay.dishes[0]!.sizes[0]!.name).toBe('small (ms)');
  expect(malay.optionGroups[0]!.choices[1]!.name).toBe('fried (ms)');
  expect(malay.categories[0]!.name).toBe('Utama');
  expect(localMenu(menu, 'en')).toBe(menu);
});
