import { CheckCircle2, ChefHat, Clock, BellRing, X } from 'lucide-react';
import { formatRM } from '../data/menuItems.js';

const STEPS = [
  { key: 'new', label: 'Sent', icon: Clock },
  { key: 'preparing', label: 'Preparing', icon: ChefHat },
  { key: 'ready', label: 'Ready', icon: BellRing },
];

function getStepIndex(status) {
  if (status === 'completed') return 3;
  if (status === 'ready') return 2;
  if (status === 'preparing') return 1;
  return 0;
}

export default function OrderTracker({ orders, onDismiss }) {
  if (!orders || orders.length === 0) return null;

  return (
    <section aria-live="polite" className="space-y-2.5">
      {orders.map((order) => {
        const isCancelled = order.status === 'cancelled';
        const isCompleted = order.status === 'completed';
        const stepIdx = getStepIndex(order.status);

        const statusHeadline =
          order.status === 'new'
            ? 'Sent to Kitchen'
            : order.status === 'preparing'
              ? 'Preparing Now'
              : order.status === 'ready'
                ? 'Ready to Serve!'
                : order.status === 'completed'
                  ? 'Completed & Paid'
                  : 'Order Cancelled';

        return (
          <div
            key={order.orderId}
            className={`animate-slide-in rounded-2xl border p-3.5 shadow-sm ${
              order.status === 'ready'
                ? 'border-[#9CC9AC] bg-[#EDF7F0]'
                : isCancelled
                  ? 'border-[#F2C7C7] bg-[#FDF4F4]'
                  : 'border-[#E6CBB2] bg-[#FFF9F2]'
            }`}
          >
            <div className="flex items-start justify-between gap-2.5">
              <div className="flex items-start gap-2.5">
                <div
                  className={`mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full ${
                    order.status === 'ready' || isCompleted
                      ? 'bg-[#2F6449] text-white'
                      : isCancelled
                        ? 'bg-[#B42323] text-white'
                        : 'bg-[#C2532B] text-white'
                  }`}
                >
                  {order.status === 'ready' || isCompleted ? (
                    <CheckCircle2 className="h-4 w-4" />
                  ) : (
                    <ChefHat className="h-4 w-4" />
                  )}
                </div>
                <div>
                  <p className="text-[14px] font-bold leading-snug text-[#1F1916]">
                    Order #{order.orderNumber} · {statusHeadline} · Table {order.tableNumber}
                  </p>
                  <p className="mt-0.5 text-[12px] text-[#6B5E54]">
                    {order.items.reduce((s, i) => s + i.quantity, 0)} items ·{' '}
                    <span className="tabular-nums font-semibold text-[#1F1916]">
                      {formatRM(order.total)}
                    </span>
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => onDismiss(order.orderId)}
                aria-label="Dismiss order status"
                className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-[#8C7E72] hover:bg-black/5 hover:text-[#1F1916]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            {order.modifiedByCounter && !isCancelled && (
              <div className="mt-2.5 rounded-xl border border-[#F0D6A8] bg-[#FFF8EA] px-3 py-2 text-[12px] text-[#7D4B07]">
                <p className="font-semibold">
                  Updated by Counter
                  {order.overrideHistory?.length > 0 && (
                    <span className="font-normal text-[#946218]">
                      {' '}· {order.overrideHistory[order.overrideHistory.length - 1].summary}
                    </span>
                  )}
                </p>
                {order.counterNote && (
                  <p className="mt-0.5 text-[11px]">{order.counterNote}</p>
                )}
              </div>
            )}

            {!isCancelled && (
              <div className="mt-3 grid grid-cols-3 gap-2">
                {STEPS.map((step, idx) => {
                  const Icon = step.icon;
                  const done = stepIdx > idx || isCompleted;
                  const active = stepIdx === idx && !isCompleted;
                  return (
                    <div key={step.key} className="flex flex-col gap-1">
                      <div
                        className={`h-1.5 w-full rounded-full transition-colors duration-300 ${
                          done ? 'bg-[#2F6449]' : active ? 'bg-[#C2532B]' : 'bg-[#EAE1D4]'
                        }`}
                      />
                      <span
                        className={`inline-flex items-center gap-1 text-[11px] font-semibold ${
                          done ? 'text-[#2F6449]' : active ? 'text-[#A4421F]' : 'text-[#8C7E72]'
                        }`}
                      >
                        <Icon className="h-3 w-3 shrink-0" />
                        {step.label}
                      </span>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        );
      })}
    </section>
  );
}
