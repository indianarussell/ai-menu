import { describe, expect, it } from 'vitest';
import { MENU_ITEMS } from '../data/menuItems.js';
import {
  deleteMenuItem,
  getMenuItemById,
  getMenuItems,
  saveMenuItem,
  toggleItemAvailability,
} from './menuService.js';

describe('menuService', () => {
  it('seeds the full demo menu on first read', () => {
    const items = getMenuItems();
    expect(items).toHaveLength(MENU_ITEMS.length);
    expect(items.every((i) => i.available !== false)).toBe(true);
  });

  it('validates dish name and price', () => {
    expect(() => saveMenuItem({ name: '  ', price: 10 })).toThrow(/name is required/);
    expect(() => saveMenuItem({ name: 'Dish', price: -1 })).toThrow(/valid price/);
    expect(() => saveMenuItem({ name: 'Dish', price: 'abc' })).toThrow(/valid price/);
  });

  it('adds a new dish with a slug id and normalized fields', () => {
    const saved = saveMenuItem({
      name: 'Test Laksa Special',
      category: 'Mains',
      price: 15.5,
      prepTime: 9,
      description: 'Test dish',
      isBestSeller: true,
    });
    expect(saved.id).toMatch(/^test-laksa-special-[a-z0-9]+$/);
    expect(saved.available).toBe(true);
    expect(saved.tags).toContain('Best Seller');
    expect(getMenuItemById(saved.id)?.name).toBe('Test Laksa Special');
    expect(getMenuItems()).toHaveLength(MENU_ITEMS.length + 1);
  });

  it('updates an existing dish in place', () => {
    const saved = saveMenuItem({ name: 'Rename Me', category: 'Sides', price: 5 });
    const updated = saveMenuItem({ ...saved, name: 'Renamed', price: 6.25 });
    expect(updated.id).toBe(saved.id);
    expect(getMenuItemById(saved.id)).toMatchObject({ name: 'Renamed', price: 6.25 });
    expect(getMenuItems()).toHaveLength(MENU_ITEMS.length + 1);
  });

  it('toggles availability and deletes dishes', () => {
    const saved = saveMenuItem({ name: 'To Toggle', category: 'Drinks', price: 4 });
    expect(toggleItemAvailability(saved.id).available).toBe(false);
    expect(getMenuItemById(saved.id).available).toBe(false);
    expect(toggleItemAvailability(saved.id).available).toBe(true);
    expect(toggleItemAvailability('no-such-id')).toBeNull();

    deleteMenuItem(saved.id);
    expect(getMenuItemById(saved.id)).toBeNull();
  });
});
