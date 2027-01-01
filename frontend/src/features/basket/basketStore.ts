import type { QueryClient } from '@tanstack/react-query';
import { create } from 'zustand';
import { ApiProblem, request, type Basket, type BasketLine, type Wanted } from '../../api/client';
import { sameWanted } from '../../shared/choices';
import { newId } from '../../shared/newId';
import { readJson, writeJson } from '../../shared/storage';

// The basket itself lives on the server, shared by everyone at the table. This
// phone keeps only its own changes that the server hasn't confirmed yet. They
// show at once, survive a refresh, and are sent when there is a connection.

type Content = Pick<
  BasketLine,
  'dishId' | 'name' | 'unitPriceSen' | 'choices' | 'quantity' | 'note' | 'fromAi'
> & { wanted: Wanted };
/** How a line should be in the end. Quantity 0 removes it. */
export type Edit = Content & { isNew: boolean };
type Edits = Record<string, Edit>;

type Unsent = {
  /** Whose changes these are. Another table's must never arrive here. */
  owner: string | null;
  edits: Edits;
  /** Goes with every try to send the same lines, so retries can't order twice. */
  sending: { key: string; lines: string } | null;
};

// Another name than in B3, whose saved changes know nothing of sizes and extras.
const SAVED = 'kopi-unsent-2';
const NOTHING: Unsent = { owner: null, edits: {}, sending: null };
export const useUnsent = create<Unsent>(() => readJson(SAVED, NOTHING));
useUnsent.subscribe((state) => writeJson(SAVED, state));

const MAX = 50;
const RETRY_MS = 3_000;
export const BASKET = ['basket'];

/** `wanted` always has all its fields when it comes from the server. */
type Mine = BasketLine & { wanted: Wanted };

/** The server's basket with this phone's unsent changes on top. */
export function withEdits(lines: BasketLine[], edits: Edits, me: string): Mine[] {
  const known = new Set(lines.map((line) => line.id));
  const changed = (lines as Mine[]).map((line) => {
    const edit = edits[line.id];
    if (!edit) return line;
    const { quantity, note, fromAi, wanted, choices, unitPriceSen } = edit;
    return { ...line, quantity, note, fromAi, wanted, choices, unitPriceSen };
  });
  const added = Object.entries(edits)
    .filter(([id, edit]) => edit.isNew && !known.has(id))
    .map(([id, { isNew: _, ...content }]) => ({
      id,
      guestId: me,
      isMine: true,
      problem: null,
      ...content,
    }));
  return [...changed, ...added].filter((line) => line.quantity > 0);
}

type Kind = Pick<Content, 'dishId' | 'note' | 'wanted'>;
const same = (a: Kind, b: Kind) =>
  a.dishId === b.dishId && a.note.trim() === b.note.trim() && sameWanted(a.wanted, b.wanted);

export type Added = Omit<Content, 'note' | 'fromAi'> &
  Partial<Pick<Content, 'note' | 'fromAi'>>;

/** Everything one phone can do to the basket. Stable, so cards don't redraw. */
export function basketActions(
  client: QueryClient,
  me: string,
  onProblem: (problem: ApiProblem) => void,
) {
  if (useUnsent.getState().owner !== me) useUnsent.setState({ ...NOTHING, owner: me });

  const mine = (): Mine[] =>
    withEdits(client.getQueryData<Basket>(BASKET)?.lines ?? [], useUnsent.getState().edits, me).filter(
      (line) => line.isMine,
    );
  const latest = (dishId: string) => mine().findLast((line) => line.dishId === dishId);

  function put(line: Content & { id: string }, change: Partial<Content>, isNew = false) {
    const { id, dishId, name, unitPriceSen, wanted, choices, quantity, note, fromAi } = line;
    useUnsent.setState(({ edits }) => {
      const edit: Edit = {
        ...{ dishId, name, unitPriceSen, wanted, choices, quantity, note, fromAi },
        ...change,
        isNew: isNew || (edits[id]?.isNew ?? false),
      };
      edit.quantity = Math.max(0, Math.min(MAX, edit.quantity));
      return { edits: { ...edits, [id]: edit } };
    });
    void sendEdits(client, onProblem);
  }

  function add({ note = '', fromAi = false, ...item }: Added) {
    const line = { ...item, note: note.trim(), fromAi };
    const twin = mine().find((other) => same(other, line));
    if (twin) {
      put(twin, { quantity: twin.quantity + line.quantity, fromAi: twin.fromAi || fromAi });
    } else {
      put({ ...line, id: newId() }, {}, true);
    }
  }

  const change = (id: string, make: (line: Mine) => Partial<Content>) => {
    const line = mine().find((other) => other.id === id);
    if (line) put(line, make(line));
  };
  const changeQuantity = (id: string, by: number) =>
    change(id, ({ quantity }) => ({ quantity: quantity + by }));
  const step = (dishId: string, by: number) => {
    const line = latest(dishId);
    if (line) changeQuantity(line.id, by);
  };

  return {
    add,
    /** The card's + and − act on the line touched last. */
    addOne: (dishId: string) => step(dishId, 1),
    removeOne: (dishId: string) => step(dishId, -1),
    changeQuantity,
    update: (id: string, next: Partial<Content>) => change(id, () => next),
    remove: (id: string, quantity = Infinity) => changeQuantity(id, -quantity),
    /** Joins lines that have become the same, once the diner stops typing. */
    tidy: () => {
      const seen: Mine[] = [];
      for (const line of mine()) {
        const twin = seen.find((other) => same(other, line));
        if (twin) {
          put(twin, { quantity: twin.quantity + line.quantity });
          put(line, { quantity: 0 });
        } else seen.push(line);
      }
    },
  };
}

/** The same key for the same lines, until they are sent. */
export function keyFor(lineIds: string[]): string {
  const lines = [...lineIds].sort().join(' ');
  const { sending } = useUnsent.getState();
  if (sending?.lines === lines) return sending.key;
  const key = newId();
  useUnsent.setState({ sending: { key, lines } });
  return key;
}

function done(id: string, edit: Edit) {
  useUnsent.setState(({ edits }) => {
    // The diner may have tapped again meanwhile. Then the newer one still waits.
    if (edits[id] !== edit) return {};
    const { [id]: _, ...rest } = edits;
    return { edits: rest };
  });
}

let working: Promise<void> | null = null;
let retry: number | undefined;

/**
 * Sends what is waiting, one after another, so changes can't overtake each
 * other. Five quick taps become one or two requests. Resolves when all have
 * arrived, or when there is no connection.
 */
export function sendEdits(
  client: QueryClient,
  onProblem: (problem: ApiProblem) => void,
): Promise<void> {
  working ??= sendAll(client, onProblem).finally(() => {
    working = null;
  });
  return working;
}

async function sendAll(client: QueryClient, onProblem: (problem: ApiProblem) => void) {
  window.clearTimeout(retry);
  for (;;) {
    const next = Object.entries(useUnsent.getState().edits)[0];
    if (!next) return;
    const [id, edit] = next;
    const { dishId, quantity, wanted, note, fromAi, isNew } = edit;
    try {
      const basket = await request<Basket>(
        `/guest/basket/lines/${id}`,
        quantity > 0
          ? { method: 'PUT', body: { dishId, quantity, wanted, note, fromAi, isNew } }
          : { method: 'DELETE' },
      );
      // A slower answer to an earlier question must not replace this one.
      await client.cancelQueries({ queryKey: BASKET });
      client.setQueryData(BASKET, basket);
      done(id, edit);
    } catch (error) {
      const refused = error instanceof ApiProblem && error.status < 500 && error.status !== 429;
      if (!refused) {
        retry = window.setTimeout(() => void sendEdits(client, onProblem), RETRY_MS);
        return;
      }
      done(id, edit);
      void client.invalidateQueries({ queryKey: BASKET });
      onProblem(error);
    }
  }
}
