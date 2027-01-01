import { useState, type FormEvent } from 'react';
import type { Bill } from '../../api/client';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { parseSen } from '../../shared/money';
import { DANGER, Field, INPUT, PRIMARY } from '../staff/StaffCard';
import ReasonField from './ReasonField';

const REASONS = ['reasonRegular', 'reasonLate', 'reasonFood', 'reasonStaff'] as const;

export type Discount = { percentBp?: number; amountSen?: number; reason: string };
type Props = {
  /** The one there is now, if any. */
  current: Bill['discount'];
  busy: boolean;
  /** `null` takes it off again. */
  onSave: (discount: Discount | null) => void;
  onProblem: (message: string) => void;
};

export default function DiscountForm({ current, busy, onSave, onProblem }: Props) {
  const t = useTexts(moneyTexts);
  const [isPercent, setIsPercent] = useState(current?.amountSen == null);
  const now = current?.percentBp ?? current?.amountSen;
  const [value, setValue] = useState(now == null ? '' : String(now / 100));
  const [reason, setReason] = useState(current?.reason ?? '');

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    // "7.5" percent is 750 basis points, the same step as RM 7.50 to 750 sen.
    const number = parseSen(value);
    if (!number || (isPercent && number > 10_000)) onProblem(t(isPercent ? 'badPercent' : 'badAmount'));
    else if (!reason.trim()) onProblem(t('problem_reason'));
    else onSave({ ...(isPercent ? { percentBp: number } : { amountSen: number }), reason: reason.trim() });
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <div className="grid grid-cols-2 gap-2">
        {[true, false].map((percent) => (
          <button
            key={String(percent)}
            type="button"
            aria-pressed={isPercent === percent}
            onClick={() => setIsPercent(percent)}
            className={`min-h-[44px] rounded-xl border text-[13px] font-semibold ${
              isPercent === percent ? 'border-terracotta bg-terracotta text-white' : 'border-line bg-white'
            }`}
          >
            {t(percent ? 'percent' : 'amountRm')}
          </button>
        ))}
      </div>
      <Field label={`${t('whichKind')} (${isPercent ? '%' : 'RM'})`}>
        <input
          type="text"
          inputMode="decimal"
          value={value}
          onChange={(e) => setValue(e.target.value)}
          className={`${INPUT} tabular-nums`}
        />
      </Field>
      <ReasonField value={reason} chips={REASONS} onChange={setReason} />
      <button type="submit" disabled={busy} className={`min-h-[48px] w-full ${PRIMARY}`}>
        {t('applyDiscount')}
      </button>
      {current && (
        <button type="button" disabled={busy} onClick={() => onSave(null)} className={`w-full ${DANGER}`}>
          {t('takeOffDiscount')}
        </button>
      )}
    </form>
  );
}
