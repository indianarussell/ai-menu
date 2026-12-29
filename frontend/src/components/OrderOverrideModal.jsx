import { useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeftRight,
  CheckCircle2,
  Minus,
  Plus,
  Trash2,
  X,
} from 'lucide-react';
import { formatRM } from '../data/menuItems.js';
import { calculateOrderTotals, overrideOrder, TAX_RATE } from '../services/orderService.js';

const QUICK_COUNTER_REMARKS = [
  'Ingredient out of stock',
  'Customer agreed to swap',
  'Adjusted spice level',
  'Removed unavailable add-on',
];

export default function OrderOverrideModal({
  order,
  menuItems,
  acceptMode = false,
  onClose,
  onSaved,
}) {
  const [items, setItems] = useState(() =>
    (order?.items || []).map((item) => ({ ...item }))
  );
  const [counterNote, setCounterNote] = useState(order?.counterNote || '');
  const [swapLineId, setSwapLineId] = useState(null);
  const [addItemId, setAddItemId] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

  const availableMenu = useMemo(
    () => menuItems.filter((m) => m.available !== false),
    [menuItems]
  );

  if (!order) return null;

  const originalTotal = order.total;
  const { subtotal, tax, total } = calculateOrderTotals(items);
  const diff = total - originalTotal;

  function updateQty(lineId, delta) {
    setItems((prev) =>
      prev.map((item) =>
        item.lineId === lineId
          ? {
              ...item,
              quantity: Math.max(1, item.quantity + delta),
              lineTotal: Math.max(1, item.quantity + delta) * Number(item.unitPrice),
            }
          : item
      )
    );
  }

  function updateNote(lineId, note) {
    setItems((prev) =>
      prev.map((item) => (item.lineId === lineId ? { ...item, note } : item))
    );
  }

  function removeLine(lineId) {
    setItems((prev) => prev.filter((item) => item.lineId !== lineId));
  }

  function swapLine(lineId, replacementMenuId) {
    const replacement = menuItems.find((m) => m.id === replacementMenuId);
    if (!replacement) return;
    setItems((prev) =>
      prev.map((item) => {
        if (item.lineId !== lineId) return item;
        const oldName = item.swappedFrom || item.name;
        return {
          ...item,
          menuItemId: replacement.id,
          name: replacement.name,
          unitPrice: replacement.price,
          lineTotal: replacement.price * item.quantity,
          swappedFrom: oldName,
          note: item.note
            ? item.note
            : `Swapped from ${oldName}`,
        };
      })
    );
    setSwapLineId(null);
  }

  function addExtraDish() {
    if (!addItemId) return;
    const dish = menuItems.find((m) => m.id === addItemId);
    if (!dish) return;
    setItems((prev) => [
      ...prev,
      {
        lineId: `${order.orderId}-ADD-${Date.now().toString(36)}`,
        menuItemId: dish.id,
        name: dish.name,
        unitPrice: dish.price,
        quantity: 1,
        note: 'Added by counter',
        lineTotal: dish.price,
      },
    ]);
    setAddItemId('');
  }

  function buildChangeSummary() {
    const changes = [];
    const origMap = new Map(order.items.map((i) => [i.lineId, i]));
    const newIds = new Set(items.map((i) => i.lineId));

    for (const orig of order.items) {
      if (!newIds.has(orig.lineId)) {
        changes.push(`Removed ${orig.name}`);
      }
    }
    for (const curr of items) {
      const orig = origMap.get(curr.lineId);
      if (!orig) {
        changes.push(`Added ${curr.quantity}× ${curr.name}`);
      } else if (curr.swappedFrom && curr.name !== orig.name) {
        changes.push(`Swapped ${orig.name} → ${curr.name}`);
      } else if (curr.quantity !== orig.quantity) {
        changes.push(`${curr.name} (${orig.quantity}× → ${curr.quantity}×)`);
      } else if ((curr.note || '') !== (orig.note || '')) {
        changes.push(`Updated note on ${curr.name}`);
      }
    }
    return changes.join(' · ') || 'Counter reviewed order';
  }

  async function handleSave(nextStatus = null) {
    setError('');
    if (items.length === 0) {
      setError('Keep at least 1 item, or close this dialog and cancel the order instead.');
      return;
    }
    setSaving(true);
    try {
      const updated = await overrideOrder(order.orderId, {
        items,
        counterNote,
        nextStatus,
        changeSummary: buildChangeSummary(),
      });
      onSaved?.(updated, Boolean(nextStatus));
      onClose();
    } catch (err) {
      setError(err.message || 'Could not save order override.');
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#1F1916]/50 p-3 backdrop-blur-[2px] sm:p-5">
      <button
        type="button"
        aria-label="Close order override"
        onClick={onClose}
        className="absolute inset-0 cursor-default"
      />

      <section className="animate-slide-up relative z-10 flex max-h-[90vh] w-full max-w-xl flex-col overflow-hidden rounded-3xl bg-[#FAF7F2] shadow-2xl">
        {/* Header */}
        <div className="flex items-start justify-between gap-3 border-b border-[#EAE1D4] bg-white px-5 py-4">
          <div>
            <div className="flex items-center gap-2">
              <h2 className="font-display text-xl font-semibold text-[#1F1916]">
                {acceptMode ? 'Review & Accept' : 'Override Order'} #{order.orderNumber}
              </h2>
              <span className="rounded-full bg-[#1F1916] px-2.5 py-0.5 text-[11px] font-semibold text-white">
                Table {order.tableNumber}
              </span>
            </div>
            <p className="mt-0.5 text-[12px] text-[#6B5E54]">
              Swap or remove out-of-stock items, tweak remarks, or update quantities before sending to kitchen.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] hover:bg-[#E6DDD0]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {error && (
            <div className="flex items-center gap-2 rounded-xl border border-[#F2C7C7] bg-[#FDF4F4] px-3.5 py-2.5 text-[12px] font-medium text-[#B42323]">
              <AlertTriangle className="h-4 w-4 shrink-0" />
              {error}
            </div>
          )}

          {/* Editable Lines */}
          <ul className="space-y-2.5">
            {items.map((item) => (
              <li
                key={item.lineId}
                className="rounded-2xl border border-[#E8DFD2] bg-white p-3.5 shadow-2xs"
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <h4 className="text-[14px] font-semibold text-[#1F1916]">
                      {item.name}
                    </h4>
                    <p className="tabular-nums text-[12px] text-[#6B5E54]">
                      {formatRM(item.unitPrice)} each
                      {item.swappedFrom && (
                        <span className="ml-2 rounded-full bg-[#FFF5E6] px-2 py-0.5 text-[10px] font-semibold text-[#8C5308]">
                          Replaced: {item.swappedFrom}
                        </span>
                      )}
                    </p>
                  </div>
                  <span className="tabular-nums text-[14px] font-bold text-[#1F1916]">
                    {formatRM(Number(item.unitPrice) * item.quantity)}
                  </span>
                </div>

                {/* Controls Row */}
                <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2">
                  <div className="inline-flex items-center gap-1 rounded-full border border-[#E4D6C5] bg-[#FAF5EE] p-0.5">
                    <button
                      type="button"
                      onClick={() => updateQty(item.lineId, -1)}
                      className="flex h-7 w-7 items-center justify-center rounded-full bg-white text-[#1F1916] shadow-xs hover:bg-[#F2ECE1]"
                    >
                      <Minus className="h-3.5 w-3.5" />
                    </button>
                    <span className="min-w-[24px] text-center tabular-nums text-[13px] font-bold">
                      {item.quantity}
                    </span>
                    <button
                      type="button"
                      onClick={() => updateQty(item.lineId, 1)}
                      className="flex h-7 w-7 items-center justify-center rounded-full bg-[#C2532B] text-white shadow-xs hover:bg-[#A4421F]"
                    >
                      <Plus className="h-3.5 w-3.5" />
                    </button>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() =>
                        setSwapLineId(swapLineId === item.lineId ? null : item.lineId)
                      }
                      className="inline-flex items-center gap-1 rounded-lg border border-[#DDD1C0] bg-[#FAF7F2] px-2.5 py-1 text-[11px] font-semibold text-[#3B312A] hover:border-[#C2532B]/50 hover:text-[#C2532B]"
                    >
                      <ArrowLeftRight className="h-3 w-3" />
                      Swap item
                    </button>
                    <button
                      type="button"
                      onClick={() => removeLine(item.lineId)}
                      className="inline-flex items-center gap-1 rounded-lg border border-[#F0CFCB] bg-[#FDF5F4] px-2.5 py-1 text-[11px] font-semibold text-[#B42323] hover:bg-[#FBE4E2]"
                    >
                      <Trash2 className="h-3 w-3" />
                      Remove
                    </button>
                  </div>
                </div>

                {/* Inline Swap Picker */}
                {swapLineId === item.lineId && (
                  <div className="mt-2.5 rounded-xl border border-[#ECC8B8] bg-[#FFF8F4] p-2.5">
                    <label className="mb-1 block text-[11px] font-semibold text-[#9E3E1D]">
                      Replace with another in-stock dish:
                    </label>
                    <select
                      defaultValue=""
                      onChange={(e) => {
                        if (e.target.value) swapLine(item.lineId, e.target.value);
                      }}
                      className="w-full rounded-lg border border-[#E4D6C5] bg-white px-2.5 py-1.5 text-[12px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
                    >
                      <option value="" disabled>
                        Choose replacement dish…
                      </option>
                      {availableMenu.map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.name} ({formatRM(m.price)})
                        </option>
                      ))}
                    </select>
                  </div>
                )}

                {/* Per-item note override */}
                <input
                  type="text"
                  value={item.note || ''}
                  onChange={(e) => updateNote(item.lineId, e.target.value)}
                  placeholder="Item remark (e.g. No peanuts — out of stock)"
                  className="mt-2.5 w-full rounded-lg border border-[#EAE1D4] bg-[#FAF7F2] px-2.5 py-1.5 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
                />
              </li>
            ))}
          </ul>

          {/* Add replacement / extra item */}
          <div className="flex gap-2 rounded-2xl border border-dashed border-[#D8CBB8] bg-white/80 p-3">
            <select
              value={addItemId}
              onChange={(e) => setAddItemId(e.target.value)}
              className="min-w-0 flex-1 rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] focus:border-[#C2532B] focus:bg-white focus:outline-none"
            >
              <option value="">+ Add another dish to this order…</option>
              {availableMenu.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name} — {formatRM(m.price)}
                </option>
              ))}
            </select>
            <button
              type="button"
              disabled={!addItemId}
              onClick={addExtraDish}
              className="shrink-0 rounded-xl bg-[#1F1916] px-3.5 py-2 text-[12px] font-semibold text-white hover:bg-[#352B26] disabled:opacity-40"
            >
              Add
            </button>
          </div>

          {/* Counter Remark (visible to customer too) */}
          <div className="space-y-2 rounded-2xl border border-[#E8DFD2] bg-white p-3.5">
            <label className="block text-[12px] font-semibold text-[#3B312A]">
              Counter Remark (shown to Table {order.tableNumber})
            </label>
            <div className="flex flex-wrap gap-1.5">
              {QUICK_COUNTER_REMARKS.map((chip) => (
                <button
                  key={chip}
                  type="button"
                  onClick={() => setCounterNote(chip)}
                  className={`rounded-full border px-2.5 py-1 text-[11px] font-medium transition ${
                    counterNote === chip
                      ? 'border-[#C2532B] bg-[#C2532B] text-white'
                      : 'border-[#E6DDD0] bg-[#FAF7F2] text-[#5D5148] hover:border-[#C2532B]/50'
                  }`}
                >
                  {chip}
                </button>
              ))}
            </div>
            <textarea
              rows={2}
              value={counterNote}
              onChange={(e) => setCounterNote(e.target.value)}
              placeholder="e.g. Out of tiger prawns today — swapped to Nasi Lemak per customer request"
              className="w-full rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
            />
          </div>
        </div>

        {/* Totals & Action Footer */}
        <div className="border-t border-[#EAE1D4] bg-white px-5 py-4">
          <div className="mb-3 space-y-1 text-[12px]">
            <div className="flex justify-between text-[#6B5E54]">
              <span>Subtotal + SST ({Math.round(TAX_RATE * 100)}%)</span>
              <span className="tabular-nums">
                {formatRM(subtotal)} + {formatRM(tax)}
              </span>
            </div>
            <div className="flex items-center justify-between text-[15px] font-bold text-[#1F1916]">
              <span>Updated Total</span>
              <span className="tabular-nums">
                {formatRM(total)}
                {Math.abs(diff) > 0.005 && (
                  <span
                    className={`ml-2 text-[12px] font-semibold ${
                      diff > 0 ? 'text-[#C2532B]' : 'text-[#2F6449]'
                    }`}
                  >
                    ({diff > 0 ? '+' : ''}
                    {formatRM(diff)})
                  </span>
                )}
              </span>
            </div>
          </div>

          <div className="flex flex-wrap justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-xl border border-[#DDD1C0] bg-white px-4 py-2.5 text-[13px] font-semibold text-[#3B312A] hover:bg-[#F2ECE1]"
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={() => handleSave(null)}
              className="rounded-xl border border-[#1F1916] bg-white px-4 py-2.5 text-[13px] font-semibold text-[#1F1916] hover:bg-[#F2ECE1] disabled:opacity-50"
            >
              Save Changes
            </button>
            {order.status === 'new' && (
              <button
                type="button"
                disabled={saving}
                onClick={() => handleSave('preparing')}
                className="inline-flex items-center gap-1.5 rounded-xl bg-[#C2532B] px-5 py-2.5 text-[13px] font-semibold text-white shadow-sm hover:bg-[#A4421F] disabled:opacity-50"
              >
                <CheckCircle2 className="h-4 w-4" />
                Save &amp; Accept Order
              </button>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
