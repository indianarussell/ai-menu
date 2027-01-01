import { useEffect, useRef, useState } from 'react';
import { AlertTriangle, BadgePercent, CheckCircle2, HandCoins, Pencil, Split as SplitIcon, X } from 'lucide-react';
import type { Bill } from '../../api/client';
import { useBill, useMoneyChange } from '../../api/money';
import { problemText } from '../../api/staff';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { tableTexts } from '../../i18n/tables';
import { ChoiceList } from '../../shared/ChoicePicker';
import { formatRate, formatSen } from '../../shared/money';
import { newId } from '../../shared/newId';
import ApprovalDialog from '../staff/ApprovalDialog';
import { useMe } from '../staff/me';
import { PLAIN, PRIMARY } from '../staff/StaffCard';
import BillTotals from './BillTotals';
import DiscountForm from './DiscountForm';
import MoneyBackForm from './MoneyBackForm';
import PayForm from './PayForm';
import SplitForm from './SplitForm';
import { formatTime, partName } from './words';

type Mode =
  | { kind: 'view' }
  | { kind: 'split' }
  | { kind: 'pay'; part: number }
  | { kind: 'discount'; lineId: string | null }
  | { kind: 'back'; paymentId: string };
const VIEW: Mode = { kind: 'view' };

type Props = { billId: string; onNotify: (message: string) => void; onClose: () => void };

/** One bill: what is on it, how it is divided, and the money. */
export default function BillDialog({ billId, onNotify, onClose }: Props) {
  const t = useTexts(moneyTexts);
  const tables = useTexts(tableTexts);
  const { can } = useMe();
  const { data: bill, error: loadError } = useBill(billId);
  const { run, isPending, waiting } = useMoneyChange<Bill | undefined>();
  const [mode, setMode] = useState<Mode>(VIEW);
  const [problem, setProblem] = useState('');
  const [changeSen, setChangeSen] = useState<number | null>(null);
  // One per payment. Trying again with the same one never records it twice.
  const sendKey = useRef('');
  const body = useRef<HTMLDivElement>(null);

  const go = (next: Mode) => {
    sendKey.current = newId();
    setProblem('');
    setMode(next);
    body.current?.scrollTo({ top: 0 });
  };
  const back = () => go(VIEW);
  const say = (message: string) => {
    setProblem(message);
    body.current?.scrollTo({ top: 0 });
  };
  const onError = (error: Error) => say(problemText(error));

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || waiting) return;
      if (mode.kind === 'view') onClose();
      else back();
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  });

  const isOpen = bill?.status === 'issued';
  const isSplit = (bill?.parts.length ?? 0) > 1;
  const isUntouched = isOpen && bill.payments.every((payment) => payment.voidReason != null || isUndone(bill, payment.id));
  const paying = mode.kind === 'pay' ? mode.part : 0;
  const backFor = mode.kind === 'back' ? bill?.payments.find(({ id }) => id === mode.paymentId) : undefined;
  const discounted =
    mode.kind === 'discount' ? bill?.lines.find(({ id }) => id === mode.lineId) : undefined;

  function handlePay(payment: { part: number }) {
    if (!bill) return;
    run(
      {
        path: `/bills/${bill.id}/payments`,
        body: { ...payment, version: bill.version },
        sendKey: sendKey.current,
      },
      {
        onSuccess: (paid) => {
          const last = paid?.payments.at(-1);
          back();
          setChangeSen(last?.changeSen ?? 0);
          onNotify(t('recorded', { amount: formatSen(last?.amountSen ?? 0) }));
        },
        onError,
      },
    );
  }

  function handleReopen() {
    if (!bill || !window.confirm(t('confirmChangeOrders'))) return;
    run(
      { path: `/bills/${bill.id}/reopen`, body: { version: bill.version } },
      {
        onSuccess: () => {
          onNotify(t('ordersOpen'));
          onClose();
        },
        onError,
      },
    );
  }

  const title = {
    view: bill ? t('bill', { number: bill.number }) : '',
    pay: t('takePayment'),
    split: t('splitBill'),
    discount: discounted ? t('discountFor', { name: discounted.name }) : t('discountBill'),
    back: backFor
      ? t(isOpen ? 'takeBackTitle' : 'refundTitle', { amount: formatSen(backFor.amountSen) })
      : '',
  }[mode.kind];
  const hint = {
    view: bill?.settledAt
      ? t('settledAt', { time: formatTime(bill.settledAt) })
      : t(isUntouched ? 'billHint' : 'lockedHint'),
    pay: bill ? t('bill', { number: bill.number }) : '',
    split: t('splitHint'),
    discount: t('discountHint'),
    back: bill ? t('bill', { number: bill.number }) : '',
  }[mode.kind];

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#1F1916]/50 p-3 backdrop-blur-[2px] sm:p-5">
      <button
        type="button"
        aria-label={t('close')}
        tabIndex={-1}
        onClick={onClose}
        className="absolute inset-0 cursor-default"
      />
      <section
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="animate-slide-up relative z-10 flex max-h-[90vh] w-full max-w-xl flex-col overflow-hidden rounded-3xl bg-cream shadow-2xl"
      >
        <div className="flex items-start justify-between gap-3 border-b border-line bg-white px-5 py-4">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="font-display text-xl font-semibold">{title}</h2>
              {bill && (
                <span className="rounded-full bg-espresso px-2.5 py-0.5 text-[11px] font-semibold text-white">
                  {bill.isTakeaway ? bill.label : tables('table', { table: bill.label })}
                </span>
              )}
              {bill?.status === 'settled' && (
                <span className="rounded-full bg-[#E9F3EC] px-2.5 py-0.5 text-[11px] font-semibold text-[#26593F]">
                  {t('paid')}
                </span>
              )}
            </div>
            <p className="mt-0.5 text-[12px] text-muted">{hint}</p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('close')}
            className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-sand hover:bg-line"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div ref={body} className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {(problem || (loadError && !bill)) && (
            <p
              role="alert"
              className="flex items-center gap-2 rounded-xl border border-[#F2C7C7] bg-[#FDF4F4] px-3.5 py-2.5 text-[12px] font-medium text-[#B42323]"
            >
              <AlertTriangle className="h-4 w-4 shrink-0" />
              {problem || problemText(loadError)}
            </p>
          )}
          {changeSen !== null && mode.kind === 'view' && (changeSen > 0 || bill?.status === 'settled') && (
            <div role="status" className="rounded-2xl bg-[#E9F3EC] px-4 py-3.5 text-center text-[#26593F]">
              {bill?.status === 'settled' && (
                <p className="inline-flex items-center gap-1.5 text-[13px] font-semibold">
                  <CheckCircle2 className="h-4 w-4" />
                  {t('settledDone', { number: bill.number })}
                </p>
              )}
              {changeSen > 0 && (
                <p className="tabular-nums font-display text-2xl font-semibold">
                  {t('giveChange', { amount: formatSen(changeSen) })}
                </p>
              )}
            </div>
          )}

          {bill && mode.kind === 'view' && (
            <>
              {isSplit && (
                <ul className="space-y-2">
                  {bill.parts.map((part, index) => (
                    <li
                      key={index}
                      className="flex items-center justify-between gap-3 rounded-2xl border border-line bg-white p-3.5"
                    >
                      <span className="min-w-0">
                        <span className="block truncate text-[14px] font-semibold">
                          {partName(bill, index, t)}
                        </span>
                        <span className="tabular-nums text-[12px] text-muted">
                          {formatSen(part.amountSen)}
                          {part.dueSen > 0 && part.dueSen < part.amountSen &&
                            ` · ${t('toPay')} ${formatSen(part.dueSen)}`}
                        </span>
                      </span>
                      {isOpen && part.dueSen > 0 && can('take_payment') ? (
                        <button type="button" onClick={() => go({ kind: 'pay', part: index })} className={PRIMARY}>
                          {t('takePayment')}
                        </button>
                      ) : (
                        <span className="text-[12px] font-semibold text-[#26593F]">{t('paid')}</span>
                      )}
                    </li>
                  ))}
                </ul>
              )}

              <ul className="divide-y divide-line rounded-2xl border border-line bg-white px-3.5">
                {bill.lines.map((line) => (
                  <li key={line.id} className="py-3 text-[13px]">
                    <div className="flex items-start justify-between gap-3">
                      <span className="min-w-0 font-medium">
                        {line.quantity}× {line.name}
                        <span className="block text-[11px] font-normal text-muted">
                          {t('order', { number: line.orderNumber })}
                        </span>
                        <ChoiceList choices={line.choices} />
                      </span>
                      <span className="shrink-0 tabular-nums">{formatSen(line.grossSen)}</span>
                    </div>
                    {line.discount && (
                      <p className="mt-1 flex justify-between gap-3 text-[12px] text-[#26593F]">
                        <span>
                          {t('discount')}
                          {line.discount.percentBp != null && ` ${formatRate(line.discount.percentBp)}`}
                          {' · '}
                          {line.discount.reason}
                        </span>
                        <span className="tabular-nums">{formatSen(-line.discountSen)}</span>
                      </p>
                    )}
                    {isUntouched && can('give_money_back') && (
                      <button
                        type="button"
                        onClick={() => go({ kind: 'discount', lineId: line.id })}
                        className="mt-1 min-h-[28px] text-[11px] font-semibold text-terracotta-dark hover:underline"
                      >
                        {t(line.discount ? 'changeDiscount' : 'giveDiscount')}
                      </button>
                    )}
                  </li>
                ))}
              </ul>

              {bill.discount && (
                <p className="rounded-xl bg-[#E9F3EC] px-3.5 py-2.5 text-[12px] font-medium text-[#26593F]">
                  {t('discountBill')}
                  {bill.discount.percentBp != null && `: ${formatRate(bill.discount.percentBp)}`}
                  {bill.discount.amountSen != null && `: ${formatSen(bill.discount.amountSen)}`}
                  {` · ${bill.discount.reason}`}
                </p>
              )}

              {bill.payments.length > 0 && (
                <div>
                  <h3 className="mb-2 font-sans text-[12px] font-semibold">{t('payments')}</h3>
                  <ul className="divide-y divide-line rounded-2xl border border-line bg-white px-3.5">
                    {bill.payments.map((payment) => {
                      const undo = bill.refunds.find((r) => r.isUndo && r.paymentId === payment.id);
                      const gone = payment.voidReason ?? undo?.reason;
                      const canGoBack = isOpen ? gone == null : payment.refundableSen > 0;
                      return (
                        <li key={payment.id} className="flex items-center justify-between gap-3 py-2.5 text-[13px]">
                          <span className="min-w-0">
                            <span className={`font-semibold ${gone == null ? '' : 'text-muted line-through'}`}>
                              {t(payment.method)} {formatSen(payment.amountSen)}
                            </span>
                            <span className="block break-words text-[11px] text-muted">
                              {[
                                formatTime(payment.createdAt),
                                ...(isSplit ? [partName(bill, payment.part, t)] : []),
                                ...(payment.reference ? [payment.reference] : []),
                                ...(payment.changeSen > 0 ? [`${t('change')} ${formatSen(payment.changeSen)}`] : []),
                              ].join(' · ')}
                            </span>
                            {gone != null && (
                              <span className="block text-[11px] text-[#B42323]">{t('takenBack', { reason: gone })}</span>
                            )}
                          </span>
                          {canGoBack && can('give_money_back') && (
                            <button
                              type="button"
                              onClick={() => go({ kind: 'back', paymentId: payment.id })}
                              className="min-h-[36px] shrink-0 rounded-lg border border-line bg-cream px-3 text-[12px] font-semibold hover:bg-sand"
                            >
                              {t(isOpen ? 'takeBack' : 'refund')}
                            </button>
                          )}
                        </li>
                      );
                    })}
                    {bill.refunds
                      .filter((refund) => !refund.isUndo)
                      .map((refund) => (
                        <li key={refund.id} className="py-2.5 text-[13px] text-[#B42323]">
                          <span className="font-semibold">
                            {t(refund.method)} {formatSen(-refund.amountSen)}
                          </span>
                          <span className="block text-[11px]">
                            {formatTime(refund.createdAt)} · {t('wentBack', { reason: refund.reason })}
                          </span>
                        </li>
                      ))}
                  </ul>
                </div>
              )}
            </>
          )}

          {bill && mode.kind === 'pay' && (
            <PayForm key={paying} bill={bill} part={paying} busy={isPending} onPay={handlePay} onProblem={say} />
          )}
          {bill && mode.kind === 'split' && (
            <SplitForm
              bill={bill}
              busy={isPending}
              onSplit={(split) =>
                run(
                  { path: `/bills/${bill.id}/splits`, method: 'PUT', body: { ...split, version: bill.version } },
                  { onSuccess: back, onError },
                )
              }
              onProblem={say}
            />
          )}
          {bill && mode.kind === 'discount' && (
            <DiscountForm
              current={discounted ? discounted.discount : bill.discount}
              busy={isPending}
              onSave={(discount) =>
                run(
                  {
                    path: `/bills/${bill.id}/discount`,
                    method: 'PUT',
                    body: { ...discount, lineId: mode.lineId, version: bill.version },
                    approval: { action: 'discount', targetId: bill.id },
                  },
                  { onSuccess: back, onError },
                )
              }
              onProblem={say}
            />
          )}
          {bill && backFor && (
            <MoneyBackForm
              key={backFor.id}
              payment={backFor}
              isRefund={!isOpen}
              busy={isPending}
              onSubmit={({ amountSen, reason }) =>
                run(
                  {
                    path: `/payments/${backFor.id}/${isOpen ? 'void' : 'refunds'}`,
                    body: isOpen ? { reason } : { amountSen, reason },
                    sendKey: sendKey.current,
                    approval: { action: 'refund', targetId: backFor.id },
                  },
                  {
                    onSuccess: () => {
                      back();
                      setChangeSen(null);
                      onNotify(t('refunded', { amount: formatSen(amountSen) }));
                    },
                    onError,
                  },
                )
              }
              onProblem={say}
            />
          )}
        </div>

        <div className="border-t border-line bg-white px-5 py-4">
          {mode.kind !== 'view' ? (
            <button type="button" onClick={back} className={`w-full ${PLAIN}`}>
              {t('back')}
            </button>
          ) : (
            bill && (
              <>
                <BillTotals bill={bill} />
                {isOpen && bill.dueSen < bill.totals.totalSen && (
                  <div className="mt-1.5 flex justify-between text-[13px] font-semibold text-[#9E3E1D]">
                    <span>{t('toPay')}</span>
                    <span className="tabular-nums">{formatSen(bill.dueSen)}</span>
                  </div>
                )}
                <div className="mt-3 flex flex-wrap justify-end gap-2">
                  {isUntouched && can('issue_bill') && (
                    <>
                      <button type="button" disabled={isPending} onClick={handleReopen} className={PLAIN}>
                        <Pencil className="h-4 w-4" />
                        {t('changeOrders')}
                      </button>
                      {can('give_money_back') && (
                        <button type="button" onClick={() => go({ kind: 'discount', lineId: null })} className={PLAIN}>
                          <BadgePercent className="h-4 w-4" />
                          {t('discount')}
                        </button>
                      )}
                      <button type="button" onClick={() => go({ kind: 'split' })} className={PLAIN}>
                        <SplitIcon className="h-4 w-4" />
                        {t('splitBill')}
                      </button>
                    </>
                  )}
                  {isOpen && !isSplit && can('take_payment') ? (
                    <button type="button" onClick={() => go({ kind: 'pay', part: 0 })} className={PRIMARY}>
                      <HandCoins className="h-4 w-4" />
                      {t('takePayment')}
                    </button>
                  ) : (
                    !isOpen && (
                      <button type="button" onClick={onClose} className={PRIMARY}>
                        {t('done')}
                      </button>
                    )
                  )}
                </div>
              </>
            )
          )}
        </div>
      </section>
      {waiting && <ApprovalDialog waiting={waiting} />}
    </div>
  );
}

/** Given back in a later shift, before the bill was settled. */
const isUndone = (bill: Bill, paymentId: string) =>
  bill.refunds.some((refund) => refund.isUndo && refund.paymentId === paymentId);
