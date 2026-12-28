import { describe, expect, it } from 'vitest';
import {
  TAX_RATE,
  calculateOrderTotals,
  cancelOrder,
  createOrder,
  getOrderById,
  getOrders,
  overrideOrder,
  updateOrderStatus,
} from './orderService.js';

describe('calculateOrderTotals', () => {
  it('returns zero totals for an empty basket', () => {
    expect(calculateOrderTotals([])).toEqual({ subtotal: 0, tax: 0, total: 0 });
    expect(calculateOrderTotals()).toEqual({ subtotal: 0, tax: 0, total: 0 });
  });

  it('computes subtotal, 6% SST and total from price or unitPrice', () => {
    const totals = calculateOrderTotals([
      { price: 18.9, quantity: 2 },
      { unitPrice: 8.9, quantity: 1 },
    ]);
    expect(totals.subtotal).toBe(46.7);
    expect(totals.tax).toBe(2.8);
    expect(totals.total).toBe(49.5);
  });

  it('rounds to sen and applies the configured tax rate', () => {
    const totals = calculateOrderTotals([{ price: 33.333, quantity: 1 }]);
    expect(totals.subtotal).toBe(33.33);
    expect(totals.tax).toBe(Math.round(33.33 * TAX_RATE * 100) / 100);
  });
});

describe('order lifecycle', () => {
  it('seeds demo orders on first read', () => {
    const orders = getOrders();
    expect(orders.map((o) => o.orderId)).toEqual(['KH-103', 'KH-102', 'KH-101']);
  });

  it('rejects empty orders', async () => {
    await expect(createOrder({ tableNumber: 1, items: [] })).rejects.toThrow(/empty/);
  });

  it('creates orders with sequential numbers, normalized lines and totals', async () => {
    const first = await createOrder({
      tableNumber: 4,
      items: [{ menuItemId: 'x', name: 'Dish', unitPrice: 10, quantity: 2, note: ' less spicy ' }],
    });
    expect(first.orderId).toBe('KH-104');
    expect(first.orderNumber).toBe(104);
    expect(first.status).toBe('new');
    expect(first.items[0]).toMatchObject({ lineId: 'KH-104-L1', quantity: 2, note: 'less spicy', lineTotal: 20 });
    expect(first).toMatchObject({ subtotal: 20, tax: 1.2, total: 21.2, currency: 'MYR', posSynced: false });

    const second = await createOrder({
      tableNumber: 4,
      items: [{ menuItemId: 'x', name: 'Dish', price: 5, quantity: 1 }],
      source: 'AI Waiter Assisted',
    });
    expect(second.orderId).toBe('KH-105');
    expect(second.source).toBe('AI Waiter Assisted');
    expect(getOrderById('KH-105')?.orderNumber).toBe(105);
  });

  it('updates status and rejects invalid statuses', async () => {
    const created = await createOrder({
      tableNumber: 2,
      items: [{ menuItemId: 'x', name: 'Dish', price: 5, quantity: 1 }],
    });
    const updated = await updateOrderStatus(created.orderId, 'preparing');
    expect(updated.status).toBe('preparing');
    await expect(updateOrderStatus(created.orderId, 'bogus')).rejects.toThrow(/Invalid order status/);
    expect(getOrderById(created.orderId).status).toBe('preparing');
  });

  it('cancelOrder marks the order cancelled', async () => {
    const created = await createOrder({
      tableNumber: 2,
      items: [{ menuItemId: 'x', name: 'Dish', price: 5, quantity: 1 }],
    });
    expect((await cancelOrder(created.orderId)).status).toBe('cancelled');
  });

  it('overrideOrder reprices items, logs history and can advance status', async () => {
    const created = await createOrder({
      tableNumber: 3,
      items: [{ menuItemId: 'x', name: 'Dish', price: 10, quantity: 1 }],
    });
    const overridden = await overrideOrder(created.orderId, {
      items: [{ menuItemId: 'y', name: 'Swap', price: 12.5, quantity: 2 }],
      counterNote: 'Out of first dish',
      nextStatus: 'preparing',
    });
    expect(overridden.total).toBe(26.5);
    expect(overridden.status).toBe('preparing');
    expect(overridden.modifiedByCounter).toBe(true);
    expect(overridden.overrideHistory).toHaveLength(1);
    expect(overridden.overrideHistory[0]).toMatchObject({ previousTotal: created.total, newTotal: 26.5 });

    await expect(
      overrideOrder(created.orderId, { items: [] })
    ).rejects.toThrow(/at least 1 item/);
  });
});
