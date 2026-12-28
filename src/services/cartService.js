/**
 * Customer Cart Persistence
 * -------------------------
 * Persists the diner's basket (and the orders they are tracking) per table
 * in localStorage so an accidental refresh, reconnect, or tab switch on a
 * phone does not wipe an in-progress order.
 *
 * The stored basket is a snapshot only: `reconcileCartWithMenu` revalidates
 * it against the live menu on load (and whenever the menu changes) so items
 * that were deleted or marked sold out at the counter are dropped, and
 * price/name changes are picked up instead of charging a stale price.
 */

const CART_KEY_PREFIX = 'kopi_hearth_cart_v1';
const TRACKED_KEY_PREFIX = 'kopi_hearth_tracked_orders_v1';

function storageKey(prefix, tableNumber) {
  return `${prefix}_table_${Number(tableNumber) || 1}`;
}

function readStoredJson(key, fallback) {
  if (typeof window === 'undefined') return fallback;
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw);
  } catch {
    return fallback;
  }
}

function writeStoredJson(key, value) {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Storage full/blocked (e.g. private browsing): the basket still works
    // in-memory for this page load, it just will not survive a refresh.
  }
}

function sanitizeQuantity(value) {
  const qty = Math.floor(Number(value));
  return Number.isFinite(qty) && qty > 0 ? qty : 0;
}

export function loadCart(tableNumber) {
  const parsed = readStoredJson(storageKey(CART_KEY_PREFIX, tableNumber), null);
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};

  const cart = {};
  for (const [key, entry] of Object.entries(parsed)) {
    if (!entry || typeof entry !== 'object') continue;
    const id = typeof entry.id === 'string' && entry.id ? entry.id : key;
    const quantity = sanitizeQuantity(entry.quantity);
    if (!id || quantity === 0) continue;
    cart[id] = {
      ...entry,
      id,
      quantity,
      note: typeof entry.note === 'string' ? entry.note : '',
      fromAi: Boolean(entry.fromAi),
    };
  }
  return cart;
}

export function saveCart(tableNumber, cart) {
  writeStoredJson(storageKey(CART_KEY_PREFIX, tableNumber), cart || {});
}

export function loadTrackedOrderIds(tableNumber) {
  const parsed = readStoredJson(storageKey(TRACKED_KEY_PREFIX, tableNumber), null);
  if (!Array.isArray(parsed)) return [];
  return [...new Set(parsed.filter((id) => typeof id === 'string' && id))];
}

export function saveTrackedOrderIds(tableNumber, orderIds) {
  writeStoredJson(
    storageKey(TRACKED_KEY_PREFIX, tableNumber),
    Array.isArray(orderIds) ? orderIds.filter((id) => typeof id === 'string' && id) : []
  );
}

/**
 * Revalidates a basket snapshot against the live menu.
 * Returns the refreshed basket plus the entries that were dropped
 * (deleted from the menu or marked sold out) so the UI can tell the diner.
 * Pure function — safe to call outside the browser.
 */
export function reconcileCartWithMenu(cart, menuItems) {
  if (!cart || typeof cart !== 'object' || !Array.isArray(menuItems) || menuItems.length === 0) {
    return { cart: cart || {}, dropped: [] };
  }

  const byId = new Map(menuItems.map((item) => [item.id, item]));
  const nextCart = {};
  const dropped = [];

  for (const entry of Object.values(cart)) {
    const menuItem = byId.get(entry?.id);
    if (!menuItem || menuItem.available === false) {
      if (entry?.id) dropped.push(entry);
      continue;
    }
    nextCart[menuItem.id] = {
      ...menuItem,
      quantity: Math.max(1, sanitizeQuantity(entry.quantity) || 1),
      note: typeof entry.note === 'string' ? entry.note : '',
      fromAi: Boolean(entry.fromAi),
    };
  }

  return { cart: nextCart, dropped };
}
