import { useState } from 'react';
import {
  CakeSlice,
  Coffee,
  Croissant,
  CupSoda,
  Flame,
  Leaf,
  Minus,
  Plus,
  SlidersHorizontal,
  Soup,
  Sparkles,
  Star,
  UtensilsCrossed,
} from 'lucide-react';
import { formatRM } from '../data/menuItems.js';

const DISH_ICONS = {
  fries: UtensilsCrossed,
  spicy: Flame,
  soup: Soup,
  'iced-tea': CupSoda,
  espresso: Coffee,
  'hot-tea': Coffee,
  coffee: Coffee,
  cake: CakeSlice,
  pastry: Croissant,
};

const TAG_STYLES = {
  'Best Seller': 'bg-[#FFF3E1] text-[#9A5A0A]',
  "Chef's Special": 'bg-[#F8EAE3] text-[#9E3E1D]',
  Spicy: 'bg-[#FDECEC] text-[#B42323]',
  Vegetarian: 'bg-[#E9F3EC] text-[#26593F]',
};

function TagDot({ tag }) {
  const style = TAG_STYLES[tag] || 'bg-[#F2ECE1] text-[#5D5148]';
  return (
    <span className={`inline-flex items-center gap-0.5 rounded-full px-1.5 py-0.5 text-[10px] font-semibold leading-none ${style}`}>
      {tag === 'Spicy' && <Flame className="h-2.5 w-2.5" />}
      {tag === 'Vegetarian' && <Leaf className="h-2.5 w-2.5" />}
      {tag === 'Best Seller' && <Star className="h-2.5 w-2.5 fill-current" />}
      {tag === "Chef's Special" && <Sparkles className="h-2.5 w-2.5" />}
      {tag === 'Vegetarian' ? 'Veg' : tag}
    </span>
  );
}

export default function MenuCard({
  item,
  quantity,
  note,
  onAdd,
  onIncrement,
  onDecrement,
  onCustomize,
}) {
  const [imgError, setImgError] = useState(false);
  const [popping, setPopping] = useState(false);
  const isSoldOut = item.available === false;
  const DishIcon = DISH_ICONS[item.iconName] || UtensilsCrossed;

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
          className={`relative h-[94px] w-[94px] shrink-0 overflow-hidden rounded-xl bg-gradient-to-br sm:h-[104px] sm:w-[104px] ${item.fallbackTint}`}
        >
          {item.image && !imgError ? (
            <img
              src={item.image}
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
                Sold Out
              </span>
            </div>
          )}

          {!isSoldOut && item.isTodaySpecial && (
            <span className="absolute bottom-1.5 left-1.5 rounded-full bg-[#1F1916]/85 px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wide text-[#FAF7F2]">
              Special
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
            {item.tags?.length > 0 && (
              <div className="mt-1.5 flex flex-wrap gap-1">
                {item.tags.slice(0, 3).map((tag) => (
                  <TagDot key={tag} tag={tag} />
                ))}
              </div>
            )}

            {item.addOnRemarks && (
              <p className="mt-1 line-clamp-1 text-[10px] font-semibold text-[#9A5A0A]">
                {item.addOnRemarks}
              </p>
            )}
          </div>

          {/* Right/Bottom Price & High-Contrast Action Row */}
          <div className="mt-2 flex items-center justify-between gap-2">
            <span className="tabular-nums text-[16px] font-bold text-[#1F1916]">
              {formatRM(item.price)}
            </span>

            {isSoldOut ? (
              <span className="rounded-full bg-[#F2ECE1] px-3 py-1.5 text-[11px] font-semibold text-[#8C7E72]">
                Unavailable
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
                Add
              </button>
            ) : (
              <div className="inline-flex min-h-[40px] items-center gap-1 rounded-full border border-[#DFC7B6] bg-[#FAF1EA] p-0.5">
                <button
                  type="button"
                  aria-label={`Remove one ${item.name}`}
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
                  aria-label={`Add one more ${item.name}`}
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
            {note ? 'Edit Note / Customize' : 'Customize / Add Note'}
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
}
