import { describe, expect, it } from 'vitest';
import { MENU_ITEMS } from '../data/menuItems.js';
import { WEATHER_PRESETS } from './weatherService.js';
import { askAiWaiter, isGeminiConfigured } from './aiWaiterService.js';

const weather = WEATHER_PRESETS.hot;

describe('aiWaiterService (local demo mode)', () => {
  it('reports Gemini as unconfigured without an API key', () => {
    // The test environment has no VITE_GEMINI_API_KEY, so the waiter must
    // run its labelled local fallback rather than calling the API.
    expect(isGeminiConfigured()).toBe(false);
  });

  it('parses quantities and dish aliases into basket actions', async () => {
    const result = await askAiWaiter({
      userMessage: 'Add two nasi lemak',
      tableNumber: 4,
      weather,
      menuItems: MENU_ITEMS,
      cartItems: [],
    });
    expect(result.mode).toBe('missing-key');
    expect(result.addedItems).toHaveLength(1);
    expect(result.addedItems[0]).toMatchObject({ menuItemId: 'nasi-lemak-aym', quantity: 2 });
  });

  it('accepts previously suggested dishes with a short confirmation', async () => {
    const result = await askAiWaiter({
      userMessage: 'yes add those',
      tableNumber: 4,
      weather,
      menuItems: MENU_ITEMS,
      cartItems: [],
      lastSuggestedIds: ['sarawak-laksa'],
    });
    expect(result.addedItems).toEqual([
      expect.objectContaining({ menuItemId: 'sarawak-laksa', quantity: 1 }),
    ]);
  });

  it('never adds sold-out dishes', async () => {
    const menu = MENU_ITEMS.map((item) =>
      item.id === 'nasi-lemak-aym' ? { ...item, available: false } : item
    );
    const result = await askAiWaiter({
      userMessage: 'Add two nasi lemak',
      tableNumber: 4,
      weather,
      menuItems: menu,
      cartItems: [],
    });
    expect(result.addedItems).toEqual([]);
  });

  it('removes items from the basket on request', async () => {
    const tea = MENU_ITEMS.find((i) => i.id === 'iced-teh-tarik-cincau');
    const result = await askAiWaiter({
      userMessage: 'remove the iced tea',
      tableNumber: 4,
      weather,
      menuItems: MENU_ITEMS,
      cartItems: [{ ...tea, quantity: 2 }],
    });
    expect(result.addedItems).toEqual([]);
    // No quantity was stated, so one unit is removed (not the whole line).
    expect(result.removedItems).toEqual([
      expect.objectContaining({ menuItemId: 'iced-teh-tarik-cincau', quantity: 1 }),
    ]);
  });
});
