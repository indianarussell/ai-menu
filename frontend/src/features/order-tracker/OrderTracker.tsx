import { useEffect, useState } from 'react';
import { BellRing, CheckCircle2, ChefHat, Clock, RotateCcw, X } from 'lucide-react';
import type { Round, RoundStatus } from '../../api/client';
import { guestTexts, type GuestText } from '../../i18n/guest';
import { useTexts } from '../../i18n';
import { formatSen } from '../../shared/money';

const STEPS = [
  { key: 'stepSent', icon: Clock },
  { key: 'stepPreparing', icon: ChefHat },
  { key: 'stepReady', icon: BellRing },
] as const;

/** What a diner sees for each state (FR-ORD-05). Step 3 means all done. */
const SHOWN: Record<RoundStatus, { step: number; headline: GuestText }> = {
  new: { step: 0, headline: 'statusSent' },
  confirmed: { step: 1, headline: 'statusPreparing' },
  preparing: { step: 1, headline: 'statusPreparing' },
  ready: { step: 2, headline: 'statusReady' },
  served: { step: 3, headline: 'statusServed' },
  completed: { step: 3, headline: 'statusCompleted' },
  cancelled: { step: 0, headline: 'statusCancelled' },
};

type Props = {
  orders: Round[];
  onDismiss: (id: string) => void;
  /** Puts the same dishes in the basket. */
  onOrderAgain: (id: string) => void;
};

/** Goes on by itself, because the estimate counts down. */
function useNow(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(timer);
  }, []);
  return now;
}

export default function OrderTracker({ orders, onDismiss, onOrderAgain }: Props) {
  const t = useTexts(guestTexts);
  const now = useNow();
  function estimate(expectedAt: string) {
    const minutes = Math.floor((Date.parse(expectedAt) - now) / 60_000);
    const from = Math.floor(minutes / 5) * 5;
    return from < 5 ? t('waitSoon') : t('wait', { from, to: from + 5 });
  }
  if (orders.length === 0) return null;

  return (
    <section aria-live="polite" className="space-y-2.5">
      {orders.map((order) => {
        const isCancelled = order.status === 'cancelled';
        const { step: stepIdx, headline } = SHOWN[order.status];
        const isCompleted = stepIdx === 3;

        return (
          <div
            key={order.id}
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
                    {t('order', {
                      number: order.orderNumber,
                      status: t(headline),
                      table: order.tableLabel,
                    })}
                  </p>
                  <p className="mt-0.5 text-[12px] text-[#6B5E54]">
                    {t('orderItems', { count: order.lines.reduce((s, line) => s + line.quantity, 0) })} ·{' '}
                    <span className="tabular-nums font-semibold text-[#1F1916]">
                      {formatSen(order.totals.totalSen)}
                    </span>
                  </p>
                  {stepIdx < 2 && !isCancelled && order.expectedAt && (
                    <p className="mt-0.5 text-[12px] text-[#6B5E54]">{estimate(order.expectedAt)}</p>
                  )}
                  {stepIdx >= 2 && (
                    <button
                      type="button"
                      onClick={() => onOrderAgain(order.id)}
                      className="mt-1 inline-flex min-h-[32px] items-center gap-1.5 text-[12px] font-semibold text-terracotta-dark hover:underline"
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                      {t('orderAgain')}
                    </button>
                  )}
                </div>
              </div>
              <button
                type="button"
                onClick={() => onDismiss(order.id)}
                aria-label={t('dismiss')}
                className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-[#8C7E72] hover:bg-black/5 hover:text-[#1F1916]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            {order.lastEdit && !isCancelled && (
              <div className="mt-2.5 rounded-xl border border-[#F0D6A8] bg-[#FFF8EA] px-3 py-2 text-[12px] text-[#7D4B07]">
                <p className="font-semibold">
                  {t('updatedByCounter')}
                  <span className="font-normal text-[#946218]"> · {order.lastEdit.summary}</span>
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
                        {t(step.key)}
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
