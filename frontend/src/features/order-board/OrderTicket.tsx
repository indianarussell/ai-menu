import { memo } from 'react';
import {
  ArrowRight,
  BellRing,
  CheckCircle2,
  Clock,
  Pencil,
  Printer,
  QrCode,
  Sparkles,
  XCircle,
  Zap,
} from 'lucide-react';
import type { Round } from '../../api/client';
import type { RoundStep } from '../../api/staff';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { moneyTexts } from '../../i18n/money';
import { printingTexts } from '../../i18n/printing';
import { staffTexts, type StaffText } from '../../i18n/staff';
import { ChoiceList } from '../../shared/ChoicePicker';
import { formatElapsed, minutesSince } from '../../shared/elapsed';
import { formatRate, formatSen } from '../../shared/money';
import { useMe } from '../staff/me';

const URGENT_AFTER_MINUTES = 5;

const formatTime = (time: string) =>
  new Date(time).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });

/** The one button that moves an order on, for each state that has one. */
const NEXT = {
  new: {
    step: 'accept',
    needs: 'accept_round',
    label: 'accept',
    icon: ArrowRight,
    color: 'bg-[#C2532B] hover:bg-[#A4421F]',
  },
  confirmed: {
    step: 'start',
    needs: 'advance_round',
    label: 'start',
    icon: ArrowRight,
    color: 'bg-[#C2532B] hover:bg-[#A4421F]',
  },
  preparing: {
    step: 'ready',
    needs: 'advance_round',
    label: 'markReady',
    icon: BellRing,
    color: 'bg-[#2F6449] hover:bg-[#234E38]',
  },
  ready: {
    step: 'serve',
    needs: 'serve_round',
    label: 'markServed',
    icon: CheckCircle2,
    color: 'bg-[#1F1916] hover:bg-[#352B26]',
  },
} as const satisfies Partial<
  Record<
    Round['status'],
    { step: RoundStep; needs: string; label: StaffText; icon: typeof Clock; color: string }
  >
>;

type Props = {
  order: Round;
  nowMs: number;
  onAdvance: (order: Round, step: RoundStep) => void;
  onCancel: (order: Round) => void;
  onEditOrder: (order: Round) => void;
  onRush: (order: Round) => void;
  /** Only where a printer is set up. */
  onPrint: ((order: Round) => void) | undefined;
};

/** Memoised: a new order must not redraw every other ticket. */
export default memo(function OrderTicket({
  order,
  nowMs,
  onAdvance,
  onCancel,
  onEditOrder,
  onRush,
  onPrint,
}: Props) {
  const t = useTexts(staffTexts);
  const kitchen = useTexts(kitchenTexts);
  const money = useTexts(moneyTexts);
  const printing = useTexts(printingTexts);
  const { status } = order;
  const isAi = order.source === 'ai_waiter';
  const isDone = status === 'served' || status === 'completed';
  const elapsed = minutesSince(order.createdAt, nowMs);
  const isUrgent = status === 'new' && elapsed >= URGENT_AFTER_MINUTES;
  const { can } = useMe();
  const next = status in NEXT ? NEXT[status as keyof typeof NEXT] : null;
  // What is on a bill only changes after that bill is taken back.
  const isOnBill = order.billId != null;
  const canCancel = !isOnBill && can(status === 'new' ? 'cancel_new_round' : 'void_confirmed');

  return (
    <article
      className={`animate-slide-in rounded-2xl border bg-white p-4 shadow-[0_2px_10px_rgba(31,25,22,0.04)] transition ${
        isUrgent
          ? 'border-[#DC6B42] ring-1 ring-[#DC6B42]/20'
          : status === 'ready'
            ? 'border-[#BBD9C6]'
            : 'border-[#E8DFD2]'
      } ${isDone || status === 'cancelled' ? 'opacity-80' : ''}`}
    >
      {/* Ticket Header */}
      <div className="flex items-start justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <span className="font-display text-lg font-semibold text-[#1F1916]">
            #{order.orderNumber}
          </span>
          <span className="inline-flex items-center rounded-full bg-[#1F1916] px-2.5 py-0.5 text-[11px] font-semibold text-white">
            {order.isTakeaway ? order.tableLabel : t('table', { table: order.tableLabel })}
          </span>
          {order.isRush && next && (
            <span className="inline-flex items-center gap-0.5 rounded-full bg-[#C2532B] px-2 py-0.5 text-[10px] font-bold text-white">
              <Zap className="h-2.5 w-2.5" />
              {kitchen('rush')}
            </span>
          )}
          {isDone && (
            <span className="rounded-full bg-[#E9F3EC] px-2 py-0.5 text-[10px] font-semibold text-[#26593F]">
              {t(status === 'completed' ? 'paid' : 'served')}
            </span>
          )}
          {status === 'cancelled' && (
            <span className="rounded-full bg-[#FDECEC] px-2 py-0.5 text-[10px] font-semibold text-[#B42323]">
              {t('cancelled')}
            </span>
          )}
        </div>

        <div className="text-right">
          <p className="inline-flex items-center gap-1 tabular-nums text-[11px] font-semibold text-[#6B5E54]">
            <Clock className={`h-3 w-3 ${isUrgent ? 'text-[#C2532B]' : 'text-[#9A8E83]'}`} />
            {formatElapsed(elapsed, t)}
          </p>
          <p className="tabular-nums text-[10px] text-[#9A8E83]">{formatTime(order.createdAt)}</p>
        </div>
      </div>

      {/* Source Tag */}
      <div className="mt-2 flex flex-wrap items-center gap-1.5">
        <span
          className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-semibold ${
            isAi
              ? 'border-[#ECC8B8] bg-[#F8EAE3] text-[#9E3E1D]'
              : 'border-[#E6DDD0] bg-[#FAF7F2] text-[#5D5148]'
          }`}
        >
          {isAi ? <Sparkles className="h-2.5 w-2.5" /> : <QrCode className="h-2.5 w-2.5" />}
          {t(`source_${order.source}`)}
        </span>
        {order.lastEdit && (
          <span className="inline-flex items-center gap-1 rounded-full border border-[#F0D6A8] bg-[#FFF8EA] px-2 py-0.5 text-[10px] font-semibold text-[#84500B]">
            <Pencil className="h-2.5 w-2.5" />
            {t('editedByCounter')}
          </span>
        )}
        {isOnBill && status !== 'completed' && (
          <span className="rounded-full border border-[#ECC8B8] bg-[#FFF1E8] px-2 py-0.5 text-[10px] font-semibold text-[#9E3E1D]">
            {money('onBill')}
          </span>
        )}
      </div>

      {/* Counter Override Remark */}
      {order.counterNote && (
        <p className="mt-2 rounded-lg border border-[#F0D6A8] bg-[#FFF8EA] px-2.5 py-1.5 text-[11px] font-medium text-[#7D4B07]">
          {t('counterNote', { note: order.counterNote })}
        </p>
      )}
      {order.voidReason && (
        <p className="mt-2 rounded-lg border border-[#F2C7C7] bg-[#FDF4F4] px-2.5 py-1.5 text-[11px] font-medium text-[#B42323]">
          {t('cancelReason', { reason: order.voidReason })}
        </p>
      )}

      {/* Itemized List */}
      <ul className="mt-3 space-y-2 border-y border-dashed border-[#EBE2D5] py-3">
        {order.lines.map((item) => (
          <li key={item.id} className="text-[13px]">
            <div className="flex items-start justify-between gap-2">
              <span className="font-medium text-[#1F1916]">
                <span className="mr-1.5 inline-flex h-5 min-w-[20px] items-center justify-center rounded-md bg-[#F2ECE1] px-1 tabular-nums text-[11px] font-bold text-[#3B312A]">
                  {item.quantity}×
                </span>
                {item.name}
              </span>
              <span className="shrink-0 tabular-nums text-[12px] text-[#6B5E54]">
                {formatSen(item.lineTotalSen)}
              </span>
            </div>
            <div className="ml-7">
              <ChoiceList choices={item.choices} />
            </div>
            {item.swappedFrom && (
              <p className="ml-7 mt-0.5 text-[10px] font-medium text-[#8C5308]">
                {t('swappedFrom', { name: item.swappedFrom })}
              </p>
            )}
            {item.note && (
              <p className="ml-7 mt-1 inline-block rounded-md bg-[#FFF5E6] px-2 py-0.5 text-[11px] font-medium text-[#8C5308]">
                {t('note', { note: item.note })}
              </p>
            )}
          </li>
        ))}
      </ul>

      {/* Total Row */}
      <div className="mt-3 flex items-center justify-between text-[13px]">
        <span className="text-[#6B5E54]">
          {t('total')}
          {order.totals.taxes.length > 0 && (
            <span className="text-[11px] text-[#9A8E83]">
              {' '}
              {t('inclSst', {
                rate: order.totals.taxes.map((tax) => formatRate(tax.rateBp)).join(', '),
              })}
            </span>
          )}
        </span>
        <span className="tabular-nums text-[15px] font-bold text-[#1F1916]">
          {formatSen(order.totals.totalSen)}
        </span>
      </div>

      {/* Action Buttons */}
      {next && (
        <div className="mt-3 space-y-2">
          <div className="flex items-center gap-2">
            {can(next.needs) && (
              <button
                type="button"
                onClick={() => onAdvance(order, next.step)}
                className={`flex flex-1 items-center justify-center gap-1.5 rounded-xl px-3 py-2.5 text-[12px] font-semibold text-white transition active:scale-[0.98] ${next.color}`}
              >
                {next.step === 'serve' && <next.icon className="h-3.5 w-3.5" />}
                {t(next.label)}
                {next.step !== 'serve' && <next.icon className="h-3.5 w-3.5" />}
              </button>
            )}

            {status !== 'ready' && can('set_rush') && (
              <button
                type="button"
                aria-pressed={order.isRush}
                onClick={() => onRush(order)}
                title={kitchen(order.isRush ? 'endRush' : 'makeRush')}
                aria-label={kitchen(order.isRush ? 'endRush' : 'makeRush')}
                className={`flex h-[38px] w-[38px] shrink-0 items-center justify-center rounded-xl border transition ${
                  order.isRush
                    ? 'border-[#C2532B] bg-[#C2532B] text-white'
                    : 'border-[#DDD1C0] bg-[#FAF7F2] text-[#3B312A] hover:border-[#C2532B]/50'
                }`}
              >
                <Zap className="h-4 w-4" />
              </button>
            )}

            {onPrint && status !== 'new' && (
              <button
                type="button"
                onClick={() => onPrint(order)}
                title={printing('reprint')}
                aria-label={printing('reprint')}
                className="flex h-[38px] w-[38px] shrink-0 items-center justify-center rounded-xl border border-[#DDD1C0] bg-[#FAF7F2] text-[#3B312A] transition hover:border-[#C2532B]/50"
              >
                <Printer className="h-4 w-4" />
              </button>
            )}

            {canCancel && (
              <button
                type="button"
                onClick={() => onCancel(order)}
                title={t('cancelOrder')}
                aria-label={t('cancelOrder')}
                className="flex h-[38px] w-[38px] shrink-0 items-center justify-center rounded-xl border border-[#F0CFCB] bg-[#FDF5F4] text-[#B42323] transition hover:bg-[#FBE4E2]"
              >
                <XCircle className="h-4 w-4" />
              </button>
            )}
          </div>

          {status !== 'ready' && !isOnBill && can('edit_round') && (
            <button
              type="button"
              onClick={() => onEditOrder(order)}
              className="flex w-full items-center justify-center gap-1.5 rounded-xl border border-[#DDD1C0] bg-[#FAF7F2] px-3 py-2 text-[12px] font-semibold text-[#3B312A] transition hover:border-[#C2532B]/50 hover:text-[#C2532B]"
            >
              <Pencil className="h-3.5 w-3.5" />
              {t(status === 'new' ? 'editBefore' : 'editAfter')}
            </button>
          )}
        </div>
      )}
    </article>
  );
});
