import type { CSSProperties } from 'react';
import {
  CakeSlice,
  Coffee,
  Croissant,
  CupSoda,
  Flame,
  Soup,
  UtensilsCrossed,
  type LucideIcon,
} from 'lucide-react';
import type { Dish } from '../api/client';

const ICONS: Record<string, LucideIcon> = {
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

export const dishIcon = (icon: string): LucideIcon => ICONS[icon] ?? UtensilsCrossed;

/** The two-colour background behind a dish, as Tailwind would draw it. */
export const tintStyle = ({ tint: [from, to] }: Pick<Dish, 'tint'>): CSSProperties => ({
  backgroundImage: `linear-gradient(to bottom right in oklab, ${from} 0%, ${to} 100%)`,
});

/** Our own photos come in two widths, named by their size. */
export function photoSources(url: string): { src: string; srcSet?: string } {
  const small = url.replace(/-640\.(webp|jpg)$/, '-320.$1');
  return small === url ? { src: url } : { src: url, srcSet: `${small} 320w, ${url} 640w` };
}

/** Whether the size changes the price, so the card says "from". */
export const hasPrices = ({ sizes }: Pick<Dish, 'sizes'>) =>
  new Set(sizes.filter((size) => size.isAvailable).map((size) => size.priceSen)).size > 1;

/** Diners see the count from five down. */
export const isAlmostGone = ({ portionsLeft, isAvailable }: Pick<Dish, 'portionsLeft' | 'isAvailable'>) =>
  isAvailable && typeof portionsLeft === 'number' && portionsLeft <= 5;

/** Free preferences offered for every dish, after the dish's own. */
const COMMON_CHIPS = ['Less Spicy', 'No Ice', 'Less Sweet', 'Extra Sauce', 'No Onions'];

/** The dish's own chips first. The same chip never appears twice, whatever its capitals. */
export function noteChips(own: string[]): string[] {
  const seen = new Set<string>();
  return [...own, ...COMMON_CHIPS]
    .filter((chip) => {
      const key = chip.trim().toLowerCase();
      return key !== '' && !seen.has(key) && seen.add(key);
    })
    .slice(0, 8);
}

export const matchesHalalFilter = (dish: Pick<Dish, 'halalStatus'>) =>
  dish.halalStatus === 'certified' || dish.halalStatus === 'muslim_friendly';
