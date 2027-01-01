import { useState, type FormEvent } from 'react';
import { AlertTriangle, Banknote, CreditCard, QrCode, Wallet } from 'lucide-react';
import type { Bill, PayMethod } from '../../api/client';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { formatSen, parseSen } from '../../shared/money';
import { Field, INPUT, PRIMARY } from '../staff/StaffCard';
import { partName } from './words';

const METHODS = [
  { method: 'cash', icon: Banknote },
  { method: 'card', icon: CreditCard },
  { method: 'duitnow_qr', icon: QrCode },
  { method: 'e_wallet', icon: Wallet },
] as const satisfies { method: PayMethod; icon: typeof Banknote }[];
/** Ringgit notes and the sums people usually hand over. */
const NOTES = [1000, 2000, 5000, 10_000];

export type Payment = {
  part: number;
  method: PayMethod;
  amountSen: number | null;
  tenderedSen: number | null;
  reference: string;
};
type Props = {
  bill: Bill;
  part: number;
  busy: boolean;
  onPay: (payment: Payment) => void;
  onProblem: (message: string) => void;
};

/** Records money that the cashier already holds or has seen arrive. */
export default function PayForm({ bill, part, busy, onPay, onProblem }: Props) {
  const t = useTexts(moneyTexts);
  const [method, setMethod] = useState<PayMethod>('cash');
  const [received, setReceived] = useState('');
  const [reference, setReference] = useState('');
  const [isLess, setIsLess] = useState(false);
  const [less, setLess] = useState('');

  const { dueSen, roundedDueSen } = bill.parts[part]!;
  const lastSen = bill.roundedMethods.includes(method) ? roundedDueSen : dueSen;
  const amountSen = isLess ? (parseSen(less) ?? 0) : lastSen;
  const receivedSen = received.trim() ? parseSen(received) : amountSen;
  const changeSen = (receivedSen ?? 0) - amountSen;
  const needsReference = method === 'duitnow_qr' || method === 'e_wallet';

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if ((isLess && !parseSen(less)) || receivedSen === null) {
      onProblem(t('badAmount'));
      return;
    }
    onPay({
      part,
      method,
      // The server works out the last payment, its rounding included.
      amountSen: isLess ? amountSen : null,
      tenderedSen: method === 'cash' ? receivedSen : null,
      reference: method === 'cash' ? '' : reference.trim(),
    });
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <div className="rounded-2xl border border-line bg-white p-4 text-center">
        <p className="text-[12px] font-medium text-muted">
          {bill.parts.length > 1 ? t('payFor', { name: partName(bill, part, t) }) : t('due')}
        </p>
        <p className="mt-1 tabular-nums font-display text-3xl font-semibold">{formatSen(lastSen)}</p>
        {lastSen !== dueSen && (
          <p className="mt-0.5 tabular-nums text-[12px] text-muted">
            {formatSen(dueSen)} · {t('rounding')} {formatSen(lastSen - dueSen)}
          </p>
        )}
      </div>

      <div>
        <p className="mb-2 text-[12px] font-semibold">{t('method')}</p>
        <div className="grid grid-cols-2 gap-2">
          {METHODS.map(({ method: other, icon: Icon }) => (
            <button
              key={other}
              type="button"
              aria-pressed={method === other}
              onClick={() => setMethod(other)}
              className={`flex min-h-[48px] items-center justify-center gap-2 rounded-xl border px-3 text-[13px] font-semibold transition ${
                method === other
                  ? 'border-terracotta bg-terracotta text-white'
                  : 'border-line bg-white hover:border-terracotta/50'
              }`}
            >
              <Icon className="h-4 w-4" />
              {t(other)}
            </button>
          ))}
        </div>
      </div>

      {method === 'cash' ? (
        <div className="space-y-2">
          <Field label={t('received')}>
            <input
              type="text"
              inputMode="decimal"
              value={received}
              placeholder={formatSen(amountSen).replace('RM ', '')}
              onChange={(e) => setReceived(e.target.value)}
              className={`${INPUT} tabular-nums text-[15px]`}
            />
          </Field>
          <div className="flex flex-wrap gap-1.5">
            {[null, ...NOTES.filter((note) => note > amountSen)].map((note) => (
              <button
                key={note ?? 0}
                type="button"
                onClick={() => setReceived(note === null ? '' : (note / 100).toFixed(2))}
                className="min-h-[36px] rounded-full border border-line bg-white px-3.5 text-[12px] font-semibold hover:border-terracotta/50"
              >
                {note === null ? t('exact') : `RM ${note / 100}`}
              </button>
            ))}
          </div>
          <p className="flex items-baseline justify-between rounded-xl bg-[#E9F3EC] px-4 py-3 text-[#26593F]">
            <span className="text-[13px] font-semibold">{t('change')}</span>
            <span className="tabular-nums font-display text-2xl font-semibold">
              {formatSen(Math.max(0, changeSen))}
            </span>
          </p>
        </div>
      ) : (
        <div className="space-y-3">
          <p className="flex items-start gap-2 rounded-xl border border-[#F0D6A8] bg-[#FFF8EA] px-3.5 py-2.5 text-[12px] font-medium text-[#7D4B07]">
            <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
            {t('notProof')}
          </p>
          <Field label={`${t('reference')}${needsReference ? '' : ` ${t('optional')}`}`}>
            <input
              type="text"
              maxLength={80}
              required={needsReference}
              value={reference}
              onChange={(e) => setReference(e.target.value)}
              className={INPUT}
            />
          </Field>
        </div>
      )}

      {dueSen > 0 && (
        <label className="flex cursor-pointer items-center gap-2.5 text-[13px] font-medium">
          <input
            type="checkbox"
            checked={isLess}
            onChange={(e) => setIsLess(e.target.checked)}
            className="h-4 w-4 accent-[#C2532B]"
          />
          {t('payLess')}
        </label>
      )}
      {isLess && (
        <Field label={t('payAmount')}>
          <input
            type="text"
            inputMode="decimal"
            value={less}
            onChange={(e) => setLess(e.target.value)}
            className={`${INPUT} tabular-nums`}
          />
        </Field>
      )}
      <button
        type="submit"
        disabled={busy || (method === 'cash' && changeSen < 0) || (isLess && amountSen === 0)}
        className={`min-h-[48px] w-full ${PRIMARY}`}
      >
        {t('record', { amount: formatSen(amountSen) })}
      </button>
    </form>
  );
}
