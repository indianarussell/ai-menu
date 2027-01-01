import { memo } from 'react';
import { BellRing, Check, Clock, Flame, Zap } from 'lucide-react';
import type { Ticket } from '../../api/client';
import type { TicketStep } from '../../api/kitchen';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { staffTexts } from '../../i18n/staff';
import { formatElapsed, minutesSince } from '../../shared/elapsed';

/** Then the time turns orange, to say that somebody has waited long enough. */
const LATE_AFTER_MINUTES = 15;

type Props = {
  ticket: Ticket;
  /** Shown when every station is on the screen. */
  station: string | null;
  nowMs: number;
  onStep: (ticket: Ticket, step: TicketStep) => void;
};

/** The counter's ticket without prices, and large enough to read from the stove. */
export default memo(function KitchenTicket({ ticket, station, nowMs, onStep }: Props) {
  const t = useTexts(kitchenTexts);
  const staff = useTexts(staffTexts);
  const { status, isRush } = ticket;
  const isCancelled = status === 'cancelled';
  const minutes = minutesSince(ticket.orderedAt, nowMs);
  const isLate = !isCancelled && minutes >= LATE_AFTER_MINUTES;

  return (
    <article
      className={`animate-slide-in flex flex-col rounded-2xl border bg-white p-4 shadow-[0_2px_10px_rgba(31,25,22,0.04)] ${
        isCancelled
          ? 'border-[#F2C7C7] bg-[#FDF4F4]'
          : isRush
            ? 'border-[#DC6B42] ring-2 ring-[#DC6B42]/25'
            : 'border-[#E8DFD2]'
      }`}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <span className="font-display text-2xl font-semibold">#{ticket.orderNumber}</span>
          <span className="rounded-full bg-espresso px-3 py-1 text-[14px] font-semibold text-white">
            {staff('table', { table: ticket.tableLabel })}
          </span>
          {isRush && !isCancelled && (
            <span className="inline-flex items-center gap-1 rounded-full bg-terracotta px-2.5 py-1 text-[13px] font-bold text-white">
              <Zap className="h-3.5 w-3.5" />
              {t('rush')}
            </span>
          )}
        </div>
        <p
          className={`inline-flex shrink-0 items-center gap-1 tabular-nums text-[14px] font-bold ${
            isLate ? 'text-terracotta' : 'text-muted'
          }`}
        >
          <Clock className="h-4 w-4" />
          {formatElapsed(minutes, staff)}
        </p>
      </div>

      <p className="mt-1.5 text-[13px] font-semibold text-muted">
        {[station, isCancelled ? staff('cancelled') : t(status === 'cooking' ? 'cooking' : 'waitingTicket')]
          .filter(Boolean)
          .join(' · ')}
      </p>

      {ticket.counterNote && (
        <p className="mt-2 rounded-lg border border-[#F0D6A8] bg-[#FFF8EA] px-3 py-2 text-[14px] font-medium text-[#7D4B07]">
          {staff('counterNote', { note: ticket.counterNote })}
        </p>
      )}
      {ticket.voidReason && (
        <p className="mt-2 rounded-lg border border-[#F2C7C7] bg-white px-3 py-2 text-[14px] font-semibold text-[#B42323]">
          {staff('cancelReason', { reason: ticket.voidReason })}
        </p>
      )}

      <ul className="my-3 flex-1 space-y-3 border-y border-dashed border-[#EBE2D5] py-3">
        {ticket.lines.map((line, index) => {
          const isOff = line.isStruck || isCancelled;
          return (
            <li key={index} className="flex items-start gap-2.5">
              <span className="inline-flex h-8 min-w-[36px] items-center justify-center rounded-lg bg-sand px-1.5 tabular-nums text-[17px] font-bold">
                {line.quantity}×
              </span>
              <div className="min-w-0">
                <p className={`text-[18px] font-semibold leading-snug ${isOff ? 'text-muted line-through' : ''}`}>
                  {line.name}
                </p>
                {line.details.length > 0 && (
                  <p className={`text-[15px] text-[#5D5148] ${isOff ? 'line-through' : ''}`}>
                    {line.details.join(' · ')}
                  </p>
                )}
                {line.note && (
                  <p className="mt-1 inline-block rounded-md bg-[#FFF5E6] px-2 py-0.5 text-[15px] font-semibold text-[#8C5308]">
                    {line.note}
                  </p>
                )}
                {line.isStruck && !isCancelled && (
                  <p className="mt-0.5 text-[13px] font-bold text-[#B42323]">{t('struck')}</p>
                )}
                {line.isChanged && !line.isStruck && !isCancelled && (
                  <p className="mt-0.5 text-[13px] font-bold text-terracotta-dark">{t('changed')}</p>
                )}
              </div>
            </li>
          );
        })}
      </ul>

      {isCancelled ? (
        <Action label={t('seen')} icon={Check} color="bg-espresso" onTap={() => onStep(ticket, 'dismiss')} />
      ) : status === 'cooking' ? (
        <Action label={t('readyTicket')} icon={BellRing} color="bg-[#2F6449]" onTap={() => onStep(ticket, 'ready')} />
      ) : (
        <Action label={t('startTicket')} icon={Flame} color="bg-terracotta" onTap={() => onStep(ticket, 'start')} />
      )}
    </article>
  );
});

type ActionProps = { label: string; icon: typeof Check; color: string; onTap: () => void };

const Action = ({ label, icon: Icon, color, onTap }: ActionProps) => (
  <button
    type="button"
    onClick={onTap}
    className={`flex min-h-[52px] w-full items-center justify-center gap-2 rounded-xl text-[16px] font-bold text-white transition active:scale-[0.98] ${color}`}
  >
    <Icon className="h-5 w-5" />
    {label}
  </button>
);
