import { memo, useState } from 'react';
import { Flame, Leaf, Minus, Plus, ShieldCheck, SlidersHorizontal, Sparkles, Star } from 'lucide-react';
import type { Dish } from '../../api/client';
import { guestTexts } from '../../i18n/guest';
import { useTexts } from '../../i18n';
import { dishIcon, hasPrices, isAlmostGone, photoSources, tintStyle } from '../../shared/dish';
import { formatSen } from '../../shared/money';

const TAG_STYLES: Record<string, string> = {
  'Best Seller': 'bg-[#FFF3E1] text-[#9A5A0A]',
  "Chef's Special": 'bg-[#F8EAE3] text-[#9E3E1D]',
  Spicy: 'bg-[#FDECEC] text-[#B42323]',
  Vegetarian: 'bg-[#E9F3EC] text-[#26593F]',
  Halal: 'bg-[#E9F3EC] text-[#26593F]',
};

const TAG_TEXTS: Record<string, 'tagBest' | 'tagHalal' | 'dietSpicy' | 'dietVeg'> = {
  'Best Seller': 'tagBest',
  Halal: 'tagHalal',
  Spicy: 'dietSpicy',
  Vegetarian: 'dietVeg',
};

function TagDot({ tag }: { tag: string }) {
  const t = useTexts(guestTexts);
  const style = TAG_STYLES[tag] || 'bg-[#F2ECE1] text-[#5D5148]';
  return (
    <span className={`inline-flex items-center gap-0.5 rounded-full px-1.5 py-0.5 text-[10px] font-semibold leading-none ${style}`}>
      {tag === 'Spicy' && <Flame className="h-2.5 w-2.5" />}
      {tag === 'Vegetarian' && <Leaf className="h-2.5 w-2.5" />}
      {tag === 'Best Seller' && <Star className="h-2.5 w-2.5 fill-current" />}
      {tag === "Chef's Special" && <Sparkles className="h-2.5 w-2.5" />}
      {tag === 'Halal' && <ShieldCheck className="h-2.5 w-2.5" />}
      {TAG_TEXTS[tag] ? t(TAG_TEXTS[tag]) : tag}
    </span>
  );
}

type Props = {
  item: Dish;
  quantity: number;
  note: string;
  onAdd: (item: Dish) => void;
  onIncrement: (dishId: string) => void;
  onDecrement: (dishId: string) => void;
  onCustomize: (item: Dish) => void;
};

/** Memoised: one changed dish must not redraw the whole menu. */
export default memo(function MenuCard({
  item,
  quantity,
  note,
  onAdd,
  onIncrement,
  onDecrement,
  onCustomize,
}: Props) {
  const t = useTexts(guestTexts);
  const [imgError, setImgError] = useState(false);
  const [popping, setPopping] = useState(false);
  const isSoldOut = !item.isAvailable;
  const DishIcon = dishIcon(item.icon);
  const tags = [
    ...(item.isBestSeller ? ['Best Seller'] : []),
    ...(item.halalStatus === 'certified' ? ['Halal'] : []),
    ...item.tags,
  ];

  function handleQuickAdd() {
    setPopping(true);
    setTimeout(() => setPopping(false), 260);
    onAdd(item);
  }

  return (
    <article
      className={`group flex flex-col rounded-2xl border bg-white p-3 shadow-[0_1px_6px_rgba(31,25,22,0.03)] transition-all hover:border-[#D9CBB7] sm:p-3.5 ${
        isSoldOut ? 'border-[#EED8D4] opacity-75' : quantity > 0 ? 'border-[#E3C1AC] bg-[#FFFCFA]' : 'border-[#EBE2D5]'
      }`}
    >
      {/* F-Pattern Horizontal Layout on Mobile & Desktop */}
      <div className="flex items-stretch gap-3">
        {/* Left: Crisp Square Food Thumbnail */}
        <div
          className="relative h-[94px] w-[94px] shrink-0 overflow-hidden rounded-xl sm:h-[104px] sm:w-[104px]"
          style={tintStyle(item)}
        >
          {item.photoUrl && !imgError ? (
            <img
              {...photoSources(item.photoUrl)}
              sizes="104px"
              alt={item.name}
              loading="lazy"
              onError={() => setImgError(true)}
              className={`h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.04] ${
                isSoldOut ? 'grayscale' : ''
              }`}
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center text-[#4A382B]/75">
              <div className="flex h-12 w-12 items-center justify-center rounded-full border border-white/60 bg-white/45">
                <DishIcon className="h-6 w-6 stroke-[1.5]" />
              </div>
            </div>
          )}

          {isSoldOut && (
            <div className="absolute inset-0 flex items-center justify-center bg-[#1F1916]/50">
              <span className="rounded-full bg-[#B42323] px-2 py-0.5 text-[9px] font-bold uppercase tracking-wide text-white">
                {t('soldOut')}
              </span>
            </div>
          )}

          {!isSoldOut && item.isTodaySpecial && (
            <span className="absolute bottom-1.5 left-1.5 rounded-full bg-[#1F1916]/85 px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wide text-[#FAF7F2]">
              {t('special')}
            </span>
          )}
        </div>

        {/* Middle: Title, 1-line Description, Dietary Badges */}
        <div className="flex min-w-0 flex-1 flex-col justify-between py-0.5">
          <div>
            <h3 className="line-clamp-2 font-display text-[15px] font-semibold leading-snug text-[#1F1916] sm:text-[16px]">
              {item.name}
            </h3>
            <p className="mt-0.5 line-clamp-1 text-[12px] text-[#6B5E54]">
              {item.description}
            </p>

            {/* Compact Dietary Icon Badges */}
            {(tags.length > 0 || isAlmostGone(item)) && (
              <div className="mt-1.5 flex flex-wrap gap-1">
                {isAlmostGone(item) && (
                  <span className="rounded-full bg-[#FDECEC] px-1.5 py-0.5 text-[10px] font-semibold leading-none text-[#B42323]">
                    {t('left', { count: item.portionsLeft! })}
                  </span>
                )}
                {tags.slice(0, 3).map((tag) => (
                  <TagDot key={tag} tag={tag} />
                ))}
              </div>
            )}

            {item.remarks && (
              <p className="mt-1 line-clamp-1 text-[10px] font-semibold text-[#9A5A0A]">
                {item.remarks}
              </p>
            )}
          </div>

          {/* Right/Bottom Price & High-Contrast Action Row */}
          <div className="mt-2 flex items-center justify-between gap-2">
            <span className="tabular-nums text-[16px] font-bold text-[#1F1916]">
              {hasPrices(item) ? t('from', { price: formatSen(item.priceSen) }) : formatSen(item.priceSen)}
            </span>

            {isSoldOut ? (
              <span className="rounded-full bg-[#F2ECE1] px-3 py-1.5 text-[11px] font-semibold text-[#8C7E72]">
                {t('unavailable')}
              </span>
            ) : quantity === 0 ? (
              <button
                type="button"
                onClick={handleQuickAdd}
                className={`inline-flex min-h-[40px] items-center gap-1 rounded-full bg-[#C2532B] px-4 text-[13px] font-bold text-white shadow-xs transition hover:bg-[#A4421F] active:scale-[0.95] ${
                  popping ? 'animate-pop' : ''
                }`}
              >
                <Plus className="h-4 w-4 stroke-[2.5]" />
                {t('add')}
              </button>
            ) : (
              <div className="inline-flex min-h-[40px] items-center gap-1 rounded-full border border-[#DFC7B6] bg-[#FAF1EA] p-0.5">
                <button
                  type="button"
                  aria-label={t('removeOne', { name: item.name })}
                  onClick={() => onDecrement(item.id)}
                  className="flex h-9 w-9 items-center justify-center rounded-full bg-white text-[#1F1916] shadow-2xs transition active:scale-90"
                >
                  <Minus className="h-3.5 w-3.5" />
                </button>
                <span className="min-w-[22px] text-center tabular-nums text-[14px] font-bold text-[#1F1916]">
                  {quantity}
                </span>
                <button
                  type="button"
                  aria-label={t('addOneMore', { name: item.name })}
                  onClick={() => onIncrement(item.id)}
                  className="flex h-9 w-9 items-center justify-center rounded-full bg-[#C2532B] text-white shadow-2xs transition active:scale-90"
                >
                  <Plus className="h-3.5 w-3.5" />
                </button>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Subtle Secondary Trigger: Customize / Add Note (Bottom Sheet only when tapped) */}
      {!isSoldOut && (
        <div className="mt-2 flex items-center justify-between border-t border-dashed border-[#EFE7DB] pt-2">
          <button
            type="button"
            onClick={() => onCustomize(item)}
            className="inline-flex min-h-[28px] items-center gap-1.5 text-[11px] font-semibold text-[#7A614D] transition hover:text-[#C2532B]"
          >
            <SlidersHorizontal className="h-3 w-3" />
            {t(note ? 'editNote' : 'customize')}
          </button>

          {note && (
            <span className="max-w-[55%] truncate rounded-full bg-[#FFF5E6] px-2 py-0.5 text-[10px] font-semibold text-[#8C5308]">
              {note}
            </span>
          )}
        </div>
      )}
    </article>
  );
});
