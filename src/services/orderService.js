/**
 * Order Service Adapter
 * ---------------------
 * Currently backed by localStorage + BroadcastChannel for zero-setup,
 * real-time multi-tab sync between `/menu?table=X` and `/counter`.
 *
 * To swap in Supabase or Firebase Firestore later:
 * 1. Replace the read/write helpers below with your DB client calls.
 * 2. Replace BroadcastChannel subscription in `subscribeOrders` with
 *    Supabase Realtime (`channel.on('postgres_changes', ...)`) or
 *    Firestore `onSnapshot(...)`.
 * 3. Keep the public function signatures and POS-ready order schema intact
 *    so no UI components need rewriting.
 */

const STORAGE_KEY = 'kopi_hearth_orders_v1';
const SEQ_KEY = 'kopi_hearth_order_seq_v1';
const SEEDED_KEY = 'kopi_hearth_seeded_v1';
const CHANNEL_NAME = 'kopi_hearth_orders_channel';

export const TAX_RATE = 0.06; // 6% SST
export const ORDER_STATUSES = ['new', 'preparing', 'ready', 'completed', 'cancelled'];

const round2 = (n) => Math.round((Number(n) + Number.EPSILON) * 100) / 100;

export function calculateOrderTotals(items = []) {
  const subtotal = round2(
    items.reduce((sum, item) => sum + Number(item.unitPrice ?? item.price ?? 0) * Number(item.quantity || 0), 0)
  );
  const tax = round2(subtotal * TAX_RATE);
  const total = round2(subtotal + tax);
  return { subtotal, tax, total };
}

function getChannel() {
  if (typeof window === 'undefined' || typeof BroadcastChannel === 'undefined') {
    return null;
  }
  if (!window.__kopiHearthOrderChannel) {
    window.__kopiHearthOrderChannel = new BroadcastChannel(CHANNEL_NAME);
  }
  return window.__kopiHearthOrderChannel;
}

function buildSeedOrders() {
  const now = Date.now();
  const makeTime = (minsAgo) => new Date(now - minsAgo * 60 * 1000).toISOString();

  const items101 = [
    {
      lineId: 'seed-101-1',
      menuItemId: 'nasi-lemak-aym',
      name: 'Nasi Lemak Ayam Berempah',
      unitPrice: 18.9,
      quantity: 2,
      note: 'Less spicy',
      lineTotal: 37.8,
    },
    {
      lineId: 'seed-101-2',
      menuItemId: 'iced-teh-tarik-cincau',
      name: 'Iced Teh Tarik Gula Apong',
      unitPrice: 8.9,
      quantity: 2,
      note: 'Less sweet',
      lineTotal: 17.8,
    },
  ];
  const items102 = [
    {
      lineId: 'seed-102-1',
      menuItemId: 'sarawak-laksa',
      name: 'Heritage Sarawak Laksa',
      unitPrice: 16.5,
      quantity: 1,
      note: 'Extra lime',
      lineTotal: 16.5,
    },
    {
      lineId: 'seed-102-2',
      menuItemId: 'ginger-lemongrass-tea',
      name: 'Hot Ginger Lemongrass Tea',
      unitPrice: 7.9,
      quantity: 1,
      note: '',
      lineTotal: 7.9,
    },
  ];
  const items103 = [
    {
      lineId: 'seed-103-1',
      menuItemId: 'truffle-parmesan-fries',
      name: 'Truffle Parmesan Fries',
      unitPrice: 12.9,
      quantity: 1,
      note: 'Sauce on side',
      lineTotal: 12.9,
    },
    {
      lineId: 'seed-103-2',
      menuItemId: 'burnt-cheesecake',
      name: 'Basque Burnt Cheesecake',
      unitPrice: 15.9,
      quantity: 1,
      note: '',
      lineTotal: 15.9,
    },
  ];

  return [
    {
      orderId: 'KH-103',
      orderNumber: 103,
      tableNumber: 2,
      items: items103,
      ...calculateOrderTotals(items103),
      serviceCharge: 0,
      currency: 'MYR',
      status: 'new',
      source: 'AI Waiter Assisted',
      createdAt: makeTime(2),
      updatedAt: makeTime(2),
      posSynced: false,
    },
    {
      orderId: 'KH-102',
      orderNumber: 102,
      tableNumber: 6,
      items: items102,
      ...calculateOrderTotals(items102),
      serviceCharge: 0,
      currency: 'MYR',
      status: 'preparing',
      source: 'QR Self-Order',
      createdAt: makeTime(8),
      updatedAt: makeTime(5),
      posSynced: false,
    },
    {
      orderId: 'KH-101',
      orderNumber: 101,
      tableNumber: 3,
      items: items101,
      ...calculateOrderTotals(items101),
      serviceCharge: 0,
      currency: 'MYR',
      status: 'ready',
      source: 'QR Self-Order',
      createdAt: makeTime(16),
      updatedAt: makeTime(1),
      posSynced: false,
    },
  ];
}

function ensureInitialized() {
  if (typeof window === 'undefined') return;
  if (!window.localStorage.getItem(SEEDED_KEY)) {
    const seed = buildSeedOrders();
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(seed));
    window.localStorage.setItem(SEQ_KEY, '104');
    window.localStorage.setItem(SEEDED_KEY, 'true');
  }
}

function readOrders() {
  if (typeof window === 'undefined') return [];
  ensureInitialized();
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function writeOrders(orders) {
  if (typeof window === 'undefined') return;
  window.localStorage.setItem(STORAGE_KEY, JSON.stringify(orders));
}

function notify(eventPayload) {
  const channel = getChannel();
  if (channel) {
    channel.postMessage(eventPayload);
  }
  // Custom same-tab event so components in the same tab update immediately too
  window.dispatchEvent(new CustomEvent('kopi-hearth-orders-updated', { detail: eventPayload }));
}

export function getNextOrderNumber() {
  if (typeof window === 'undefined') return 104;
  ensureInitialized();
  const current = parseInt(window.localStorage.getItem(SEQ_KEY) || '104', 10);
  const next = Number.isFinite(current) ? current : 104;
  window.localStorage.setItem(SEQ_KEY, String(next + 1));
  return next;
}

/**
 * TODO: POS Webhook / API Sync
 * Hook to push new or updated orders to an external POS system
 * (e.g., StoreHub, Loyverse, Toast, or custom kitchen printer webhook).
 */
export async function syncOrderToPOS(order, eventType = 'order.created') {
  // Example future integration:
  // await fetch(import.meta.env.VITE_POS_WEBHOOK_URL, {
  //   method: 'POST',
  //   headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
  //   body: JSON.stringify({ event: eventType, payload: order }),
  // });
  if (import.meta.env.DEV) {
    console.debug(`[POS Hook] ${eventType} queued for ${order.orderId} (Table ${order.tableNumber})`);
  }
  return { synced: false, eventType, orderId: order.orderId };
}

export function getOrders() {
  return readOrders().sort((a, b) => new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime());
}

export function getOrderById(orderId) {
  return readOrders().find((o) => o.orderId === orderId) || null;
}

export async function createOrder({ tableNumber, items, source = 'QR Self-Order' }) {
  if (!Array.isArray(items) || items.length === 0) {
    throw new Error('Cannot submit an empty order.');
  }

  const orderNumber = getNextOrderNumber();
  const orderId = `KH-${orderNumber}`;
  const nowIso = new Date().toISOString();

  const normalizedItems = items.map((item, idx) => {
    const unitPrice = round2(item.unitPrice ?? item.price ?? 0);
    const quantity = Math.max(1, Math.floor(Number(item.quantity) || 1));
    return {
      lineId: item.lineId || `${orderId}-L${idx + 1}`,
      menuItemId: item.menuItemId || item.id,
      name: item.name,
      unitPrice,
      quantity,
      note: (item.note || '').trim(),
      lineTotal: round2(unitPrice * quantity),
    };
  });

  const totals = calculateOrderTotals(normalizedItems);

  const newOrder = {
    orderId,
    orderNumber,
    tableNumber: Number(tableNumber) || 1,
    items: normalizedItems,
    subtotal: totals.subtotal,
    tax: totals.tax,
    serviceCharge: 0,
    total: totals.total,
    currency: 'MYR',
    status: 'new',
    source: source === 'AI Waiter Assisted' ? 'AI Waiter Assisted' : 'QR Self-Order',
    createdAt: nowIso,
    updatedAt: nowIso,
    posSynced: false,
  };

  const orders = readOrders();
  writeOrders([newOrder, ...orders]);
  notify({ type: 'ORDER_CREATED', order: newOrder });

  // TODO: POS Webhook / API Sync
  await syncOrderToPOS(newOrder, 'order.created');

  return newOrder;
}

export async function updateOrderStatus(orderId, nextStatus) {
  if (!ORDER_STATUSES.includes(nextStatus)) {
    throw new Error(`Invalid order status: ${nextStatus}`);
  }

  const orders = readOrders();
  const idx = orders.findIndex((o) => o.orderId === orderId);
  if (idx === -1) return null;

  const updated = {
    ...orders[idx],
    status: nextStatus,
    updatedAt: new Date().toISOString(),
  };

  const nextOrders = [...orders];
  nextOrders[idx] = updated;
  writeOrders(nextOrders);
  notify({ type: 'ORDER_UPDATED', order: updated });

  // TODO: POS Webhook / API Sync
  await syncOrderToPOS(updated, `order.status.${nextStatus}`);

  return updated;
}

export async function cancelOrder(orderId) {
  return updateOrderStatus(orderId, 'cancelled');
}

/**
 * Allows the counter/kitchen to override an existing order (e.g., when an
 * ingredient is out of stock, quantities change, or an item is substituted)
 * and optionally advance its status (such as accepting it in one step).
 */
export async function overrideOrder(orderId, { items, counterNote = '', nextStatus = null, changeSummary = '' }) {
  if (!Array.isArray(items) || items.length === 0) {
    throw new Error('An order must keep at least 1 item. Cancel the order instead if all items are unavailable.');
  }
  if (nextStatus && !ORDER_STATUSES.includes(nextStatus)) {
    throw new Error(`Invalid order status: ${nextStatus}`);
  }

  const orders = readOrders();
  const idx = orders.findIndex((o) => o.orderId === orderId);
  if (idx === -1) return null;

  const existing = orders[idx];
  const nowIso = new Date().toISOString();

  const normalizedItems = items.map((item, i) => {
    const unitPrice = round2(item.unitPrice ?? item.price ?? 0);
    const quantity = Math.max(1, Math.floor(Number(item.quantity) || 1));
    return {
      lineId: item.lineId || `${existing.orderId}-OVR-${Date.now().toString(36)}-${i}`,
      menuItemId: item.menuItemId || item.id,
      name: item.name,
      unitPrice,
      quantity,
      note: (item.note || '').trim(),
      lineTotal: round2(unitPrice * quantity),
      swappedFrom: item.swappedFrom || null,
    };
  });

  const totals = calculateOrderTotals(normalizedItems);
  const previousTotal = existing.total;

  const logEntry = {
    at: nowIso,
    previousTotal,
    newTotal: totals.total,
    summary: changeSummary || 'Order adjusted by counter',
    note: counterNote.trim(),
  };

  const updated = {
    ...existing,
    items: normalizedItems,
    subtotal: totals.subtotal,
    tax: totals.tax,
    total: totals.total,
    status: nextStatus || existing.status,
    updatedAt: nowIso,
    modifiedByCounter: true,
    counterNote: counterNote.trim(),
    overrideHistory: [...(existing.overrideHistory || []), logEntry],
  };

  const nextOrders = [...orders];
  nextOrders[idx] = updated;
  writeOrders(nextOrders);
  notify({ type: 'ORDER_OVERRIDDEN', order: updated });

  // TODO: POS Webhook / API Sync
  await syncOrderToPOS(updated, nextStatus ? `order.overridden.${nextStatus}` : 'order.overridden');

  return updated;
}

export function resetDemoOrders() {
  if (typeof window === 'undefined') return;
  const seed = buildSeedOrders();
  window.localStorage.setItem(STORAGE_KEY, JSON.stringify(seed));
  window.localStorage.setItem(SEQ_KEY, '104');
  window.localStorage.setItem(SEEDED_KEY, 'true');
  notify({ type: 'ORDERS_RESET' });
}

export function subscribeOrders(callback) {
  if (typeof window === 'undefined') return () => {};
  const channel = getChannel();

  const emit = (meta = { type: 'SYNC' }) => {
    callback(getOrders(), meta);
  };

  const handleBroadcast = (event) => {
    emit(event.data || { type: 'BROADCAST' });
  };

  const handleSameTab = (event) => {
    emit(event.detail || { type: 'LOCAL' });
  };

  const handleStorage = (event) => {
    if (event.key === STORAGE_KEY) {
      emit({ type: 'STORAGE' });
    }
  };

  if (channel) {
    channel.addEventListener('message', handleBroadcast);
  }
  window.addEventListener('kopi-hearth-orders-updated', handleSameTab);
  window.addEventListener('storage', handleStorage);

  // Immediately deliver current snapshot
  emit({ type: 'INIT' });

  return () => {
    if (channel) {
      channel.removeEventListener('message', handleBroadcast);
    }
    window.removeEventListener('kopi-hearth-orders-updated', handleSameTab);
    window.removeEventListener('storage', handleStorage);
  };
}
