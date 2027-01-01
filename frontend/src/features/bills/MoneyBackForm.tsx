import { useState, type FormEvent } from 'react';
import type { Payment } from '../../api/client';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { formatSen, parseSen } from '../../shared/money';
import { Field, INPUT, PRIMARY } from '../staff/StaffCard';
import ReasonField from './ReasonField';

const TAKE_BACK = ['reasonMethod', 'reasonAmount', 'reasonMind'] as const;
const REFUND = ['reasonFood', 'reasonAmount', 'reasonMind'] as const;

type Props = {
  payment: Payment;
  /** The bill is settled, so this is money back after a sale. */
  isRefund: boolean;
  busy: boolean;
  onSubmit: (back: { amountSen: number; reason: string }) => void;
  onProblem: (message: string) => void;
};

/** Takes a whole payment back, or refunds some of it after the bill was paid. */
export default function MoneyBackForm({ payment, isRefund, busy, onSubmit, onProblem }: Props) {
  const t = useTexts(moneyTexts);
  const [amount, setAmount] = useState((payment.refundableSen / 100).toFixed(2));
  const [reason, setReason] = useState('');

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const amountSen = isRefund ? parseSen(amount) : payment.amountSen;
    if (!amountSen && isRefund) onProblem(t('badAmount'));
    else if (!reason.trim()) onProblem(t('problem_reason'));
    else onSubmit({ amountSen: amountSen ?? 0, reason: reason.trim() });
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <p className="text-[13px] text-muted">
        {isRefund
          ? t('refundHint', { amount: formatSen(payment.refundableSen), method: t(payment.method) })
          : t('takeBackHint')}
      </p>
      {isRefund && (
        <Field label={t('refundAmount')}>
          <input
            type="text"
            inputMode="decimal"
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            className={`${INPUT} tabular-nums`}
          />
        </Field>
      )}
      <ReasonField value={reason} chips={isRefund ? REFUND : TAKE_BACK} onChange={setReason} />
      <button type="submit" disabled={busy} className={`min-h-[48px] w-full ${PRIMARY}`}>
        {t(isRefund ? 'refund' : 'takeBack')}
      </button>
    </form>
  );
}
