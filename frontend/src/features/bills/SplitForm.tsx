import { useState } from 'react';
import { Minus, Plus } from 'lucide-react';
import type { Bill, SplitKind } from '../../api/client';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { PRIMARY } from '../staff/StaffCard';

const KINDS: SplitKind[] = ['whole', 'equally', 'by_guest', 'by_item'];
const MAX_PEOPLE = 20;

export type Split = {
  split: SplitKind;
  people: number;
  parts: { lineId: string; quantity: number }[][];
};
type Props = {
  bill: Bill;
  busy: boolean;
  onSplit: (split: Split) => void;
  onProblem: (message: string) => void;
};

export default function SplitForm({ bill, busy, onSplit, onProblem }: Props) {
  const t = useTexts(moneyTexts);
  const [kind, setKind] = useState<SplitKind>(bill.split);
  const [people, setPeople] = useState(Math.max(2, bill.parts.length));
  const [active, setActive] = useState(0);
  /** For each person: how many of each line. */
  const [given, setGiven] = useState<Record<string, number>[]>(() =>
    bill.split === 'by_item'
      ? bill.parts.map(({ picks }) =>
          Object.fromEntries(picks.map(({ lineId, quantity }) => [lineId, quantity])),
        )
      : [],
  );
  const person = Math.min(active, people - 1);
  const left = (lineId: string, quantity: number) =>
    quantity - given.slice(0, people).reduce((sum, own) => sum + (own[lineId] ?? 0), 0);

  function give(lineId: string, by: number) {
    setGiven((before) =>
      Array.from({ length: people }, (_, index) => {
        const own = before[index] ?? {};
        return index === person ? { ...own, [lineId]: (own[lineId] ?? 0) + by } : own;
      }),
    );
  }

  function handleSplit() {
    const isAllGiven = bill.lines.every((line) => left(line.id, line.quantity) === 0);
    if (kind === 'by_item' && !isAllGiven) {
      onProblem(t('giveAll'));
      return;
    }
    const parts = given
      .slice(0, people)
      .map((own) =>
        Object.entries(own)
          .filter(([, quantity]) => quantity > 0)
          .map(([lineId, quantity]) => ({ lineId, quantity })),
      )
      .filter((part) => part.length > 0);
    onSplit({ split: kind, people, parts: kind === 'by_item' ? parts : [] });
  }

  return (
    <div className="space-y-4">
      <div className="space-y-2">
        {KINDS.map((other) => (
          <label
            key={other}
            className={`flex min-h-[48px] cursor-pointer items-center gap-2.5 rounded-xl border bg-white px-3.5 text-[13px] font-semibold ${
              kind === other ? 'border-terracotta' : 'border-line'
            }`}
          >
            <input
              type="radio"
              name="split"
              checked={kind === other}
              onChange={() => setKind(other)}
              className="h-4 w-4 shrink-0 accent-[#C2532B]"
            />
            {t(`split_${other}`)}
          </label>
        ))}
      </div>

      {(kind === 'equally' || kind === 'by_item') && (
        <div className="flex items-center justify-between gap-3">
          <span className="text-[13px] font-semibold">{t('people')}</span>
          <span className="inline-flex items-center gap-1 rounded-full border border-line bg-white p-0.5">
            <button
              type="button"
              aria-label={t('fewer')}
              disabled={people <= 2}
              onClick={() => setPeople(people - 1)}
              className="flex h-10 w-10 items-center justify-center rounded-full hover:bg-sand disabled:opacity-40"
            >
              <Minus className="h-4 w-4" />
            </button>
            <span className="min-w-[32px] text-center tabular-nums text-[15px] font-bold">{people}</span>
            <button
              type="button"
              aria-label={t('morePeople')}
              disabled={people >= MAX_PEOPLE}
              onClick={() => setPeople(people + 1)}
              className="flex h-10 w-10 items-center justify-center rounded-full bg-terracotta text-white disabled:opacity-40"
            >
              <Plus className="h-4 w-4" />
            </button>
          </span>
        </div>
      )}

      {kind === 'by_item' && (
        <>
          <div className="flex flex-wrap gap-1.5">
            {Array.from({ length: people }, (_, index) => (
              <button
                key={index}
                type="button"
                aria-pressed={index === person}
                onClick={() => setActive(index)}
                className={`min-h-[40px] rounded-full px-3.5 text-[12px] font-semibold ${
                  index === person ? 'bg-espresso text-white' : 'border border-line bg-white text-muted'
                }`}
              >
                {t('person', { number: index + 1 })}
              </button>
            ))}
          </div>
          <p className="text-[12px] text-muted">
            {t('chooseFor', { name: t('person', { number: person + 1 }) })}
          </p>
          <ul className="divide-y divide-line rounded-2xl border border-line bg-white px-3.5">
            {bill.lines.map((line) => {
              const own = given[person]?.[line.id] ?? 0;
              const rest = left(line.id, line.quantity);
              return (
                <li key={line.id} className="flex items-center justify-between gap-2 py-2.5 text-[13px]">
                  <span className="min-w-0">
                    <span className="block truncate font-medium">{line.name}</span>
                    <span className={`text-[11px] ${rest > 0 ? 'font-semibold text-[#9E3E1D]' : 'text-muted'}`}>
                      {t('leftToGive', { count: rest })}
                    </span>
                  </span>
                  <span className="inline-flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      aria-label={t('less', { name: line.name })}
                      disabled={own === 0}
                      onClick={() => give(line.id, -1)}
                      className="flex h-10 w-10 items-center justify-center rounded-full border border-line disabled:opacity-40"
                    >
                      <Minus className="h-3.5 w-3.5" />
                    </button>
                    <span className="min-w-[20px] text-center tabular-nums font-bold">{own}</span>
                    <button
                      type="button"
                      aria-label={t('more', { name: line.name })}
                      disabled={rest === 0}
                      onClick={() => give(line.id, 1)}
                      className="flex h-10 w-10 items-center justify-center rounded-full bg-terracotta text-white disabled:opacity-40"
                    >
                      <Plus className="h-3.5 w-3.5" />
                    </button>
                  </span>
                </li>
              );
            })}
          </ul>
        </>
      )}
      <button type="button" disabled={busy} onClick={handleSplit} className={`min-h-[48px] w-full ${PRIMARY}`}>
        {t('applySplit')}
      </button>
    </div>
  );
}
