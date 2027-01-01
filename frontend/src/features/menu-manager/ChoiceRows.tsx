import { Plus, X } from 'lucide-react';
import type { Choice } from '../../api/client';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { parseSen } from '../../shared/money';
import { newId } from '../../shared/newId';
import { INPUT, PLAIN } from '../staff/StaffCard';

/** A size or an option while it is being typed. */
export type ChoiceRow = Omit<Choice, 'priceSen' | 'nameIn'> & { price: string; ms: string; zh: string };

export const toRows = (choices: Choice[]): ChoiceRow[] =>
  choices.map(({ id, name, nameIn, priceSen, isAvailable }) => ({
    ...{ id, name, isAvailable },
    price: (priceSen / 100).toFixed(2),
    ms: nameIn?.ms ?? '',
    zh: nameIn?.zh ?? '',
  }));

export const newRow = (price = ''): ChoiceRow => ({
  ...{ id: newId(), name: '', price, ms: '', zh: '' },
  isAvailable: true,
});

/** Null when a price can't be read. */
export function fromRows(rows: ChoiceRow[]): Choice[] | null {
  const choices: Choice[] = [];
  for (const { id, name, price, ms, zh, isAvailable } of rows) {
    const priceSen = parseSen(price);
    if (priceSen === null) return null;
    choices.push({ id, name, nameIn: { ms, zh }, priceSen, isAvailable });
  }
  return choices;
}

type Props = {
  rows: ChoiceRow[];
  nameLabel: string;
  priceLabel: string;
  addLabel: string;
  onChange: (rows: ChoiceRow[]) => void;
};

export default function ChoiceRows({ rows, nameLabel, priceLabel, addLabel, onChange }: Props) {
  const t = useTexts(kitchenTexts);
  const change = (id: string, next: Partial<ChoiceRow>) =>
    onChange(rows.map((row) => (row.id === id ? { ...row, ...next } : row)));
  const input = (
    row: ChoiceRow,
    key: 'name' | 'price' | 'ms' | 'zh',
    label: string,
    more: { required?: boolean; inputMode?: 'decimal' } = {},
  ) => (
    <input
      type="text"
      maxLength={key === 'price' ? 10 : 60}
      value={row[key]}
      aria-label={label}
      placeholder={label}
      onChange={(e) => change(row.id, { [key]: e.target.value })}
      className={INPUT}
      {...more}
    />
  );

  return (
    <div className="space-y-2">
      {rows.map((row) => (
        <div key={row.id} className="space-y-2 rounded-xl border border-line bg-cream p-2.5">
          <div className="grid grid-cols-[1fr_96px_auto] items-center gap-2">
            {input(row, 'name', nameLabel, { required: true })}
            {input(row, 'price', priceLabel, { required: true, inputMode: 'decimal' })}
            <button
              type="button"
              aria-label={t('removeRow', { name: row.name || nameLabel })}
              onClick={() => onChange(rows.filter(({ id }) => id !== row.id))}
              className="flex h-9 w-9 items-center justify-center rounded-full text-muted hover:bg-[#FDECEC] hover:text-[#B42323]"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
          <div className="grid grid-cols-2 gap-2">
            {input(row, 'ms', t('nameMs'))}
            {input(row, 'zh', t('nameZh'))}
          </div>
          <label className="inline-flex cursor-pointer items-center gap-2 text-[12px] font-semibold">
            <input
              type="checkbox"
              checked={row.isAvailable}
              onChange={(e) => change(row.id, { isAvailable: e.target.checked })}
              className="h-4 w-4 accent-[#2F6449]"
            />
            {t('inStock')}
          </label>
        </div>
      ))}
      <button type="button" onClick={() => onChange([...rows, newRow()])} className={PLAIN}>
        <Plus className="h-3.5 w-3.5" />
        {addLabel}
      </button>
    </div>
  );
}
