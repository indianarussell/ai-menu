import { useTexts } from '../../i18n';
import { moneyTexts, type MoneyText } from '../../i18n/money';
import { Field, INPUT } from '../staff/StaffCard';

type Props = { value: string; chips: readonly MoneyText[]; onChange: (reason: string) => void };

/** Why money goes off a bill or back. One tap for the usual reasons. */
export default function ReasonField({ value, chips, onChange }: Props) {
  const t = useTexts(moneyTexts);
  return (
    <div className="space-y-2">
      <Field label={t('reason')}>
        <input
          type="text"
          maxLength={200}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          className={INPUT}
        />
      </Field>
      <div className="flex flex-wrap gap-1.5">
        {chips.map((chip) => (
          <button
            key={chip}
            type="button"
            onClick={() => onChange(t(chip))}
            className={`min-h-[36px] rounded-full border px-3 text-[12px] font-medium transition ${
              value === t(chip)
                ? 'border-terracotta bg-terracotta text-white'
                : 'border-line bg-white text-muted hover:border-terracotta/50'
            }`}
          >
            {t(chip)}
          </button>
        ))}
      </div>
    </div>
  );
}
