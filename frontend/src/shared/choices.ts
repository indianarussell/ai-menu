import type { Dish, LineChoice, Menu, OptionGroup, Wanted } from '../api/client';

/** Where a dish's options and the dishes of a combo are found. */
export type Book = Pick<Menu, 'dishes' | 'optionGroups'>;

export const NOTHING_WANTED: Wanted = { sizeId: null, optionIds: [], partIds: [] };

export const groupsOf = (dish: Dish, book: Book): OptionGroup[] =>
  dish.optionGroupIds.flatMap((id) => book.optionGroups.find((group) => group.id === id) ?? []);

export const partsOf = (dishIds: string[], book: Book): Dish[] =>
  dishIds.flatMap((id) => book.dishes.find((dish) => dish.id === id && dish.isAvailable) ?? []);

/** Whether one tap isn't enough, because something has to be chosen first. */
export const needsChoice = (dish: Dish, book: Book): boolean =>
  dish.sizes.length > 0 ||
  dish.combo.some((slot) => partsOf(slot.dishIds, book).length > 1) ||
  groupsOf(dish, book).some((group) => group.min > 0);

/** What is chosen before the diner has touched anything. '' is a combo's part that is still open. */
export function firstWanted(dish: Dish, book: Book): Wanted {
  const partIds = dish.combo.map(({ dishIds }) => {
    const parts = partsOf(dishIds, book);
    return parts.length === 1 ? parts[0]!.id : '';
  });
  return { ...NOTHING_WANTED, partIds };
}

export const sameWanted = (a: Wanted, b: Wanted): boolean =>
  a.sizeId === b.sizeId &&
  a.partIds.join() === b.partIds.join() &&
  [...a.optionIds].sort().join() === [...b.optionIds].sort().join();

/** What an ordered line was made with, to change it or compare it. */
export function wantedOf(choices: LineChoice[]): Wanted {
  const ids = (kind: LineChoice['kind']) =>
    choices.filter((choice) => choice.kind === kind).map((choice) => choice.id);
  return { sizeId: ids('size')[0] ?? null, optionIds: ids('option'), partIds: ids('part') };
}

/** Names of what still has to be chosen. `size` is the word for "Size". */
export function stillOpen(dish: Dish, wanted: Wanted, book: Book, size: string): string[] {
  const open = dish.sizes.length > 0 && !wanted.sizeId ? [size] : [];
  dish.combo.forEach((slot, index) => {
    if (!wanted.partIds[index]) open.push(slot.name);
  });
  for (const group of groupsOf(dish, book)) {
    const count = group.choices.filter(({ id }) => wanted.optionIds.includes(id)).length;
    if (count < group.min) open.push(group.name);
  }
  return open;
}

/** The chosen names, and what each adds, as the server will write them on the line. */
export function describe(dish: Dish, wanted: Wanted, book: Book): LineChoice[] {
  const size = dish.sizes.find(({ id }) => id === wanted.sizeId);
  return [
    ...(size ? [{ kind: 'size' as const, id: size.id, name: size.name, priceSen: 0 }] : []),
    ...groupsOf(dish, book)
      .flatMap((group) => group.choices)
      .filter(({ id }) => wanted.optionIds.includes(id))
      .map(({ id, name, priceSen }) => ({ kind: 'option' as const, id, name, priceSen })),
    ...wanted.partIds.flatMap((id) => {
      const part = book.dishes.find((other) => other.id === id);
      return part ? [{ kind: 'part' as const, id, name: part.name, priceSen: 0 }] : [];
    }),
  ];
}

/** A preview. The server's price is the real one. */
export function priceOf(dish: Dish, wanted: Wanted, book: Book): number {
  const base = dish.sizes.find(({ id }) => id === wanted.sizeId)?.priceSen ?? dish.priceSen;
  return describe(dish, wanted, book).reduce((sum, { priceSen }) => sum + priceSen, base);
}
