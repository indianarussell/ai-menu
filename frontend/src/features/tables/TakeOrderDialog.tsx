import { useMemo, useState } from 'react';
import { Minus, NotebookPen, Plus } from 'lucide-react';
import type { Dish, Round, Wanted } from '../../api/client';
import { useMenu } from '../../api/queries';
import { problemText } from '../../api/staff';
import { useTableChange } from '../../api/tables';
import { useTexts } from '../../i18n';
import { tableTexts } from '../../i18n/tables';
import { describe, firstWanted, priceOf, stillOpen } from '../../shared/choices';
import { formatSen } from '../../shared/money';
import { newId } from '../../shared/newId';
import StaffChoices from '../../shared/StaffChoices';
import { INPUT, PLAIN, PRIMARY, StaffDialog } from '../staff/StaffCard';

type Line = { key: string; dish: Dish; wanted: Wanted; quantity: number; note: string };
type Props = {
  partyId: string;
  name: string;
  onNotify: (message: string) => void;
  onClose: () => void;
};

/** For a guest without a phone, or a takeaway at the counter. */
export default function TakeOrderDialog({ partyId, name, onNotify, onClose }: Props) {
  const t = useTexts(tableTexts);
  const { data: menu } = useMenu();
  const dishes = useMemo(() => menu?.dishes.filter((dish) => dish.isAvailable) ?? [], [menu]);
  // Any change makes it a different order, so it needs a new key.
  const [{ lines, sendKey }, setOrder] = useState({ lines: [] as Line[], sendKey: newId() });
  const setLines = (next: (before: Line[]) => Line[]) =>
    setOrder((order) => ({ lines: next(order.lines), sendKey: newId() }));
  const [error, setError] = useState('');
  const send = useTableChange<Round>();
  const priceSen = ({ dish, wanted }: Line) => (menu ? priceOf(dish, wanted, menu) : 0);
  const totalSen = lines.reduce((sum, line) => sum + priceSen(line) * line.quantity, 0);
  const isUnfinished = lines.some(
    ({ dish, wanted }) => menu && stillOpen(dish, wanted, menu, '').length > 0,
  );

  function handleAdd(dishId: string) {
    const dish = dishes.find((other) => other.id === dishId);
    if (!dish || !menu) return;
    const line = { key: newId(), dish, wanted: firstWanted(dish, menu), quantity: 1, note: '' };
    setLines((before) => [...before, line]);
  }

  const change = (key: string, next: Partial<Line>) =>
    setLines((before) =>
      before
        .map((line) => (line.key === key ? { ...line, ...next } : line))
        .filter((line) => line.quantity > 0),
    );

  function handleSend() {
    setError('');
    const body = {
      lines: lines.map(({ dish, wanted, quantity, note }) => ({
        ...{ dishId: dish.id, wanted, quantity, note },
      })),
    };
    send.mutate(
      { path: `/sessions/${partyId}/rounds`, body, sendKey },
      {
        onSuccess: (round) => {
          onNotify(t('sent', { number: round.orderNumber, name }));
          onClose();
        },
        onError: (problem) => setError(problemText(problem)),
      },
    );
  }

  return (
    <StaffDialog
      icon={NotebookPen}
      title={t('orderFor', { name })}
      hint={t('orderHint')}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <select
        aria-label={t('chooseDish')}
        value=""
        onChange={(e) => handleAdd(e.target.value)}
        className={INPUT}
      >
        <option value="">{t('chooseDish')}</option>
        {menu?.categories.map((category) => (
          <optgroup key={category.id} label={category.name}>
            {dishes
              .filter((dish) => dish.categoryId === category.id)
              .map((dish) => (
                <option key={dish.id} value={dish.id}>
                  {dish.name} — {formatSen(dish.priceSen)}
                </option>
              ))}
          </optgroup>
        ))}
      </select>
      <ul className="space-y-2.5">
        {lines.map(({ key, dish, wanted, quantity, note }) => (
          <li key={key} className="space-y-2 rounded-2xl border border-line bg-white p-3.5">
            <div className="flex items-center justify-between gap-2">
              <span className="min-w-0 text-[14px] font-semibold">{dish.name}</span>
              <span className="inline-flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  aria-label={t('less', { name: dish.name })}
                  onClick={() => change(key, { quantity: quantity - 1 })}
                  className="flex h-9 w-9 items-center justify-center rounded-full border border-line"
                >
                  <Minus className="h-3.5 w-3.5" />
                </button>
                <span className="min-w-[24px] text-center tabular-nums text-[13px] font-bold">
                  {quantity}
                </span>
                <button
                  type="button"
                  aria-label={t('more', { name: dish.name })}
                  onClick={() => change(key, { quantity: Math.min(50, quantity + 1) })}
                  className="flex h-9 w-9 items-center justify-center rounded-full bg-terracotta text-white"
                >
                  <Plus className="h-3.5 w-3.5" />
                </button>
              </span>
            </div>
            {menu && (
              <StaffChoices
                dish={dish}
                book={menu}
                wanted={wanted}
                choices={describe(dish, wanted, menu)}
                onChange={(next) => change(key, { wanted: next })}
              />
            )}
            <input
              type="text"
              maxLength={200}
              value={note}
              placeholder={t('note')}
              aria-label={t('note')}
              onChange={(e) => change(key, { note: e.target.value })}
              className={INPUT}
            />
          </li>
        ))}
      </ul>
      {error && (
        <p role="alert" className="text-[12px] font-medium text-[#B42323]">
          {error}
        </p>
      )}
      <button
        type="button"
        disabled={lines.length === 0 || isUnfinished || send.isPending}
        onClick={handleSend}
        className={`w-full ${PRIMARY}`}
      >
        {t('send', { total: formatSen(totalSen) })}
      </button>
      <button type="button" onClick={onClose} className={`w-full ${PLAIN}`}>
        {t('back')}
      </button>
    </StaffDialog>
  );
}
