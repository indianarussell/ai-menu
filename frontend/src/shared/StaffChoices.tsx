import { useState } from 'react';
import type { Dish, LineChoice, Wanted } from '../api/client';
import { useTexts } from '../i18n';
import { guestTexts } from '../i18n/guest';
import { kitchenTexts } from '../i18n/kitchen';
import ChoicePicker, { ChoiceList } from './ChoicePicker';
import { groupsOf, stillOpen, type Book } from './choices';

type Props = {
  /** Unknown when the dish has left the menu. Then its choices can't change. */
  dish: Dish | undefined;
  book: Book;
  wanted: Wanted;
  choices: LineChoice[];
  onChange: (wanted: Wanted) => void;
};

/** What a line is made with, and a way to change it. Open by itself while something is missing. */
export default function StaffChoices({ dish, book, wanted, choices, onChange }: Props) {
  const t = useTexts(kitchenTexts);
  const guest = useTexts(guestTexts);
  const [isOpen, setIsOpen] = useState(
    () => !!dish && stillOpen(dish, wanted, book, '').length > 0,
  );
  const hasChoices =
    dish && (dish.sizes.length > 0 || dish.combo.length > 0 || groupsOf(dish, book).length > 0);
  const open = dish ? stillOpen(dish, wanted, book, guest('size')) : [];

  return (
    <>
      <ChoiceList choices={choices} />
      {open.length > 0 && (
        <p className="mt-0.5 text-[12px] font-semibold text-[#B42323]">
          {t('stillToChoose', { names: open.join(', ') })}
        </p>
      )}
      {hasChoices && (
        <button
          type="button"
          aria-expanded={isOpen}
          onClick={() => setIsOpen(!isOpen)}
          className="mt-1 text-[11px] font-semibold text-terracotta-dark hover:underline"
        >
          {t('changeChoices')}
        </button>
      )}
      {hasChoices && isOpen && (
        <div className="mt-2 space-y-3 rounded-xl border border-[#ECC8B8] bg-[#FFF8F4] p-3">
          <ChoicePicker dish={dish} book={book} wanted={wanted} onChange={onChange} />
        </div>
      )}
    </>
  );
}
