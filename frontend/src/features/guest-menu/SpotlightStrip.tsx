import { memo, useState } from 'react';
import { Minus, Plus, Sparkles, Star } from 'lucide-react';
import type { Dish } from '../../api/client';
import { guestTexts } from '../../i18n/guest';
import { useTexts } from '../../i18n';
import { dishIcon, hasPrices, photoSources, tintStyle } from '../../shared/dish';
import { formatSen } from '../../shared/money';

type Actions = {
  onAdd: (item: Dish) => void;
  onIncrement: (dishId: string) => void;
  onDecrement: (dishId: string) => void;
};

const SpotlightTile = memo(function SpotlightTile({
  item,
  quantity,
  onAdd,
  onIncrement,
  onDecrement,
}: Actions & { item: Dish; quantity: number }) {
  const t = useTexts(guestTexts);
  const [imgErr, setImgErr] = useState(false);
  const [pop, setPop] = useState(false);
  const Icon = dishIcon(item.icon);

  function triggerAdd() {
    setPop(true);
    setTimeout(() => setPop(false), 260);
    onAdd(item);
  }

  return (
    <article className="flex w-[200px] shrink-0 snap-start flex-col overflow-hidden rounded-2xl border border-[#EAE0D2] bg-white shadow-[0_2px_10px_rgba(31,25,22,0.04)] sm:w-[216px]">
      <div className="relative h-[126px] w-full overflow-hidden" style={tintStyle(item)}>
        {item.photoUrl && !imgErr ? (
          <img
            {...photoSources(item.photoUrl)}
            sizes="216px"
            alt={item.name}
            loading="lazy"
            onError={() => setImgErr(true)}
            className="h-full w-full object-cover"
          />
        ) : (
          <div className="flex h-full w-full items-center justify-center text-[#4A382B]/75">
            <div className="flex h-14 w-14 items-center justify-center rounded-full border border-white/60 bg-white/45">
              <Icon className="h-7 w-7 stroke-[1.5]" />
            </div>
          </div>
        )}

        <div className="absolute left-2.5 top-2.5">
          {item.isTodaySpecial ? (
            <span className="inline-flex items-center gap-1 rounded-full bg-[#1F1916]/85 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wide text-[#FAF7F2] backdrop-blur-xs">
              <Sparkles className="h-2.5 w-2.5 text-[#F6B96E]" />
              {t('special')}
            </span>
          ) : (
            <span className="inline-flex items-center gap-1 rounded-full bg-[#FFF4E2]/95 px-2 py-0.5 text-[10px] font-bold text-[#9A5A0A] shadow-2xs">
              <Star className="h-2.5 w-2.5 fill-current" />
              {t('popular')}
            </span>
          )}
        </div>
      </div>

      <div className="flex flex-1 flex-col p-3">
        <h3 className="line-clamp-1 font-display text-[14px] font-semibold text-[#1F1916]">
          {item.name}
        </h3>
        <div className="mt-2.5 flex items-center justify-between gap-2">
          <span className="tabular-nums text-[15px] font-bold text-[#1F1916]">
            {hasPrices(item) ? t('from', { price: formatSen(item.priceSen) }) : formatSen(item.priceSen)}
          </span>

          {quantity === 0 ? (
            <button
              type="button"
              onClick={triggerAdd}
              className={`inline-flex min-h-[36px] items-center gap-1 rounded-full bg-[#C2532B] px-3 text-[12px] font-bold text-white shadow-xs transition hover:bg-[#A4421F] active:scale-95 ${
                pop ? 'animate-pop' : ''
              }`}
            >
              <Plus className="h-3.5 w-3.5 stroke-[2.5]" />
              {t('add')}
            </button>
          ) : (
            <div className="inline-flex min-h-[36px] items-center gap-0.5 rounded-full border border-[#E4D6C5] bg-[#FAF5EE] p-0.5">
              <button
                type="button"
                aria-label={t('removeOne', { name: item.name })}
                onClick={() => onDecrement(item.id)}
                className="flex h-8 w-8 items-center justify-center rounded-full bg-white text-[#1F1916] shadow-2xs active:scale-95"
              >
                <Minus className="h-3 w-3" />
              </button>
              <span className="min-w-[20px] text-center tabular-nums text-[12px] font-bold text-[#1F1916]">
                {quantity}
              </span>
              <button
                type="button"
                aria-label={t('addOneMore', { name: item.name })}
                onClick={() => onIncrement(item.id)}
                className="flex h-8 w-8 items-center justify-center rounded-full bg-[#C2532B] text-white shadow-2xs active:scale-95"
              >
                <Plus className="h-3 w-3" />
              </button>
            </div>
          )}
        </div>
      </div>
    </article>
  );
});

export default function SpotlightStrip({
  items,
  quantities,
  ...actions
}: Actions & { items: Dish[]; quantities: Map<string, number> }) {
  const t = useTexts(guestTexts);
  if (items.length === 0) return null;

  return (
    <section aria-label={t('spotlightLabel')} className="space-y-2.5">
      <div className="flex items-baseline justify-between">
        <h2 className="font-display text-[17px] font-semibold text-[#1F1916]">
          {t('spotlight')}
        </h2>
        <span className="text-[11px] font-medium text-[#8C7E72]">{t('swipe')}</span>
      </div>

      <div className="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1 no-scrollbar">
        {items.map((item) => (
          <SpotlightTile
            key={item.id}
            item={item}
            quantity={quantities.get(item.id) ?? 0}
            {...actions}
          />
        ))}
      </div>
    </section>
  );
}
