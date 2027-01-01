import { ReceiptText, X } from 'lucide-react';
import { useQuery } from '@tanstack/react-query';
import { request, type DinerBill, type GuestBill, type Totals } from '../../api/client';
import { useTexts } from '../../i18n';
import { billTexts } from '../../i18n/bill';
import { ChoiceList } from '../../shared/ChoicePicker';
import { formatRate, formatSen } from '../../shared/money';

type Props = {
  /** What to call the table, in the diner's language. */
  tableText: string;
  onAsk: () => void;
  onClose: () => void;
};

/** What the table owes, without waving for a waiter. */
export default function BillSheet({ tableText, onAsk, onClose }: Props) {
  const t = useTexts(billTexts);
  const { data, isError } = useQuery({
    queryKey: ['bill'],
    queryFn: () => request<GuestBill>('/guest/bill'),
    // Opening it is a question, so the answer should be new.
    staleTime: 0,
  });
  const isEmpty = data && data.bills.length === 0 && !data.estimate;
  const canAsk = data && !data.bills.some((bill) => bill.status === 'issued') && data.estimate;

  return (
    <div className="fixed inset-0 z-50 flex items-end justify-center bg-[#1F1916]/45 backdrop-blur-[2px] sm:items-center sm:p-4">
      <button type="button" aria-label={t('close')} tabIndex={-1} onClick={onClose} className="absolute inset-0 cursor-default" />
      <section
        role="dialog"
        aria-modal="true"
        aria-label={t('title')}
        className="animate-slide-up relative z-10 flex max-h-[86vh] w-full max-w-lg flex-col overflow-hidden rounded-t-3xl bg-cream shadow-2xl sm:rounded-3xl"
      >
        <div className="border-b border-line bg-white px-5 pb-4 pt-3">
          <div className="mx-auto mb-3 h-1 w-10 rounded-full bg-[#E1D7C8] sm:hidden" />
          <div className="flex items-start justify-between gap-3">
            <div>
              <h2 className="font-display text-xl font-semibold">{t('title')}</h2>
              <span className="mt-1 inline-flex rounded-full bg-sand px-2.5 py-0.5 text-[12px] font-semibold">
                {tableText}
              </span>
            </div>
            <button
              type="button"
              onClick={onClose}
              aria-label={t('close')}
              className="flex h-10 w-10 items-center justify-center rounded-full bg-sand hover:bg-line"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>
        <div className="pb-safe flex-1 space-y-4 overflow-y-auto px-5 pt-4">
          {isError && !data && <p className="py-10 text-center text-[14px]">{t('down')}</p>}
          {isEmpty && (
            <div className="flex flex-col items-center py-12 text-center">
              <span className="mb-3 flex h-14 w-14 items-center justify-center rounded-full bg-sand text-muted">
                <ReceiptText className="h-6 w-6" />
              </span>
              <p className="font-display text-lg font-medium">{t('nothing')}</p>
            </div>
          )}
          {data?.bills.map((bill) => <OneBill key={bill.number} bill={bill} />)}
          {data?.estimate && (
            <section className="rounded-2xl border border-line bg-white p-4">
              <p className="flex items-baseline justify-between gap-2">
                <span className="font-display text-[16px] font-semibold">
                  {t(data.bills.length > 0 ? 'moreOrders' : 'estimate')}
                </span>
                {data.bills.length > 0 && <span className="text-[12px] font-semibold text-muted">{t('estimate')}</span>}
              </p>
              <Sums totals={data.estimate} />
              <p className="mt-2 text-[12px] text-muted">{t('estimateHint')}</p>
            </section>
          )}
          {canAsk && (
            <button
              type="button"
              onClick={onAsk}
              className="min-h-[52px] w-full rounded-2xl bg-terracotta text-[14px] font-bold text-white hover:bg-terracotta-dark"
            >
              {t('ask')}
            </button>
          )}
        </div>
      </section>
    </div>
  );
}

function Sums({ totals, bill }: { totals: Totals; bill?: DinerBill }) {
  const t = useTexts(billTexts);
  const roundingSen = bill?.roundingSen ?? 0;
  const row = (label: string, sen: number) => (
    <div key={label} className="flex justify-between gap-3 text-muted">
      <span>{label}</span>
      <span className="tabular-nums">{formatSen(sen)}</span>
    </div>
  );
  return (
    <div className="mt-3 space-y-1.5 text-[13px]">
      {row(t('subtotal'), bill?.grossSen ?? totals.netSen)}
      {!!bill?.discountSen && row(t('discount'), -bill.discountSen)}
      {totals.serviceChargeSen > 0 && row(t('serviceCharge'), totals.serviceChargeSen)}
      {totals.taxes.map((tax) =>
        row(t(bill?.pricesIncludeTax ? 'includesSst' : 'sst', { rate: formatRate(tax.rateBp) }), tax.amountSen),
      )}
      {roundingSen !== 0 && row(t('rounding'), roundingSen)}
      <div className="flex justify-between gap-3 pt-1 text-[16px] font-bold">
        <span>{t('total')}</span>
        <span className="tabular-nums">{formatSen(totals.totalSen + roundingSen)}</span>
      </div>
    </div>
  );
}

function OneBill({ bill }: { bill: DinerBill }) {
  const t = useTexts(billTexts);
  const isPaid = bill.status === 'settled';
  const isPartPaid = !isPaid && bill.dueSen < bill.totals.totalSen;
  const nameOf = (part: DinerBill['parts'][number], index: number) =>
    part.name ||
    (part.guestNumber
      ? t('guest', { number: part.guestNumber })
      : bill.split === 'by_guest'
        ? t('shared')
        : t('person', { number: index + 1 }));
  return (
    <section className="rounded-2xl border border-line bg-white p-4">
      <p className="flex items-baseline justify-between gap-2">
        <span className="font-display text-[16px] font-semibold">{t('number', { number: bill.number })}</span>
        <span className={`text-[12px] font-semibold ${isPaid ? 'text-[#26593F]' : 'text-[#9E3E1D]'}`}>
          {t(isPaid ? 'paid' : 'issued')}
        </span>
      </p>
      {!isPaid && (
        <ul className="mt-3 space-y-2 border-b border-dashed border-line pb-3 text-[13px]">
          {bill.lines.map((line) => (
            <li key={line.id} className="flex items-start justify-between gap-3">
              <span>
                {line.quantity}× {line.name}
                <ChoiceList choices={line.choices} />
              </span>
              <span className="shrink-0 tabular-nums text-muted">{formatSen(line.grossSen)}</span>
            </li>
          ))}
        </ul>
      )}
      <Sums totals={bill.totals} bill={bill} />
      {isPartPaid && (
        <p className="mt-1.5 flex justify-between text-[13px] font-semibold text-[#9E3E1D]">
          <span>{t('toPay')}</span>
          <span className="tabular-nums">{formatSen(bill.dueSen)}</span>
        </p>
      )}
      {!isPaid && bill.parts.length > 1 && (
        <div className="mt-3 border-t border-dashed border-line pt-3">
          <p className="mb-1.5 text-[12px] font-semibold">{t('parts')}</p>
          <ul className="space-y-1.5 text-[13px]">
            {bill.parts.map((part, index) => (
              <li key={index} className="flex justify-between gap-3">
                <span>{nameOf(part, index)}</span>
                <span className={`tabular-nums ${part.dueSen === 0 ? 'text-muted line-through' : 'font-semibold'}`}>
                  {formatSen(part.amountSen)}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {!isPaid && <p className="mt-3 text-[12px] text-muted">{t('payHint')}</p>}
    </section>
  );
}
