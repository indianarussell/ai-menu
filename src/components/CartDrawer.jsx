import { useEffect, useState } from 'react';
import { ArrowRight, Minus, Plus, Send, ShoppingBag, Sparkles, Trash2, X } from 'lucide-react';
import { formatRM } from '../data/menuItems.js';
import { calculateOrderTotals, TAX_RATE } from '../services/orderService.js';

export default function CartDrawer({
  isOpen,
  onOpen,
  onClose,
  cartItems,
  tableNumber,
  hasAiItems,
  submitting,
  onIncrement,
  onDecrement,
  onRemove,
  onNoteChange,
  onSubmitOrder,
}) {
  const totalCount = cartItems.reduce((sum, item) => sum + item.quantity, 0);
  const { subtotal, tax, total } = calculateOrderTotals(cartItems);
  const [pulseKey, setPulseKey] = useState(0);

  useEffect(() => {
    if (totalCount > 0) {
      setPulseKey((k) => k + 1);
    }
  }, [totalCount, total]);

  return (
    <>
      {/* Unmistakable Sticky Full-Width Bottom View Basket Bar */}
      <div className="pb-safe fixed inset-x-0 bottom-0 z-30 border-t border-[#EAE1D4]/90 bg-[#FAF7F2]/95 px-4 pt-2.5 backdrop-blur-md">
        <div className="mx-auto max-w-4xl">
          <button
            type="button"
            onClick={onOpen}
            className={`flex min-h-[54px] w-full items-center justify-between rounded-2xl px-3 text-left text-white shadow-[0_10px_26px_rgba(31,25,22,0.18)] transition active:scale-[0.99] sm:px-4 ${
              totalCount > 0
                ? 'bg-[#C2532B] hover:bg-[#A4421F]'
                : 'bg-[#1F1916] hover:bg-[#312823]'
            }`}
          >
            <div className="flex min-w-0 items-center gap-3">
              <div
                key={pulseKey}
                className={`relative flex h-9 w-9 items-center justify-center rounded-xl ${
                  totalCount > 0 ? 'animate-pop bg-white/20' : 'bg-white/12'
                }`}
              >
                <ShoppingBag className="h-4 w-4 text-white" />
                {totalCount > 0 && (
                  <span className="absolute -right-1.5 -top-1.5 flex h-5 min-w-[20px] items-center justify-center rounded-full bg-[#1F1916] px-1 tabular-nums text-[11px] font-bold text-white shadow-xs">
                    {totalCount}
                  </span>
                )}
              </div>
              <div className="min-w-0">
                <p className="truncate text-[11px] font-medium text-white/85">
                  {totalCount === 0
                    ? `Table ${tableNumber} · Tap any dish to add`
                    : `${totalCount} ${totalCount === 1 ? 'item' : 'items'} · Table ${tableNumber}`}
                </p>
                <p className="tabular-nums text-[16px] font-bold leading-tight text-white">
                  {formatRM(total)}
                </p>
              </div>
            </div>

            <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full bg-white/18 px-3 py-2 text-[12px] font-bold text-white sm:px-3.5 sm:text-[13px]">
              View Basket
              <ArrowRight className="h-3.5 w-3.5" />
            </span>
          </button>
        </div>
      </div>

      {/* Slide-Up Drawer Overlay */}
      {isOpen && (
        <div className="fixed inset-0 z-50 flex items-end justify-center bg-[#1F1916]/45 backdrop-blur-[2px] sm:items-center sm:p-4">
          <button
            type="button"
            aria-label="Close basket"
            onClick={onClose}
            className="absolute inset-0 cursor-default"
          />

          <section className="animate-slide-up relative z-10 flex max-h-[86vh] w-full max-w-lg flex-col overflow-hidden rounded-t-3xl bg-[#FAF7F2] shadow-2xl sm:rounded-3xl">
            {/* Drawer Handle & Header */}
            <div className="border-b border-[#EAE1D4] bg-white px-5 pb-4 pt-3">
              <div className="mx-auto mb-3 h-1 w-10 rounded-full bg-[#E1D7C8] sm:hidden" />
              <div className="flex items-start justify-between gap-3">
                <div>
                  <h2 className="font-display text-xl font-semibold text-[#1F1916]">
                    Your Order Basket
                  </h2>
                  <div className="mt-1 flex flex-wrap items-center gap-2 text-[12px] text-[#6B5E54]">
                    <span className="inline-flex items-center rounded-full bg-[#F2ECE1] px-2.5 py-0.5 font-semibold text-[#3B312A]">
                      Table {tableNumber}
                    </span>
                    {hasAiItems && (
                      <span className="inline-flex items-center gap-1 rounded-full bg-[#F8EAE3] px-2.5 py-0.5 font-medium text-[#A4421F]">
                        <Sparkles className="h-3 w-3" />
                        AI Waiter Assisted
                      </span>
                    )}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={onClose}
                  aria-label="Close basket drawer"
                  className="flex h-10 w-10 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] transition hover:bg-[#E6DDD0]"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            </div>

            {/* Cart Item List */}
            <div className="flex-1 overflow-y-auto px-5 py-4">
              {cartItems.length === 0 ? (
                <div className="flex flex-col items-center justify-center py-12 text-center">
                  <div className="mb-3 flex h-14 w-14 items-center justify-center rounded-full bg-[#F2ECE1] text-[#8C7E72]">
                    <ShoppingBag className="h-6 w-6" />
                  </div>
                  <p className="font-display text-lg font-medium text-[#1F1916]">
                    Your basket is empty
                  </p>
                  <p className="mt-1 max-w-xs text-[13px] text-[#6B5E54]">
                    Tap + Add on any dish, or open Ask AI Waiter for quick weather-matched picks.
                  </p>
                </div>
              ) : (
                <ul className="space-y-3">
                  {cartItems.map((item) => (
                    <li
                      key={item.id}
                      className="rounded-2xl border border-[#EBE2D5] bg-white p-3.5 shadow-[0_1px_4px_rgba(31,25,22,0.03)]"
                    >
                      <div className="flex items-start justify-between gap-3">
                        <div className="min-w-0 flex-1">
                          <h4 className="text-[14px] font-semibold text-[#1F1916]">
                            {item.name}
                          </h4>
                          <p className="mt-0.5 tabular-nums text-[12px] text-[#6B5E54]">
                            {formatRM(item.price)} each
                          </p>
                        </div>
                        <span className="tabular-nums text-[14px] font-bold text-[#1F1916]">
                          {formatRM(item.price * item.quantity)}
                        </span>
                      </div>

                      <div className="mt-3 flex items-center justify-between gap-3">
                        <div className="inline-flex min-h-[40px] items-center gap-1 rounded-full border border-[#E4D6C5] bg-[#FAF5EE] p-0.5">
                          <button
                            type="button"
                            onClick={() => onDecrement(item.id)}
                            aria-label={`Decrease ${item.name}`}
                            className="flex h-9 w-9 items-center justify-center rounded-full bg-white text-[#1F1916] shadow-xs hover:bg-[#F2ECE1]"
                          >
                            <Minus className="h-3.5 w-3.5" />
                          </button>
                          <span className="min-w-[24px] text-center tabular-nums text-[13px] font-bold">
                            {item.quantity}
                          </span>
                          <button
                            type="button"
                            onClick={() => onIncrement(item.id)}
                            aria-label={`Increase ${item.name}`}
                            className="flex h-9 w-9 items-center justify-center rounded-full bg-[#C2532B] text-white shadow-xs hover:bg-[#A4421F]"
                          >
                            <Plus className="h-3.5 w-3.5" />
                          </button>
                        </div>

                        <button
                          type="button"
                          onClick={() => onRemove(item.id)}
                          className="inline-flex min-h-[36px] items-center gap-1 px-2 text-[12px] font-medium text-[#9A8E83] transition hover:text-[#B42323]"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                          Remove
                        </button>
                      </div>

                      <input
                        type="text"
                        value={item.note || ''}
                        onChange={(e) => onNoteChange(item.id, e.target.value)}
                        placeholder="Special instructions (e.g. Less spicy, No ice)"
                        className="mt-2.5 min-h-[40px] w-full rounded-xl border border-[#EAE1D4] bg-[#FAF7F2] px-3 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
                      />
                    </li>
                  ))}
                </ul>
              )}
            </div>

            {/* Totals & Submit Button */}
            {cartItems.length > 0 && (
              <div className="pb-safe border-t border-[#EAE1D4] bg-white px-5 pt-4">
                <div className="mb-3 space-y-1.5 text-[13px]">
                  <div className="flex justify-between text-[#6B5E54]">
                    <span>Subtotal</span>
                    <span className="tabular-nums">{formatRM(subtotal)}</span>
                  </div>
                  <div className="flex justify-between text-[#6B5E54]">
                    <span>SST ({Math.round(TAX_RATE * 100)}%)</span>
                    <span className="tabular-nums">{formatRM(tax)}</span>
                  </div>
                  <div className="flex justify-between border-t border-[#F0E8DC] pt-2 text-[16px] font-bold text-[#1F1916]">
                    <span>Total to Pay</span>
                    <span className="tabular-nums">{formatRM(total)}</span>
                  </div>
                </div>

                <button
                  type="button"
                  disabled={submitting}
                  onClick={onSubmitOrder}
                  className="flex min-h-[52px] w-full items-center justify-center gap-2 rounded-2xl bg-[#C2532B] px-5 text-[14px] font-bold text-white shadow-[0_6px_18px_rgba(194,83,43,0.28)] transition hover:bg-[#A4421F] active:scale-[0.99] disabled:opacity-60"
                >
                  <Send className="h-4 w-4" />
                  {submitting ? 'Sending to Counter…' : `Send Order to Counter · Table ${tableNumber}`}
                </button>
                <p className="mt-2 text-center text-[11px] text-[#8C7E72]">
                  Pay at the counter after your meal. Order extra rounds anytime.
                </p>
              </div>
            )}
          </section>
        </div>
      )}
    </>
  );
}
