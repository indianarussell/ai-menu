import { useState } from 'react';
import { Hash, ListChecks, Pencil, Plus, Search, Sparkles, Trash2, UtensilsCrossed } from 'lucide-react';
import { request, type Dish, type Menu } from '../../api/client';
import { useSetStock } from '../../api/kitchen';
import { problemText, useStaffChange } from '../../api/staff';
import { useTexts } from '../../i18n';
import { guestTexts } from '../../i18n/guest';
import { kitchenTexts } from '../../i18n/kitchen';
import { staffTexts } from '../../i18n/staff';
import { hasPrices, photoSources, tintStyle } from '../../shared/dish';
import { formatSen } from '../../shared/money';
import { useMe } from '../staff/me';
import DishEditorModal from './DishEditorModal';
import OptionsDialog from './OptionsDialog';
import PortionsDialog from './PortionsDialog';

const ALL = 'all';

type Props = { menu: Menu | undefined; onNotify: (message: string) => void };

export default function MenuManagerPanel({ menu, onNotify }: Props) {
  const t = useTexts(staffTexts);
  const kitchen = useTexts(kitchenTexts);
  const guest = useTexts(guestTexts);
  const [search, setSearch] = useState('');
  const [catFilter, setCatFilter] = useState(ALL);
  /** `null` is a new dish. */
  const [editing, setEditing] = useState<Dish | null | undefined>(undefined);
  const [counting, setCounting] = useState<Dish | null>(null);
  const [optionsOpen, setOptionsOpen] = useState(false);

  const { can } = useMe();
  const canEdit = can('edit_menu');
  const dishes = menu?.dishes ?? [];
  const categories = menu?.categories ?? [];
  const categoryName = (dish: Dish) =>
    categories.find(({ id }) => id === dish.categoryId)?.name ?? '';

  const query = search.trim().toLowerCase();
  const filtered = dishes.filter(
    (dish) =>
      (catFilter === ALL || dish.categoryId === catFilter) &&
      `${dish.name} ${dish.description} ${categoryName(dish)} ${dish.remarks}`
        .toLowerCase()
        .includes(query),
  );
  const soldOutCount = dishes.filter((dish) => !dish.isAvailable).length;

  const remove = useStaffChange('menu', (dish: Dish) =>
    request(`/menu/items/${dish.id}`, { method: 'DELETE' }),
  );
  const setStock = useSetStock();
  const onError = (error: Error) => onNotify(problemText(error));

  function handleDelete(dish: Dish) {
    if (!window.confirm(t('confirmRemove', { name: dish.name }))) return;
    remove.mutate(dish, {
      onSuccess: () => onNotify(t('removedDish', { name: dish.name })),
      onError,
    });
  }

  function handleToggleStock(dish: Dish) {
    setStock.mutate({ id: dish.id, isAvailable: !dish.isAvailable }, {
      onSuccess: () =>
        onNotify(t(dish.isAvailable ? 'nowSoldOut' : 'nowInStock', { name: dish.name })),
      onError,
    });
  }

  return (
    <section className="space-y-4">
      {/* Top Action Strip */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[#E8DFD2] bg-white p-4">
        <div>
          <h2 className="font-display text-xl font-semibold text-[#1F1916]">
            {t('menuManager')}
          </h2>
          <p className="text-[12px] text-[#6B5E54]">
            {t('menuSummary', { count: dishes.length, soldOut: soldOutCount })}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {canEdit && (
            <button
              type="button"
              onClick={() => setOptionsOpen(true)}
              className="inline-flex items-center gap-1.5 rounded-full border border-[#DDD1C0] bg-white px-4 py-2 text-[12px] font-semibold text-[#1F1916] hover:border-[#C2532B]/50"
            >
              <ListChecks className="h-4 w-4" />
              {kitchen('options')}
            </button>
          )}
          {canEdit && (
            <button
              type="button"
              onClick={() => setEditing(null)}
              className="inline-flex items-center gap-1.5 rounded-full bg-[#C2532B] px-4 py-2 text-[12px] font-semibold text-white shadow-sm hover:bg-[#A4421F]"
            >
              <Plus className="h-4 w-4" />
              {t('addFood')}
            </button>
          )}
        </div>
      </div>

      {/* Filter & Search Bar */}
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-wrap gap-1.5">
          {[{ id: ALL, name: t('all') }, ...categories].map(({ id, name }) => (
            <button
              key={id}
              type="button"
              onClick={() => setCatFilter(id)}
              className={`rounded-full px-3 py-1.5 text-[12px] font-semibold transition ${
                catFilter === id
                  ? 'bg-[#1F1916] text-white'
                  : 'border border-[#E6DDD0] bg-white text-[#5D5148] hover:border-[#C2532B]/40'
              }`}
            >
              {name}
            </button>
          ))}
        </div>

        <div className="relative sm:w-72">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[#8C7E72]" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            aria-label={t('searchItems')}
            placeholder={t('searchItems')}
            className="w-full rounded-full border border-[#E4D9CB] bg-white py-2 pl-9 pr-4 text-[12px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
          />
        </div>
      </div>

      {/* Dish List Grid */}
      <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2 xl:grid-cols-3">
        {filtered.map((item) => {
          const soldOut = !item.isAvailable;
          return (
            <article
              key={item.id}
              className={`flex gap-3.5 rounded-2xl border bg-white p-3.5 shadow-[0_1px_6px_rgba(31,25,22,0.03)] transition ${
                soldOut ? 'border-[#EBD0CC] bg-[#FDF9F8] opacity-85' : 'border-[#E8DFD2]'
              }`}
            >
              {/* Thumbnail */}
              <div
                className="relative h-22 w-22 shrink-0 overflow-hidden rounded-xl"
                style={tintStyle(item)}
              >
                {item.photoUrl ? (
                  <img
                    {...photoSources(item.photoUrl)}
                    sizes="88px"
                    loading="lazy"
                    alt={item.name}
                    className={`h-full w-full object-cover ${soldOut ? 'grayscale' : ''}`}
                  />
                ) : (
                  <div className="flex h-full w-full items-center justify-center text-[#5A4636]/70">
                    <UtensilsCrossed className="h-6 w-6 stroke-[1.5]" />
                  </div>
                )}
                {soldOut && (
                  <span className="absolute inset-x-0 bottom-0 bg-[#B42323]/90 py-0.5 text-center text-[9px] font-bold uppercase tracking-wide text-white">
                    {t('soldOut')}
                  </span>
                )}
              </div>

              {/* Info */}
              <div className="flex min-w-0 flex-1 flex-col">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <h3 className="truncate font-display text-[15px] font-semibold text-[#1F1916]">
                      {item.name}
                    </h3>
                    <p className="text-[11px] font-medium text-[#7D6E62]">
                      {categoryName(item)} · {t('minutes', { count: item.prepMinutes })}
                      {item.isTodaySpecial && (
                        <span className="ml-1.5 inline-flex items-center gap-0.5 text-[#C2532B]">
                          <Sparkles className="h-2.5 w-2.5" /> {t('special')}
                        </span>
                      )}
                    </p>
                  </div>
                  <span className="shrink-0 tabular-nums text-[14px] font-bold text-[#1F1916]">
                    {hasPrices(item)
                      ? guest('from', { price: formatSen(item.priceSen) })
                      : formatSen(item.priceSen)}
                  </span>
                </div>

                {item.remarks && (
                  <p className="mt-1 line-clamp-1 rounded-md bg-[#FFF5E6] px-2 py-0.5 text-[10px] font-medium text-[#8C5308]">
                    {item.remarks}
                  </p>
                )}

                {item.noteChips.length > 0 && (
                  <p className="mt-1 truncate text-[10px] text-[#8C7E72]">
                    {t('chips', { list: item.noteChips.join(', ') })}
                  </p>
                )}

                {/* Controls */}
                <div className="mt-auto flex flex-wrap items-center gap-1 pt-2.5 sm:gap-1.5">
                  <button
                    type="button"
                    onClick={() => handleToggleStock(item)}
                    className={`whitespace-nowrap rounded-lg border px-2 py-1 text-[11px] font-semibold transition ${
                      soldOut
                        ? 'border-[#C6DFCF] bg-[#E9F3EC] text-[#26593F]'
                        : 'border-[#F0CFCB] bg-[#FDF5F4] text-[#B42323]'
                    }`}
                  >
                    {t(soldOut ? 'markInStock' : 'markSoldOut')}
                  </button>
                  <button
                    type="button"
                    onClick={() => setCounting(item)}
                    aria-label={kitchen('portionsTitle', { name: item.name })}
                    title={kitchen('portions')}
                    className="inline-flex items-center gap-0.5 rounded-lg border border-[#DDD1C0] bg-white px-1.5 py-1 tabular-nums text-[11px] font-semibold text-[#3B312A] hover:bg-[#F2ECE1]"
                  >
                    <Hash className="h-3 w-3" />
                    <span className="sr-only">{kitchen('portions')}</span>
                    {item.portionsLeft}
                  </button>
                  {canEdit && (
                    <>
                      <button
                        type="button"
                        onClick={() => setEditing(item)}
                        className="inline-flex items-center gap-1 rounded-lg border border-[#DDD1C0] bg-white px-2 py-1 text-[11px] font-semibold text-[#3B312A] hover:bg-[#F2ECE1]"
                      >
                        <Pencil className="h-3 w-3" />
                        {t('edit')}
                      </button>
                      <button
                        type="button"
                        onClick={() => handleDelete(item)}
                        aria-label={t('deleteDish', { name: item.name })}
                        className="ml-auto rounded-lg p-1 text-[#9A8E83] hover:bg-[#FDECEC] hover:text-[#B42323]"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </>
                  )}
                </div>
              </div>
            </article>
          );
        })}
      </div>

      {/* Add/Edit Modal */}
      {counting && (
        <PortionsDialog dish={counting} onNotify={onNotify} onClose={() => setCounting(null)} />
      )}
      {optionsOpen && menu && (
        <OptionsDialog
          groups={menu.optionGroups}
          onNotify={onNotify}
          onClose={() => setOptionsOpen(false)}
        />
      )}
      {menu && editing !== undefined && (
        <DishEditorModal
          key={editing?.id ?? 'new'}
          dish={editing}
          menu={menu}
          onClose={() => setEditing(undefined)}
          onSaved={(name, wasEdit) => onNotify(t(wasEdit ? 'dishUpdated' : 'dishAdded', { name }))}
          onStale={() => {
            setEditing(undefined);
            onNotify(t('changedElsewhere'));
          }}
        />
      )}
    </section>
  );
}
