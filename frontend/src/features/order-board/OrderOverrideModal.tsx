import { useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeftRight,
  CheckCircle2,
  Minus,
  Plus,
  Trash2,
  X,
} from 'lucide-react';
import { ApiProblem, type Dish, type LineChoice, type Menu, type Outlet, type Round, type Wanted } from '../../api/client';
import { problemText, useChangeRound } from '../../api/staff';
import { useMe } from '../staff/me';
import { useTexts } from '../../i18n';
import { guestTexts } from '../../i18n/guest';
import { kitchenTexts } from '../../i18n/kitchen';
import { staffTexts } from '../../i18n/staff';
import { describe, firstWanted, priceOf, sameWanted, stillOpen, wantedOf } from '../../shared/choices';
import StaffChoices from '../../shared/StaffChoices';
import { formatRate, formatSen, previewTotals } from '../../shared/money';
import { newId } from '../../shared/newId';

const QUICK_COUNTER_REMARKS = ['remarkStock', 'remarkSwap', 'remarkSpice', 'remarkAddOn'] as const;

type DraftLine = {
  key: string;
  /** Empty for a dish added here. */
  id: string | null;
  dishId: string;
  name: string;
  unitPriceSen: number;
  wanted: Wanted;
  choices: LineChoice[];
  quantity: number;
  note: string;
  swappedFrom: string | null;
};

type Props = {
  order: Round;
  menu: Menu;
  outlet: Outlet | undefined;
  onClose: () => void;
  onSaved: (updated: Round, accepted: boolean) => void;
  /** Someone else changed the order while this was open. */
  onStale: () => void;
};

export default function OrderOverrideModal({ order, menu, outlet, onClose, onSaved, onStale }: Props) {
  const t = useTexts(staffTexts);
  const kitchen = useTexts(kitchenTexts);
  const guest = useTexts(guestTexts);
  const { dishes } = menu;
  const { changeRound, isPending: saving } = useChangeRound();
  const { can } = useMe();
  const [items, setItems] = useState<DraftLine[]>(() =>
    order.lines.map(({ id, dishId, name, unitPriceSen, choices, quantity, note, swappedFrom }) => ({
      key: id,
      id,
      dishId,
      name,
      unitPriceSen,
      wanted: wantedOf(choices),
      choices,
      quantity,
      note,
      swappedFrom: swappedFrom ?? null,
    })),
  );
  const [counterNote, setCounterNote] = useState(order.counterNote);
  const [swapLineId, setSwapLineId] = useState<string | null>(null);
  const [addItemId, setAddItemId] = useState('');
  const [error, setError] = useState('');

  const availableMenu = useMemo(() => dishes.filter((dish) => dish.isAvailable), [dishes]);

  // A preview. The server works out the real total when this is saved.
  const totals = previewTotals(
    items.map((item) => ({
      ...item,
      taxClass: dishes.find((dish) => dish.id === item.dishId)?.taxClass ?? 'fnb',
    })),
    outlet,
  );
  const diff = totals.totalSen - order.totals.totalSen;

  const change = (key: string, update: (item: DraftLine) => Partial<DraftLine>) =>
    setItems((prev) => prev.map((item) => (item.key === key ? { ...item, ...update(item) } : item)));

  const made = (dish: Dish, wanted: Wanted) => ({
    wanted,
    choices: describe(dish, wanted, menu),
    unitPriceSen: priceOf(dish, wanted, menu),
  });

  function changeChoices(item: DraftLine, dish: Dish, wanted: Wanted) {
    // Made as it was ordered, it also keeps the price it was ordered at.
    const old = order.lines.find((line) => line.id === item.id);
    const isAsOrdered =
      old?.dishId === dish.id && sameWanted(wantedOf(old.choices), wanted);
    change(item.key, () =>
      isAsOrdered
        ? { wanted, choices: old.choices, unitPriceSen: old.unitPriceSen }
        : made(dish, wanted),
    );
  }

  function swapLine(key: string, dishId: string) {
    const replacement = dishes.find((dish) => dish.id === dishId);
    if (!replacement) return;
    change(key, (item) => {
      const oldName = item.swappedFrom ?? item.name;
      return {
        dishId: replacement.id,
        name: replacement.name,
        ...made(replacement, firstWanted(replacement, menu)),
        swappedFrom: oldName,
        note: item.note || t('swapNote', { name: oldName }),
      };
    });
    setSwapLineId(null);
  }

  function addExtraDish() {
    const dish = dishes.find((other) => other.id === addItemId);
    if (!dish) return;
    setItems((prev) => [
      ...prev,
      {
        key: newId(),
        id: null,
        dishId: dish.id,
        name: dish.name,
        ...made(dish, firstWanted(dish, menu)),
        quantity: 1,
        note: t('addedByCounter'),
        swappedFrom: null,
      },
    ]);
    setAddItemId('');
  }

  function handleSave(accept: boolean) {
    if (items.length === 0) {
      setError(t('keepOne'));
      return;
    }
    const unfinished = items.filter(({ id, dishId, wanted }) => {
      const dish = dishes.find((other) => other.id === dishId);
      const old = order.lines.find((line) => line.id === id);
      const isAsOrdered = old?.dishId === dishId && sameWanted(wantedOf(old.choices), wanted);
      return dish && !isAsOrdered && stillOpen(dish, wanted, menu, guest('size')).length > 0;
    });
    if (unfinished.length > 0) {
      setError(kitchen('stillToChoose', { names: unfinished.map(({ name }) => name).join(', ') }));
      return;
    }
    setError('');
    const lines = items.map(({ id, dishId, wanted, quantity, note }) => ({
      ...{ id, dishId, wanted, quantity, note },
    }));
    changeRound(
      { round: order, edit: { lines, counterNote, accept } },
      {
        onSuccess: (updated) => {
          onSaved(updated, accept);
          onClose();
        },
        onError: (problem) => {
          if (problem instanceof ApiProblem && problem.status === 409) onStale();
          else setError(problemText(problem));
        },
      },
    );
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#1F1916]/50 p-3 backdrop-blur-[2px] sm:p-5">
      <button
        type="button"
        aria-label={t('closeOverride')}
        onClick={onClose}
        className="absolute inset-0 cursor-default"
      />

      <section className="animate-slide-up relative z-10 flex max-h-[90vh] w-full max-w-xl flex-col overflow-hidden rounded-3xl bg-[#FAF7F2] shadow-2xl">
        {/* Header */}
        <div className="flex items-start justify-between gap-3 border-b border-[#EAE1D4] bg-white px-5 py-4">
          <div>
            <div className="flex items-center gap-2">
              <h2 className="font-display text-xl font-semibold text-[#1F1916]">
                {t(order.status === 'new' ? 'reviewTitle' : 'overrideTitle', { number: order.orderNumber })}
              </h2>
              <span className="rounded-full bg-[#1F1916] px-2.5 py-0.5 text-[11px] font-semibold text-white">
                {t('table', { table: order.tableLabel })}
              </span>
            </div>
            <p className="mt-0.5 text-[12px] text-[#6B5E54]">
              {t('overrideHint')}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('close')}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] hover:bg-[#E6DDD0]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {error && (
            <div className="flex items-center gap-2 rounded-xl border border-[#F2C7C7] bg-[#FDF4F4] px-3.5 py-2.5 text-[12px] font-medium text-[#B42323]">
              <AlertTriangle className="h-4 w-4 shrink-0" />
              {error}
            </div>
          )}

          {/* Editable Lines */}
          <ul className="space-y-2.5">
            {items.map((item) => (
              <li
                key={item.key}
                className="rounded-2xl border border-[#E8DFD2] bg-white p-3.5 shadow-2xs"
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <h4 className="text-[14px] font-semibold text-[#1F1916]">
                      {item.name}
                    </h4>
                    <p className="tabular-nums text-[12px] text-[#6B5E54]">
                      {t('each', { price: formatSen(item.unitPriceSen) })}
                      {item.swappedFrom && (
                        <span className="ml-2 rounded-full bg-[#FFF5E6] px-2 py-0.5 text-[10px] font-semibold text-[#8C5308]">
                          {t('replaced', { name: item.swappedFrom })}
                        </span>
                      )}
                    </p>
                    <StaffChoices
                      // A swapped dish starts with its own choices open.
                      key={item.dishId}
                      dish={dishes.find((dish) => dish.id === item.dishId)}
                      book={menu}
                      wanted={item.wanted}
                      choices={item.choices}
                      onChange={(wanted) => {
                        const dish = dishes.find((other) => other.id === item.dishId);
                        if (dish) changeChoices(item, dish, wanted);
                      }}
                    />
                  </div>
                  <span className="tabular-nums text-[14px] font-bold text-[#1F1916]">
                    {formatSen(item.unitPriceSen * item.quantity)}
                  </span>
                </div>

                {/* Controls Row */}
                <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2">
                  <div className="inline-flex items-center gap-1 rounded-full border border-[#E4D6C5] bg-[#FAF5EE] p-0.5">
                    <button
                      type="button"
                      onClick={() => change(item.key, ({ quantity }) => ({ quantity: Math.max(1, quantity - 1) }))}
                      aria-label={t('decrease', { name: item.name })}
                      className="flex h-7 w-7 items-center justify-center rounded-full bg-white text-[#1F1916] shadow-xs hover:bg-[#F2ECE1]"
                    >
                      <Minus className="h-3.5 w-3.5" />
                    </button>
                    <span className="min-w-[24px] text-center tabular-nums text-[13px] font-bold">
                      {item.quantity}
                    </span>
                    <button
                      type="button"
                      onClick={() => change(item.key, ({ quantity }) => ({ quantity: Math.min(50, quantity + 1) }))}
                      aria-label={t('increase', { name: item.name })}
                      className="flex h-7 w-7 items-center justify-center rounded-full bg-[#C2532B] text-white shadow-xs hover:bg-[#A4421F]"
                    >
                      <Plus className="h-3.5 w-3.5" />
                    </button>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() =>
                        setSwapLineId(swapLineId === item.key ? null : item.key)
                      }
                      className="inline-flex items-center gap-1 rounded-lg border border-[#DDD1C0] bg-[#FAF7F2] px-2.5 py-1 text-[11px] font-semibold text-[#3B312A] hover:border-[#C2532B]/50 hover:text-[#C2532B]"
                    >
                      <ArrowLeftRight className="h-3 w-3" />
                      {t('swapItem')}
                    </button>
                    <button
                      type="button"
                      onClick={() => setItems((prev) => prev.filter((other) => other.key !== item.key))}
                      className="inline-flex items-center gap-1 rounded-lg border border-[#F0CFCB] bg-[#FDF5F4] px-2.5 py-1 text-[11px] font-semibold text-[#B42323] hover:bg-[#FBE4E2]"
                    >
                      <Trash2 className="h-3 w-3" />
                      {t('remove')}
                    </button>
                  </div>
                </div>

                {/* Inline Swap Picker */}
                {swapLineId === item.key && (
                  <div className="mt-2.5 rounded-xl border border-[#ECC8B8] bg-[#FFF8F4] p-2.5">
                    <label
                      htmlFor={`swap-${item.key}`}
                      className="mb-1 block text-[11px] font-semibold text-[#9E3E1D]"
                    >
                      {t('replaceWith')}
                    </label>
                    <select
                      id={`swap-${item.key}`}
                      defaultValue=""
                      onChange={(e) => {
                        if (e.target.value) swapLine(item.key, e.target.value);
                      }}
                      className="w-full rounded-lg border border-[#E4D6C5] bg-white px-2.5 py-1.5 text-[12px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
                    >
                      <option value="" disabled>
                        {t('chooseReplacement')}
                      </option>
                      {availableMenu.map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.name} ({formatSen(m.priceSen)})
                        </option>
                      ))}
                    </select>
                  </div>
                )}

                {/* Per-item note override */}
                <input
                  type="text"
                  value={item.note}
                  maxLength={200}
                  onChange={(e) => change(item.key, () => ({ note: e.target.value }))}
                  placeholder={t('itemRemark')}
                  className="mt-2.5 w-full rounded-lg border border-[#EAE1D4] bg-[#FAF7F2] px-2.5 py-1.5 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
                />
              </li>
            ))}
          </ul>

          {/* Add replacement / extra item */}
          <div className="flex gap-2 rounded-2xl border border-dashed border-[#D8CBB8] bg-white/80 p-3">
            <select
              value={addItemId}
              aria-label={t('addDish')}
              onChange={(e) => setAddItemId(e.target.value)}
              className="min-w-0 flex-1 rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] focus:border-[#C2532B] focus:bg-white focus:outline-none"
            >
              <option value="">{t('addDish')}</option>
              {availableMenu.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name} — {formatSen(m.priceSen)}
                </option>
              ))}
            </select>
            <button
              type="button"
              disabled={!addItemId}
              onClick={addExtraDish}
              className="shrink-0 rounded-xl bg-[#1F1916] px-3.5 py-2 text-[12px] font-semibold text-white hover:bg-[#352B26] disabled:opacity-40"
            >
              {t('add')}
            </button>
          </div>

          {/* Counter Remark (visible to customer too) */}
          <div className="space-y-2 rounded-2xl border border-[#E8DFD2] bg-white p-3.5">
            <label htmlFor="counter-note" className="block text-[12px] font-semibold text-[#3B312A]">
              {t('counterRemark', { table: order.tableLabel })}
            </label>
            <div className="flex flex-wrap gap-1.5">
              {QUICK_COUNTER_REMARKS.map((chip) => (
                <button
                  key={chip}
                  type="button"
                  onClick={() => setCounterNote(t(chip))}
                  className={`rounded-full border px-2.5 py-1 text-[11px] font-medium transition ${
                    counterNote === t(chip)
                      ? 'border-[#C2532B] bg-[#C2532B] text-white'
                      : 'border-[#E6DDD0] bg-[#FAF7F2] text-[#5D5148] hover:border-[#C2532B]/50'
                  }`}
                >
                  {t(chip)}
                </button>
              ))}
            </div>
            <textarea
              id="counter-note"
              rows={2}
              maxLength={200}
              value={counterNote}
              onChange={(e) => setCounterNote(e.target.value)}
              placeholder={t('remarkPlaceholder')}
              className="w-full rounded-xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-2 text-[12px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:bg-white focus:outline-none"
            />
          </div>
        </div>

        {/* Totals & Action Footer */}
        <div className="border-t border-[#EAE1D4] bg-white px-5 py-4">
          <div className="mb-3 space-y-1 text-[12px]">
            <div className="flex justify-between text-[#6B5E54]">
              <span>
                {[
                  t('subtotal'),
                  ...(totals.serviceChargeSen > 0 ? [t('serviceCharge')] : []),
                  ...totals.taxes.map((tax) => t('sst', { rate: formatRate(tax.rateBp) })),
                ].join(' + ')}
              </span>
              <span className="tabular-nums">
                {[
                  totals.netSen,
                  ...(totals.serviceChargeSen > 0 ? [totals.serviceChargeSen] : []),
                  ...totals.taxes.map((tax) => tax.amountSen),
                ]
                  .map(formatSen)
                  .join(' + ')}
              </span>
            </div>
            <div className="flex items-center justify-between text-[15px] font-bold text-[#1F1916]">
              <span>{t('updatedTotal')}</span>
              <span className="tabular-nums">
                {formatSen(totals.totalSen)}
                {diff !== 0 && (
                  <span
                    className={`ml-2 text-[12px] font-semibold ${
                      diff > 0 ? 'text-[#C2532B]' : 'text-[#2F6449]'
                    }`}
                  >
                    ({diff > 0 ? '+' : ''}
                    {formatSen(diff)})
                  </span>
                )}
              </span>
            </div>
          </div>

          <div className="flex flex-wrap justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-xl border border-[#DDD1C0] bg-white px-4 py-2.5 text-[13px] font-semibold text-[#3B312A] hover:bg-[#F2ECE1]"
            >
              {t('cancel')}
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={() => handleSave(false)}
              className="rounded-xl border border-[#1F1916] bg-white px-4 py-2.5 text-[13px] font-semibold text-[#1F1916] hover:bg-[#F2ECE1] disabled:opacity-50"
            >
              {t('saveChanges')}
            </button>
            {order.status === 'new' && can('accept_round') && (
              <button
                type="button"
                disabled={saving}
                onClick={() => handleSave(true)}
                className="inline-flex items-center gap-1.5 rounded-xl bg-[#C2532B] px-5 py-2.5 text-[13px] font-semibold text-white shadow-sm hover:bg-[#A4421F] disabled:opacity-50"
              >
                <CheckCircle2 className="h-4 w-4" />
                {t('saveAccept')}
              </button>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
