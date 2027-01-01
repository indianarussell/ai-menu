import { useState } from 'react';
import { Check, Minus, Plus, X } from 'lucide-react';
import type { BasketLine, Dish, Wanted } from '../../api/client';
import ChoicePicker from '../../shared/ChoicePicker';
import { firstWanted, groupsOf, priceOf, stillOpen, type Book } from '../../shared/choices';
import { guestTexts } from '../../i18n/guest';
import { useTexts } from '../../i18n';
import { noteChips } from '../../shared/dish';
import { formatSen } from '../../shared/money';

type Props = {
  item: Dish;
  book: Book;
  /** This phone's latest line of the dish, if it is in the basket. */
  line: BasketLine | undefined;
  onClose: () => void;
  /** `separate` keeps the line already in the basket and adds another. */
  onSave: (quantity: number, note: string, wanted: Wanted, separate: boolean) => void;
};

export default function CustomizeItemSheet({ item, book, line, onClose, onSave }: Props) {
  const { quantity = 0, note = '' } = line ?? {};
  const t = useTexts(guestTexts);
  const [draftQty, setDraftQty] = useState(Math.max(1, quantity));
  const [draftNote, setDraftNote] = useState(note);
  const [wanted, setWanted] = useState<Wanted>(() => ({
    ...firstWanted(item, book),
    ...(line?.problem !== 'choose_again' && line?.wanted),
  }));
  const open = stillOpen(item, wanted, book, t('size'));
  const priceSen = priceOf(item, wanted, book);
  const modifierChips = noteChips(item.noteChips);

  const selectedList = draftNote
    .split(',')
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean);

  function toggleChip(chip: string) {
    const lower = chip.toLowerCase();
    const parts = draftNote
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    const existsIdx = parts.findIndex((p) => p.toLowerCase() === lower);
    if (existsIdx !== -1) {
      parts.splice(existsIdx, 1);
    } else {
      parts.push(chip);
    }
    setDraftNote(parts.join(', '));
  }

  function handleSave(separate: boolean) {
    onSave(draftQty, draftNote.trim(), wanted, separate);
    onClose();
  }

  return (
    // Above the AI Waiter's chat, which can open it.
    <div className="fixed inset-0 z-[55] flex items-end justify-center bg-[#1F1916]/45 backdrop-blur-[2px] sm:items-center sm:p-4">
      <button
        type="button"
        aria-label={t('closeCustomize')}
        onClick={onClose}
        className="absolute inset-0 cursor-default"
      />

      <section className="animate-slide-up relative z-10 flex max-h-[85vh] w-full max-w-md flex-col overflow-hidden rounded-t-3xl bg-[#FAF7F2] shadow-2xl sm:rounded-3xl">
        {/* Header */}
        <div className="border-b border-[#EAE1D4] bg-white px-5 pb-4 pt-3">
          <div className="mx-auto mb-3 h-1 w-10 rounded-full bg-[#E1D7C8] sm:hidden" />
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0">
              <p className="text-[11px] font-semibold uppercase tracking-wide text-[#C2532B]">
                {t('customizeDish')}
              </p>
              <h3 className="mt-0.5 truncate font-display text-lg font-semibold text-[#1F1916]">
                {item.name}
              </h3>
              <p className="tabular-nums text-[13px] font-semibold text-[#6B5E54]">
                {t('each', { price: formatSen(priceSen) })}
              </p>
            </div>
            <button
              type="button"
              onClick={onClose}
              aria-label={t('close')}
              className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] hover:bg-[#E6DDD0]"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* Body */}
        <div className="flex-1 space-y-5 overflow-y-auto px-5 py-4">
          {item.remarks && (
            <div className="rounded-xl border border-[#F0DFC2] bg-[#FFF8EB] px-3 py-2 text-[12px] font-medium text-[#84500B]">
              {item.remarks}
            </div>
          )}

          <ChoicePicker dish={item} book={book} wanted={wanted} onChange={setWanted} />

          {/* Quick-tap modifier chips (44px min height for easy thumb tapping) */}
          <div>
            <p className="mb-2 text-[12px] font-semibold text-[#3B312A]">
              {t('quickPreferences')}
            </p>
            <div className="flex flex-wrap gap-2">
              {modifierChips.map((chip) => {
                const active = selectedList.includes(chip.toLowerCase());
                return (
                  <button
                    key={chip}
                    type="button"
                    onClick={() => toggleChip(chip)}
                    className={`min-h-[44px] rounded-full border px-4 text-[13px] font-medium transition active:scale-[0.97] ${
                      active
                        ? 'border-[#C2532B] bg-[#C2532B] text-white shadow-xs'
                        : 'border-[#E2D6C5] bg-white text-[#3B312A] hover:border-[#C2532B]/50'
                    }`}
                  >
                    {active && <Check className="mr-1.5 inline h-3.5 w-3.5" />}
                    {chip}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Short Note Input */}
          <div>
            <label
              htmlFor="custom-dish-note"
              className="mb-1.5 block text-[12px] font-semibold text-[#3B312A]"
            >
              {t('kitchenNote')}
            </label>
            <input
              id="custom-dish-note"
              type="text"
              value={draftNote}
              onChange={(e) => setDraftNote(e.target.value)}
              placeholder={t('kitchenNotePlaceholder')}
              maxLength={200}
              className="min-h-[44px] w-full rounded-xl border border-[#E4D9CB] bg-white px-3.5 text-[14px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:outline-none"
            />
          </div>

          <p className="text-[12px] text-muted">
            {item.allergens === null
              ? t('allergensUnknown')
              : item.allergens?.length
                ? t('allergensListed', { list: item.allergens.join(', ') })
                : t('allergensNone')}
            {item.allergens &&
              (item.combo.length > 0 || groupsOf(item, book).length > 0) &&
              ` ${t('allergensExtras')}`}
          </p>

          {/* Quantity Row */}
          <div className="flex items-center justify-between rounded-2xl border border-[#E8DFD2] bg-white px-4 py-3">
            <span className="text-[13px] font-semibold text-[#3B312A]">{t('quantity')}</span>
            <div className="inline-flex items-center gap-2 rounded-full border border-[#E4D6C5] bg-[#FAF5EE] p-1">
              <button
                type="button"
                aria-label={t('decreaseQuantity')}
                onClick={() => setDraftQty((q) => Math.max(1, q - 1))}
                className="flex h-10 w-10 items-center justify-center rounded-full bg-white text-[#1F1916] shadow-xs active:scale-95"
              >
                <Minus className="h-4 w-4" />
              </button>
              <span className="min-w-[28px] text-center tabular-nums text-[15px] font-bold">
                {draftQty}
              </span>
              <button
                type="button"
                aria-label={t('increaseQuantity')}
                onClick={() => setDraftQty((q) => Math.min(20, q + 1))}
                className="flex h-10 w-10 items-center justify-center rounded-full bg-[#C2532B] text-white shadow-xs active:scale-95"
              >
                <Plus className="h-4 w-4" />
              </button>
            </div>
          </div>
        </div>

        {/* Footer CTA */}
        <div className="pb-safe border-t border-[#EAE1D4] bg-white px-5 pt-3.5">
          <button
            type="button"
            disabled={open.length > 0}
            onClick={() => handleSave(false)}
            className="flex min-h-[50px] w-full items-center justify-center gap-2 rounded-2xl bg-[#C2532B] px-5 text-[14px] font-bold text-white shadow-[0_6px_18px_rgba(194,83,43,0.28)] transition hover:bg-[#A4421F] active:scale-[0.99] disabled:opacity-60"
          >
            {open.length > 0 ? (
              t('pleaseChoose', { names: open.join(', ') })
            ) : (
              <>
                {t(quantity > 0 ? 'updateItem' : 'addToBasket')} ·{' '}
                <span className="tabular-nums">{formatSen(priceSen * draftQty)}</span>
              </>
            )}
          </button>
          {quantity > 0 && open.length === 0 && (
            <button
              type="button"
              onClick={() => handleSave(true)}
              className="mt-1 min-h-[44px] w-full text-[13px] font-semibold text-terracotta-dark hover:underline"
            >
              {t('addAnother')}
            </button>
          )}
        </div>
      </section>
    </div>
  );
}
