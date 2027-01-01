import { useState } from 'react';
import type { Bill } from '../../api/client';
import { useBills, useCurrentShift } from '../../api/money';
import { useBoard } from '../../api/staff';
import { useLanguage, useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { tableTexts } from '../../i18n/tables';
import { formatSen } from '../../shared/money';
import { INPUT, PRIMARY } from '../staff/StaffCard';
import BillDialog from './BillDialog';
import { formatTime } from './words';

type Props = { onGoToShift: () => void; onNotify: (message: string) => void };

/** Bills waiting to be paid, and those paid on one day. */
export default function BillsPanel({ onGoToShift, onNotify }: Props) {
  const t = useTexts(moneyTexts);
  const tables = useTexts(tableTexts);
  const { language } = useLanguage();
  const [day, setDay] = useState('');
  const [openId, setOpenId] = useState<string | null>(null);
  const { data: bills, isError, refetch } = useBills(day);
  const { data: current } = useCurrentShift();
  const { data: board } = useBoard();
  const unpaid = bills?.filter((bill) => bill.status === 'issued') ?? [];
  const paid = bills?.filter((bill) => bill.status === 'settled') ?? [];

  const tile = (bill: Bill) => {
    const isPaid = bill.status === 'settled';
    return (
      <button
        key={bill.id}
        type="button"
        onClick={() => setOpenId(bill.id)}
        className={`flex min-h-[104px] flex-col items-start justify-between gap-1.5 rounded-2xl border p-3.5 text-left transition hover:border-terracotta/50 ${
          isPaid ? 'border-line bg-white' : 'border-[#ECC8B8] bg-[#FFF1E8]'
        }`}
      >
        <span className="flex w-full items-center justify-between gap-2">
          <span className="truncate font-display text-lg font-semibold">
            {bill.isTakeaway ? bill.label : tables('table', { table: bill.label })}
          </span>
          <span className="shrink-0 text-[11px] font-bold text-muted">
            {t('bill', { number: bill.number })}
          </span>
        </span>
        <span className="tabular-nums text-[14px] font-bold">
          {formatSen(isPaid ? bill.totals.totalSen + bill.roundingSen : bill.dueSen)}
        </span>
        <span className="text-[11px] font-medium text-muted">
          {isPaid && bill.settledAt
            ? `${formatTime(bill.settledAt)} · ${[...new Set(bill.payments.filter((p) => p.voidReason == null).map((p) => t(p.method)))].join(', ')}`
            : bill.dueSen < bill.totals.totalSen
              ? t('partPaid', {
                  amount: formatSen(bill.totals.totalSen - bill.dueSen),
                  total: formatSen(bill.totals.totalSen),
                })
              : formatTime(bill.issuedAt)}
        </span>
      </button>
    );
  };

  return (
    <div className="space-y-5">
      {current && !current.shift && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[#F0D6A8] bg-[#FFF8EA] px-4 py-3">
          <p className="text-[13px] font-medium text-[#7D4B07]">
            <strong>{t('noShift')}.</strong> {t('noShiftHint')}
          </p>
          <button type="button" onClick={onGoToShift} className={PRIMARY}>
            {t('goToShift')}
          </button>
        </div>
      )}
      {!bills && isError && (
        <div className="rounded-3xl border border-dashed border-line bg-white px-6 py-14 text-center">
          <p className="font-display text-lg font-medium">{t('billsDown')}</p>
          <button type="button" onClick={() => void refetch()} className={`mt-4 ${PRIMARY}`}>
            {t('tryAgain')}
          </button>
        </div>
      )}
      {bills && (
        <>
          <section aria-label={t('unpaidTitle')}>
            <h2 className="mb-2 font-display text-lg font-semibold">{t('unpaidTitle')}</h2>
            {unpaid.length === 0 && <p className="text-[13px] text-muted">{t('unpaidEmpty')}</p>}
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">{unpaid.map(tile)}</div>
          </section>
          <section aria-label={t('paidTitle')}>
            <div className="mb-2 flex items-center justify-between gap-3">
              <h2 className="font-display text-lg font-semibold">{t('paidTitle')}</h2>
              <input
                type="date"
                lang={language}
                aria-label={t('day')}
                value={day || (board?.businessDate ?? '')}
                max={board?.businessDate}
                onChange={(e) => setDay(e.target.value)}
                className={`max-w-[170px] ${INPUT}`}
              />
            </div>
            {paid.length === 0 && <p className="text-[13px] text-muted">{t('paidEmpty')}</p>}
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">{paid.map(tile)}</div>
          </section>
        </>
      )}
      {openId && <BillDialog key={openId} billId={openId} onNotify={onNotify} onClose={() => setOpenId(null)} />}
    </div>
  );
}
