import { QueryClient } from '@tanstack/react-query';
import { beforeEach, expect, test, vi } from 'vitest';
import type { Basket, BasketLine } from '../../api/client';

const saved = new Map<string, string>();
vi.stubGlobal('localStorage', {
  getItem: (key: string) => saved.get(key) ?? null,
  setItem: (key: string, value: string) => saved.set(key, value),
  removeItem: (key: string) => saved.delete(key),
});
vi.stubGlobal('window', globalThis);
const { BASKET, basketActions, keyFor, sendEdits, useUnsent, withEdits } =
  await import('./basketStore');

/** A tiny server. `answer` lets a test break it. */
let stored: BasketLine[] = [];
let calls: string[] = [];
let answer: (method: string) => Response | null = () => null;
const totals = { netSen: 0, serviceChargeSen: 0, taxes: [], totalSen: 0 };
const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });
vi.stubGlobal('fetch', async (url: string, { method, body }: RequestInit) => {
  await Promise.resolve();
  const id = url.split('/').at(-1)!;
  const input = body ? JSON.parse(String(body)) : { quantity: 0 };
  calls.push(`${method} ${input.quantity}`);
  const special = answer(method!);
  if (special) return special;
  const old = stored.find((line) => line.id === id);
  if (method === 'DELETE') stored = stored.filter((line) => line !== old);
  else if (old) Object.assign(old, input);
  else if (!input.isNew) return json({ code: 'not_found', message: '' }, 404);
  else stored.push({ ...input, id, name: 'A', guestId: 'me', isMine: true, problem: null, choices: [], unitPriceSen: 100 });
  return json({ lines: structuredClone(stored), totals, myTotals: totals, wait: null } satisfies Basket);
});

const client = new QueryClient();
const problems: string[] = [];
const onProblem = (problem: { code: string }) => void problems.push(problem.code);
const idle = () => sendEdits(client, onProblem);
const dish = (dishId: string, quantity = 1, note = '') => ({
  ...{ dishId, quantity, note, choices: [] },
  wanted: { sizeId: null, optionIds: [], partIds: [] },
  name: 'A',
  unitPriceSen: 100,
});
const shown = () =>
  withEdits(client.getQueryData<Basket>(BASKET)?.lines ?? [], useUnsent.getState().edits, 'me').map(
    ({ quantity, note }) => [quantity, note],
  );
let basket: ReturnType<typeof basketActions>;

beforeEach(() => {
  stored = [];
  calls = [];
  problems.length = 0;
  answer = () => null;
  client.clear();
  useUnsent.setState({ owner: null, edits: {}, sending: null });
  basket = basketActions(client, 'me', onProblem);
});

test('basket keeps lines with different notes', async () => {
  basket.add(dish('a', 1, 'Less spicy'));
  basket.add(dish('a'));
  basket.add(dish('a', 2, 'Less spicy '));
  const expected = [
    [3, 'Less spicy'],
    [1, ''],
  ];
  expect(shown()).toEqual(expected);
  await idle();
  expect(shown()).toEqual(expected);
  expect(stored).toHaveLength(2);
});

test('quick taps show at once and are sent as few requests', async () => {
  basket.add(dish('a'));
  for (let tap = 0; tap < 5; tap += 1) basket.addOne('a');
  expect(shown()).toEqual([[6, '']]);
  await idle();
  expect(stored[0]!.quantity).toBe(6);
  expect(calls).toEqual(['PUT 1', 'PUT 6']);
});

test('lines join only when typing is finished', async () => {
  basket.add(dish('a', 1, 'No ice'));
  basket.add(dish('a'));
  await idle();
  basket.update(stored[1]!.id, { note: 'No ice' });
  expect(shown()).toHaveLength(2);
  basket.tidy();
  expect(shown()).toEqual([[2, 'No ice']]);
  await idle();
  expect(stored).toMatchObject([{ quantity: 2, note: 'No ice' }]);
});

test('changes wait on the phone while there is no connection', async () => {
  answer = () => new Response('<html>bad gateway</html>', { status: 502 });
  basket.add(dish('a'));
  await idle();
  expect(stored).toEqual([]);
  expect(shown()).toEqual([[1, '']]);
  expect(JSON.parse(saved.get('kopi-unsent-2')!).owner).toBe('me');
  answer = () => null;
  await idle();
  expect(stored).toHaveLength(1);
  expect(problems).toEqual([]);
});

test('a line a friend has just sent is not added again', async () => {
  basket.add(dish('a'));
  await idle();
  stored = []; // Ben sent everything, and this phone hasn't heard yet.
  basket.addOne('a');
  await idle();
  expect(stored).toEqual([]);
  expect(problems).toEqual(['not_found']);
});

test('taking away the last one removes the line', async () => {
  basket.add(dish('a'));
  await idle();
  basket.removeOne('a');
  expect(shown()).toEqual([]);
  await idle();
  expect(stored).toEqual([]);
});

test("another table's changes are dropped", () => {
  answer = () => new Response('', { status: 502 });
  basket.add(dish('a'));
  basketActions(client, 'someone-new', onProblem);
  expect(useUnsent.getState().edits).toEqual({});
});

test('the sending key lasts until the lines change', () => {
  const key = keyFor(['x', 'y']);
  expect(keyFor(['y', 'x'])).toBe(key);
  expect(keyFor(['x'])).not.toBe(key);
});
