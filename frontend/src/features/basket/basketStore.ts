import { create } from 'zustand';
import { createJSONStorage, persist } from 'zustand/middleware';
import { newId } from '../../shared/newId';

export type BasketLine = {
  lineId: string;
  dishId: string;
  quantity: number;
  note: string;
  fromAi: boolean;
};

type Added = { dishId: string; quantity: number; note?: string; fromAi?: boolean };

type Basket = {
  lines: BasketLine[];
  /** Goes with every attempt to send this exact basket, so retries can't order twice. */
  sendKey: string | null;
  add: (item: Added) => void;
  /** The card's + and − act on the line touched last. */
  addOne: (dishId: string) => void;
  removeOne: (dishId: string) => void;
  changeQuantity: (lineId: string, by: number) => void;
  update: (lineId: string, change: { quantity?: number; note?: string }) => void;
  /** Joins lines that have become the same, once the diner stops typing. */
  tidy: () => void;
  remove: (lineId: string, quantity?: number) => void;
  keepOnly: (dishIds: Set<string>) => void;
  keyForSending: () => string;
  clear: () => void;
};

const MAX = 50;
const clamp = (quantity: number) => Math.min(MAX, quantity);
const same = (a: { dishId: string; note: string }, b: { dishId: string; note: string }) =>
  a.dishId === b.dishId && a.note.trim() === b.note.trim();

function merge(lines: BasketLine[]): BasketLine[] {
  const merged: BasketLine[] = [];
  for (const line of lines) {
    const twin = merged.find((other) => same(other, line));
    if (twin) {
      twin.quantity = clamp(twin.quantity + line.quantity);
      twin.fromAi ||= line.fromAi;
    } else {
      merged.push({ ...line });
    }
  }
  return merged;
}

export const useBasket = create<Basket>()(
  persist(
    (set, get) => {
      /** Any change makes it a different basket, so it needs a new key. */
      const change = (work: (lines: BasketLine[]) => BasketLine[]) =>
        set(({ lines }) => ({
          lines: work(lines).filter((line) => line.quantity > 0),
          sendKey: null,
        }));
      const latest = (dishId: string) => get().lines.findLast((line) => line.dishId === dishId);
      const step = (dishId: string, by: number) => {
        const line = latest(dishId);
        if (line) get().changeQuantity(line.lineId, by);
      };

      return {
        lines: [],
        sendKey: null,
        add: ({ dishId, quantity, note = '', fromAi = false }) =>
          change((lines) =>
            merge([...lines, { lineId: newId(), dishId, quantity, note: note.trim(), fromAi }]),
          ),
        addOne: (dishId) => step(dishId, 1),
        removeOne: (dishId) => step(dishId, -1),
        changeQuantity: (lineId, by) =>
          change((lines) =>
            lines.map((line) =>
              line.lineId === lineId ? { ...line, quantity: clamp(line.quantity + by) } : line,
            ),
          ),
        update: (lineId, next) =>
          change((lines) =>
            lines.map((line) => (line.lineId === lineId ? { ...line, ...next } : line)),
          ),
        tidy: () => {
          if (merge(get().lines).length < get().lines.length) change(merge);
        },
        remove: (lineId, quantity = Infinity) =>
          change((lines) =>
            lines.map((line) =>
              line.lineId === lineId ? { ...line, quantity: line.quantity - quantity } : line,
            ),
          ),
        keepOnly: (dishIds) => change((lines) => lines.filter((line) => dishIds.has(line.dishId))),
        keyForSending: () => {
          const key = get().sendKey ?? newId();
          set({ sendKey: key });
          return key;
        },
        clear: () => set({ lines: [], sendKey: null }),
      };
    },
    {
      name: 'kopi-basket',
      storage: createJSONStorage(() => localStorage),
      partialize: ({ lines, sendKey }) => ({ lines, sendKey }),
    },
  ),
);
