import { beforeEach, expect, test, vi } from 'vitest';

const saved = new Map<string, string>();
vi.stubGlobal('localStorage', {
  getItem: (key: string) => saved.get(key) ?? null,
  setItem: (key: string, value: string) => saved.set(key, value),
  removeItem: (key: string) => saved.delete(key),
});
const { useBasket } = await import('./basketStore');
const basket = () => useBasket.getState();

beforeEach(() => basket().clear());

test('basket keeps lines with different notes', () => {
  basket().add({ dishId: 'a', quantity: 1, note: 'Less spicy' });
  basket().add({ dishId: 'a', quantity: 1 });
  basket().add({ dishId: 'a', quantity: 2, note: 'Less spicy ' });
  expect(basket().lines.map(({ quantity, note }) => [quantity, note])).toEqual([
    [3, 'Less spicy'],
    [1, ''],
  ]);
});

test('lines join only when typing is finished', () => {
  basket().add({ dishId: 'a', quantity: 1, note: 'No ice' });
  basket().add({ dishId: 'a', quantity: 1 });
  basket().update(basket().lines[1]!.lineId, { note: 'No ice' });
  expect(basket().lines).toHaveLength(2);
  basket().tidy();
  expect(basket().lines).toMatchObject([{ quantity: 2, note: 'No ice' }]);
});

test('the sending key lasts until the basket changes', () => {
  basket().add({ dishId: 'a', quantity: 1 });
  const key = basket().keyForSending();
  expect(basket().keyForSending()).toBe(key);
  basket().addOne('a');
  expect(basket().keyForSending()).not.toBe(key);
});

test('taking away the last one removes the line', () => {
  basket().add({ dishId: 'a', quantity: 1 });
  basket().removeOne('a');
  expect(basket().lines).toEqual([]);
});
