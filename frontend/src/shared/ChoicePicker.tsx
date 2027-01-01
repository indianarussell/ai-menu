import { Check } from 'lucide-react';
import type { Dish, Wanted } from '../api/client';
import { useTexts } from '../i18n';
import { guestTexts } from '../i18n/guest';
import { groupsOf, partsOf, type Book } from './choices';
import { formatSen } from './money';

type PillProps = {
  name: string;
  price?: string;
  isActive: boolean;
  isOff?: boolean;
  onPick: () => void;
};

/** The same pill as a quick preference. */
function Pill({ name, price, isActive, isOff = false, onPick }: PillProps) {
  return (
    <button
      type="button"
      aria-pressed={isActive}
      disabled={isOff}
      onClick={onPick}
      className={`min-h-[44px] rounded-full border px-4 text-[13px] font-medium transition active:scale-[0.97] disabled:opacity-45 ${
        isActive
          ? 'border-terracotta bg-terracotta text-white shadow-xs'
          : 'border-[#E2D6C5] bg-white text-[#3B312A] hover:border-terracotta/50'
      }`}
    >
      {isActive && <Check className="mr-1.5 inline h-3.5 w-3.5" />}
      {name}
      {price && <span className="ml-1.5 tabular-nums opacity-80">{price}</span>}
    </button>
  );
}

type Props = {
  dish: Dish;
  book: Book;
  wanted: Wanted;
  onChange: (wanted: Wanted) => void;
};

/** Size, combo parts and options of one dish. Nothing at all for a plain one. */
export default function ChoicePicker({ dish, book, wanted, onChange }: Props) {
  const t = useTexts(guestTexts);

  function handleOption(id: string, choiceIds: string[], max: number) {
    const others = wanted.optionIds.filter((other) => other !== id);
    const picked = others.filter((other) => choiceIds.includes(other));
    if (others.length < wanted.optionIds.length) onChange({ ...wanted, optionIds: others });
    // With one allowed, another tap swaps it.
    else if (max === 1)
      onChange({ ...wanted, optionIds: [...others.filter((other) => !choiceIds.includes(other)), id] });
    else if (picked.length < max) onChange({ ...wanted, optionIds: [...others, id] });
  }

  return (
    <>
      {dish.sizes.length > 0 && (
        <Row title={t('size')} rule={t('chooseCount', { count: 1 })}>
          {dish.sizes.map(({ id, name, priceSen, isAvailable }) => (
            <Pill
              key={id}
              name={name}
              price={formatSen(priceSen)}
              isActive={wanted.sizeId === id}
              isOff={!isAvailable}
              onPick={() => onChange({ ...wanted, sizeId: id })}
            />
          ))}
        </Row>
      )}
      {dish.combo.map((slot, index) => {
        const parts = partsOf(slot.dishIds, book);
        return (
          <Row
            key={index}
            title={slot.name}
            rule={parts.length > 1 ? t('chooseCount', { count: 1 }) : t('included')}
          >
            {parts.map(({ id, name }) => (
              <Pill
                key={id}
                name={name}
                isActive={wanted.partIds[index] === id}
                onPick={() => onChange({ ...wanted, partIds: wanted.partIds.with(index, id) })}
              />
            ))}
          </Row>
        );
      })}
      {groupsOf(dish, book).map(({ id: groupId, name, min, max, choices }) => (
        <Row
          key={groupId}
          title={name}
          rule={
            min === 0
              ? t('chooseUpTo', { max })
              : min === max
                ? t('chooseCount', { count: min })
                : t('chooseRange', { min, max })
          }
        >
          {choices.map((choice) => (
            <Pill
              key={choice.id}
              name={choice.name}
              {...(choice.priceSen > 0 && { price: `+${formatSen(choice.priceSen)}` })}
              isActive={wanted.optionIds.includes(choice.id)}
              isOff={!choice.isAvailable}
              onPick={() =>
                handleOption(
                  choice.id,
                  choices.map(({ id }) => id),
                  max,
                )
              }
            />
          ))}
        </Row>
      ))}
    </>
  );
}

function Row({ title, rule, children }: { title: string; rule: string; children: React.ReactNode }) {
  return (
    <fieldset>
      <legend className="mb-2 text-[12px] font-semibold text-[#3B312A]">
        {title} <span className="font-normal text-muted">· {rule}</span>
      </legend>
      <div className="flex flex-wrap gap-2">{children}</div>
    </fieldset>
  );
}

/** "Large · Fried egg +RM 2.00", under a dish's name. */
export function ChoiceList({ choices }: { choices: { id: string; name: string; priceSen: number }[] }) {
  if (choices.length === 0) return null;
  const words = choices.map(({ name, priceSen }) =>
    priceSen > 0 ? `${name} +${formatSen(priceSen)}` : name,
  );
  return <p className="mt-0.5 text-[12px] text-[#7A614D]">{words.join(' · ')}</p>;
}
