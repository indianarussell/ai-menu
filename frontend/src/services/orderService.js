import { api, poll } from './api.js';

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

let cache = [];
const listeners = new Set();
const isStaff = () => window.location.pathname.startsWith('/counter');
const tokens = () => JSON.parse(localStorage.getItem('myOrderTokens') || '[]');
const emit = (meta) => listeners.forEach((cb) => cb(cache, meta));
let loaded = false;

async function refresh() {
  const next = isStaff() ? await api('/orders', { staff: true }) : await api(`/my-orders?t=${tokens().join(',')}`);
  const fresh = loaded ? next.find((o) => !cache.some((c) => c.orderId === o.orderId)) : null;
  cache = next;
  loaded = true;
  emit(fresh ? { type: 'ORDER_CREATED', order: fresh } : { type: 'SYNC' });
}

export function getOrders() { return cache; }

export async function createOrder({ tableNumber, items, source }) {
  const { token, ...order } = await api('/orders', { method: 'POST', body: { tableNumber, items, source } });
  localStorage.setItem('myOrderTokens', JSON.stringify([token, ...tokens()].slice(0, 20)));
  cache = [order, ...cache];
  emit({ type: 'ORDER_CREATED', order });
  return order;
}

async function patch(orderId, body, type) {
  try {
    const order = await api(`/orders/${orderId}`, { method: 'PATCH', body, staff: true });
    cache = cache.map((o) => (o.orderId === orderId ? order : o));
    emit({ type, order });
    return order;
  } catch (err) {
    window.alert(err.message);
    throw err;
  }
}

export const updateOrderStatus = (orderId, status) => patch(orderId, { status }, 'ORDER_UPDATED');
export const cancelOrder = (orderId) => updateOrderStatus(orderId, 'cancelled');
export const overrideOrder = (orderId, { nextStatus, ...rest }) =>
  patch(orderId, { ...rest, status: nextStatus }, 'ORDER_OVERRIDDEN');

export function resetDemoOrders() {
  window.alert('Demo reset is turned off now that orders are in the database.');
}

export function subscribeOrders(callback) {
  listeners.add(callback);
  callback(cache, { type: 'INIT' });
  const stop = poll(refresh, 4000);
  return () => { listeners.delete(callback); stop(); };
}
