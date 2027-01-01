import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { CloudRain, Flame, Leaf, Moon, ReceiptText, Search, ShieldCheck, Sun, X } from 'lucide-react';
import { ApiProblem, NetworkProblem, type AddedItem, type BasketLine, type Dish, type Mood, type RemovedItem, type RequestKind, type Seat, type UnavailableDish, type Wanted } from '../../api/client';
import { useAskFor, useMenu, useNickname, useOrderAgain, useOutlet, useRemoveSoldOut, useSeat, useSendOrder, useTableOrders } from '../../api/queries';
import { useLiveStatus, useLiveUpdates } from '../../app/live';
import { guestTexts } from '../../i18n/guest';
import { LANGUAGES, useLanguage, useTexts } from '../../i18n';
import { describe, firstWanted, needsChoice, priceOf } from '../../shared/choices';
import { matchesHalalFilter } from '../../shared/dish';
import { lineNames, localMenu } from '../../shared/localMenu';
import { previewTotals } from '../../shared/money';
import { readJson, writeJson } from '../../shared/storage';
import { useLater } from '../../shared/useLater';
import { useToast } from '../../shared/useToast';
import { keyFor, sendEdits, useUnsent } from '../basket/basketStore';
import BasketBar from '../basket/BasketBar';
import { useBasket } from '../basket/useBasket';
import OrderTracker from '../order-tracker/OrderTracker';
import AskStaff from './AskStaff';
import MenuCard from './MenuCard';
import Notice from './Notice';
import SpotlightStrip from './SpotlightStrip';
import { useMenuWeather, type WeatherChoice } from './weather';

const loadAiWaiter = () => import('../ai-waiter/AiWaiterDrawer');
const loadCartDrawer = () => import('../basket/CartDrawer');
const loadBillSheet = () => import('./BillSheet');
const loadCustomizeSheet = () => import('../basket/CustomizeItemSheet');

const DIETARY_PILLS = [
  { key: 'spicy', label: 'dietSpicy', icon: Flame },
  { key: 'vegetarian', label: 'dietVeg', icon: Leaf },
  { key: 'halal', label: 'dietHalal', icon: ShieldCheck },
] as const;
type Diet = (typeof DIETARY_PILLS)[number]['key'];

const DIET_RULES: Record<Diet, (dish: Dish) => boolean> = {
  spicy: (dish) => dish.tags.includes('Spicy'),
  vegetarian: (dish) => dish.tags.includes('Vegetarian'),
  // Only what staff recorded. A dish nobody has recorded never matches.
  halal: matchesHalalFilter,
};

/** The three fixed pills. The rest are the owner's own categories. */
const ALL = 'all';
const BEST = 'best';
const SPECIALS = 'specials';

const WEATHER_OPTIONS: WeatherChoice[] = ['live', 'hot', 'rainy', 'evening'];
const REFUSED: Record<string, 'notEnoughToast' | 'chooseAgainToast'> = {
  not_enough: 'notEnoughToast',
  choose_again: 'chooseAgainToast',
};
const DISMISSED = 'kopi-dismissed-rounds';

function WeatherMoodIcon({ mood }: { mood: Mood }) {
  const className = 'h-3.5 w-3.5';
  if (mood === 'rainy') return <CloudRain className={`${className} text-[#3B6B8A]`} />;
  if (mood === 'evening') return <Moon className={`${className} text-[#6D5687]`} />;
  return <Sun className={`${className} text-[#C9821E]`} />;
}

/** A short buzz. Phones without it do nothing. */
const vibrateLight = () => void navigator.vibrate?.(12);

const searchText = (dish: Dish, category: string) =>
  [dish.name, dish.description, category, dish.remarks, ...dish.tags, ...dish.aliases]
    .join(' ')
    .toLowerCase();

/** Orders need a table, so this shows the menu only to a phone that has one. */
export default function MenuPage() {
  const client = useQueryClient();
  const { data: seat, error, refetch } = useSeat();
  useLiveUpdates(client, { closeWhenHidden: true, ready: seat !== undefined });
  // A lost connection keeps the menu on screen. A closed table does not.
  if (error && (!seat || error instanceof ApiProblem)) {
    return <Notice error={error} onRetry={() => void refetch()} />;
  }
  if (!seat) return <div aria-busy="true" className="min-h-screen bg-cream" />;
  return <TableMenu seat={seat} />;
}

function TableMenu({ seat }: { seat: Seat }) {
  const { tableLabel, myGuestId } = seat;
  const client = useQueryClient();
  const t = useTexts(guestTexts);
  const { language, choose } = useLanguage();
  const offline = useLiveStatus((state) => state.status === 'offline');

  const { data: outlet } = useOutlet();
  const menuQuery = useMenu();
  const { data: storedMenu } = menuQuery;
  const menu = useMemo(() => storedMenu && localMenu(storedMenu, language), [storedMenu, language]);
  const named = useMemo(() => lineNames(menu), [menu]);
  const dishes = useMemo(() => menu?.dishes ?? [], [menu]);
  const categories = useMemo(
    () => [
      { key: ALL, label: t('catAll') },
      { key: BEST, label: t('catBest') },
      { key: SPECIALS, label: t('catSpecials') },
      ...(menu?.categories ?? []).map(({ id, name }) => ({ key: id, label: name })),
    ],
    [menu, t],
  );

  const [activeCategory, setActiveCategory] = useState(ALL);
  const [activeDietary, setActiveDietary] = useState<Diet | null>(null);
  const [searchQuery, setSearchQuery] = useState('');

  const [toast, showToast] = useToast(2200);
  const namesOf = useCallback(
    (dishes: UnavailableDish[]) =>
      dishes.map(({ dishId, name }) => named({ dishId, name, choices: [] }).name).join(', '),
    [named],
  );
  const handleBasketProblem = useCallback(
    (problem: ApiProblem) => {
      if (problem.code === 'session_closed' || problem.code === 'no_guest') {
        void client.invalidateQueries({ queryKey: ['seat'] });
      } else if (problem.code === 'lines_unavailable') {
        void client.invalidateQueries({ queryKey: ['menu'] });
        const [first] = problem.lines;
        showToast(t(REFUSED[first?.reason ?? ''] ?? 'soldOutToast', { names: namesOf(problem.lines) }));
      } else if (problem.field === 'bill_issued') {
        showToast(t('billMade'));
      } else if (problem.code !== 'not_found') {
        // "Not found" means a friend has just sent that line. The tracker shows it.
        showToast(t('changeFailed'));
      }
    },
    [client, showToast, t, namesOf],
  );
  const { lines: basketLines, sums, actions } = useBasket(myGuestId, handleBasketProblem);
  const lines = useMemo(() => basketLines.map(named), [basketLines, named]);
  const { add, addOne, removeOne } = actions;
  const mine = useMemo(() => lines.filter((line) => line.isMine), [lines]);
  const whenSaved = useCallback(
    () => sendEdits(client, handleBasketProblem),
    [client, handleBasketProblem],
  );
  const [cartOpen, setCartOpen] = useState(false);
  const CartDrawer = useLater(loadCartDrawer);
  const AiWaiterDrawer = useLater(loadAiWaiter);
  const BillSheet = useLater(loadBillSheet);
  const [billOpen, setBillOpen] = useState(false);
  const CustomizeItemSheet = useLater(loadCustomizeSheet);
  const [customizing, setCustomizing] = useState<{ dish: Dish; fromAi: boolean } | null>(null);
  const customizeItem = customizing?.dish;

  const { data: rounds = [] } = useTableOrders();
  const [dismissed, setDismissed] = useState(() => readJson<string[]>(DISMISSED, []));
  const sendOrder = useSendOrder();
  const orderAgain = useOrderAgain();
  const removeSoldOut = useRemoveSoldOut();
  const askFor = useAskFor();
  const nickname = useNickname();

  const [weatherMenuOpen, setWeatherMenuOpen] = useState(false);
  const popoverRef = useRef<HTMLDivElement>(null);
  const [weatherChoice, setWeatherChoice] = useState<WeatherChoice>('live');
  const { live: liveWeather, active: activeWeather } = useMenuWeather(weatherChoice);

  useEffect(() => {
    if (outlet) document.title = `${outlet.name} · Menu`;
  }, [outlet]);

  useEffect(() => {
    if (!weatherMenuOpen) return;
    function onDocClick(e: MouseEvent) {
      if (!popoverRef.current?.contains(e.target as Node)) setWeatherMenuOpen(false);
    }
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  }, [weatherMenuOpen]);

  // Stable functions, so one tap redraws one card and not the whole menu.
  const addLine = useCallback(
    (dish: Dish, wanted: Wanted, quantity: number, note = '', fromAi = false) => {
      if (!menu) return;
      const [unitPriceSen, choices] = [priceOf(dish, wanted, menu), describe(dish, wanted, menu)];
      add({ dishId: dish.id, name: dish.name, unitPriceSen, wanted, choices, quantity, note, fromAi });
    },
    [add, menu],
  );
  const addOrChoose = useCallback(
    (dish: Dish, fromAi: boolean) => {
      vibrateLight();
      if (!menu) return;
      if (needsChoice(dish, menu)) setCustomizing({ dish, fromAi });
      else addLine(dish, firstWanted(dish, menu), 1, '', fromAi);
    },
    [menu, addLine],
  );
  const handleCustomize = useCallback((dish: Dish) => setCustomizing({ dish, fromAi: false }), []);
  const handleAdd = useCallback((dish: Dish) => addOrChoose(dish, false), [addOrChoose]);
  const handleIncrement = useCallback(
    (dishId: string) => {
      vibrateLight();
      addOne(dishId);
    },
    [addOne],
  );
  const handleDecrement = useCallback(
    (dishId: string) => {
      vibrateLight();
      removeOne(dishId);
    },
    [removeOne],
  );

  function handleSaveCustomization(
    dish: Dish,
    quantity: number,
    note: string,
    wanted: Wanted,
    separate: boolean,
  ) {
    if (!menu) return;
    vibrateLight();
    const line = mine.findLast((other) => other.dishId === dish.id);
    if (line && !separate) {
      const [unitPriceSen, choices] = [priceOf(dish, wanted, menu), describe(dish, wanted, menu)];
      actions.update(line.id, { quantity, note, wanted, unitPriceSen, choices });
      actions.tidy();
    } else addLine(dish, wanted, quantity, note, customizing?.fromAi);
  }

  function handleAddItemsFromAi(items: Pick<AddedItem, 'dishId' | 'quantity' | 'note'>[]) {
    vibrateLight();
    for (const { dishId, quantity, note } of items) {
      const dish = dishes.find((other) => other.id === dishId);
      if (dish && menu) addLine(dish, firstWanted(dish, menu), quantity, note, true);
    }
    const count = items.reduce((sum, item) => sum + item.quantity, 0);
    showToast(t(count === 1 ? 'addedToast' : 'addedToastMany', { count }));
  }

  function handleRemoveItemsFromAi(items: RemovedItem[]) {
    vibrateLight();
    for (const { lineId, quantity } of items) actions.remove(lineId, quantity);
    const count = items.reduce((sum, item) => sum + item.quantity, 0);
    showToast(t(count === 1 ? 'removedToast' : 'removedToastMany', { count }));
  }

  const quantities = useMemo(() => {
    const counts = new Map<string, number>();
    for (const line of mine) {
      counts.set(line.dishId, (counts.get(line.dishId) ?? 0) + line.quantity);
    }
    return counts;
  }, [mine]);
  const latestOf = (dishId: string) => mine.findLast((line) => line.dishId === dishId);

  const preview = (some: BasketLine[]) => {
    const taxClass = new Map(dishes.map((dish) => [dish.id, dish.taxClass]));
    return previewTotals(
      some
        .filter((line) => !line.problem)
        .map((line) => ({ ...line, taxClass: taxClass.get(line.dishId) ?? 'fnb' })),
      outlet,
    );
  };

  const totals = sums?.totals ?? preview(lines);

  async function handleSend(wanted: BasketLine[]) {
    if (wanted.length === 0 || sendOrder.isPending) return;
    // The server orders what it has saved, so it must have the latest taps.
    await whenSaved();
    if (Object.keys(useUnsent.getState().edits).length > 0) {
      showToast(t('noConnection'));
      return;
    }
    const lineIds = wanted.map((line) => line.id);
    sendOrder.mutate(
      { lineIds, sendKey: keyFor(lineIds) },
      {
        onSuccess: (round) => {
          vibrateLight();
          setCartOpen(false);
          showToast(t('sentToast', { number: round.orderNumber }));
          window.scrollTo({ top: 0, behavior: 'smooth' });
        },
        onError: (error) => {
          if (error instanceof NetworkProblem) showToast(t('noConnection'));
          else if (!(error instanceof ApiProblem)) showToast(t('sendFailed'));
          else if (error.code === 'basket_already_sent') {
            setCartOpen(false);
            showToast(t('alreadySent'));
          } else if (error.code === 'ordering_paused') {
            // The basket says so itself, once it knows.
            void client.invalidateQueries({ queryKey: ['outlet'] });
          } else if (error.status < 500 && error.code !== 'slow_down') handleBasketProblem(error);
          else showToast(t('sendFailed'));
        },
      },
    );
  }

  function handleOrderAgain(id: string) {
    if (orderAgain.isPending) return;
    vibrateLight();
    orderAgain.mutate(id, {
      onSuccess: ({ added, leftOut, newPrices }) => {
        const parts = [
          ...(added > 0 ? [t('againToast')] : []),
          ...(leftOut.length > 0 ? [t('againLeftOut', { names: namesOf(leftOut) })] : []),
          ...(newPrices.length > 0
            ? [t('againNewPrice', { names: newPrices.map(({ name }) => name).join(', ') })]
            : []),
        ];
        showToast(parts.join(' '));
        if (added > 0) setCartOpen(true);
      },
      onError: () => showToast(t('changeFailed')),
    });
  }

  function handleAsk(kind: RequestKind) {
    vibrateLight();
    askFor.mutate(kind, {
      onSuccess: () => {
        setWeatherMenuOpen(false);
        showToast(t('askedToast'));
      },
      onError: () => showToast(t('askFailed')),
    });
  }

  const trackedRounds = rounds.filter((round) => !dismissed.includes(round.id));
  function handleDismiss(id: string) {
    const next = [id, ...dismissed].slice(0, 50);
    setDismissed(next);
    writeJson(DISMISSED, next);
  }

  const spotlightItems = useMemo(
    () => dishes.filter((dish) => dish.isAvailable && (dish.isBestSeller || dish.isTodaySpecial)).slice(0, 6),
    [dishes],
  );

  const filteredItems = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();
    const names = new Map(menu?.categories.map(({ id, name }) => [id, name]));
    return dishes.filter((dish) => {
      if (activeCategory === BEST ? !dish.isBestSeller : activeCategory === SPECIALS && !dish.isTodaySpecial) return false;
      if (![ALL, BEST, SPECIALS].includes(activeCategory) && dish.categoryId !== activeCategory) return false;
      if (activeDietary && !DIET_RULES[activeDietary](dish)) return false;
      return !query || searchText(dish, names.get(dish.categoryId) ?? '').includes(query);
    });
  }, [menu, dishes, activeCategory, activeDietary, searchQuery]);

  const showSpotlight =
    activeCategory === ALL && !activeDietary && !searchQuery.trim() && spotlightItems.length > 0;

  return (
    <div className="min-h-screen bg-[#FAF7F2] pb-44 text-[#1F1916]">
      {/* Compact Zero-Friction Top Bar: Brand + Table # Pill + Single Weather Pill */}
      <header className="relative z-30 border-b border-[#EAE1D4] bg-[#FAF7F2]">
        <div className="mx-auto flex max-w-4xl items-center justify-between gap-2 px-4 py-3">
          <div className="flex min-w-0 items-center gap-2">
            <h1 className="truncate font-display text-[21px] font-semibold tracking-tight text-[#1F1916] sm:text-2xl">
              {outlet?.name ?? '\u00a0'}
            </h1>
            <span className="inline-flex shrink-0 items-center rounded-full border border-[#DFD2C0] bg-white px-2.5 py-0.5 text-[11px] font-bold text-[#3B312A] shadow-2xs">
              {t('table', { table: tableLabel })}
            </span>
          </div>

          {/* Single subtle weather/status pill (tapping opens quick switcher + QR + Counter link) */}
          <div ref={popoverRef} className="relative shrink-0">
            <button
              type="button"
              onClick={() => setWeatherMenuOpen((open) => !open)}
              aria-label={t('weatherButton')}
              className="inline-flex min-h-[36px] items-center gap-1.5 rounded-full border border-[#E6DDD0] bg-white px-3 text-[12px] font-semibold text-[#4D423A] shadow-2xs transition hover:border-[#C2532B]/40"
            >
              <WeatherMoodIcon mood={activeWeather.mood} />
              <span className="tabular-nums">{activeWeather.tempC}°C</span>
              <span className="hidden text-[#8C7E72] sm:inline">
                {activeWeather.condition}
              </span>
            </button>

            {weatherMenuOpen && (
              <div className="animate-slide-up absolute right-0 top-[44px] z-40 w-60 overflow-hidden rounded-2xl border border-[#E4D9CB] bg-white p-2 shadow-xl">
                <p className="px-2.5 pb-1 pt-1 text-[10px] font-bold uppercase tracking-wide text-[#8C7E72]">
                  {t('askTitle')}
                </p>
                <AskStaff requests={seat.requests} onAsk={handleAsk} />
                <button
                  type="button"
                  onClick={() => {
                    setWeatherMenuOpen(false);
                    setBillOpen(true);
                  }}
                  className="mb-1 flex min-h-[44px] w-full items-center justify-center gap-1.5 rounded-xl bg-espresso text-[12px] font-semibold text-white"
                >
                  <ReceiptText className="h-4 w-4" />
                  {t('viewBill')}
                </button>
                <div className="my-1.5 border-t border-[#EFE7DB]" />

                <p className="px-2.5 pb-1 pt-1 text-[10px] font-bold uppercase tracking-wide text-[#8C7E72]">
                  {t('weatherTitle')}
                </p>
                {WEATHER_OPTIONS.map((option) => {
                  const active = weatherChoice === option;
                  return (
                    <button
                      key={option}
                      type="button"
                      onClick={() => {
                        setWeatherChoice(option);
                        setWeatherMenuOpen(false);
                      }}
                      className={`flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-left text-[12px] font-medium transition ${
                        active
                          ? 'bg-[#FFF1EA] font-semibold text-[#A4421F]'
                          : 'text-[#3B312A] hover:bg-[#F5EFE6]'
                      }`}
                    >
                      <span>
                        {option === 'live'
                          ? t('weatherLive', { temp: liveWeather.tempC })
                          : t(`weather_${option}`)}
                      </span>
                      {active && <span className="h-1.5 w-1.5 rounded-full bg-[#C2532B]" />}
                    </button>
                  );
                })}

                <div className="my-1.5 border-t border-[#EFE7DB]" />

                <p className="px-2.5 pb-1 pt-1 text-[10px] font-bold uppercase tracking-wide text-[#8C7E72]">
                  {t('language')}
                </p>
                {LANGUAGES.map(({ code, label }) => {
                  const active = language === code;
                  return (
                    <button
                      key={code}
                      type="button"
                      lang={code}
                      aria-pressed={active}
                      onClick={() => {
                        choose(code);
                        setWeatherMenuOpen(false);
                      }}
                      className={`flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-left text-[12px] font-medium transition ${
                        active
                          ? 'bg-[#FFF1EA] font-semibold text-[#A4421F]'
                          : 'text-[#3B312A] hover:bg-[#F5EFE6]'
                      }`}
                    >
                      {label}
                      {active && <span className="h-1.5 w-1.5 rounded-full bg-[#C2532B]" />}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </header>

      {offline && (
        <p role="status" className="bg-espresso px-4 py-2 text-center text-[12px] font-semibold text-white">
          {t('offline')}
        </p>
      )}

      {/* Main Content Top (Live Order Tracker + Spotlight Strip) */}
      <div className="mx-auto max-w-4xl space-y-4 px-4 pt-4">
        {trackedRounds.length > 0 && (
          <OrderTracker
            orders={trackedRounds}
            onDismiss={handleDismiss}
            onOrderAgain={handleOrderAgain}
          />
        )}

        {showSpotlight && (
          <SpotlightStrip
            items={spotlightItems}
            quantities={quantities}
            onAdd={handleAdd}
            onIncrement={handleIncrement}
            onDecrement={handleDecrement}
          />
        )}
      </div>

      {/* Sticky Thumb-Zone Controls: Search + Dietary Filter Bar + 44px+ Category Pills */}
      <div className="sticky top-0 z-20 mt-4 border-y border-[#EAE1D4] bg-[#FAF7F2]/96 backdrop-blur-md">
        <div className="mx-auto max-w-4xl space-y-2.5 px-4 py-2.5">
          {/* Compact Search + Dietary Filter Bar */}
          <div className="flex items-center gap-2">
            <div className="relative min-w-0 flex-1">
              <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[#8C7E72]" />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder={t('searchPlaceholder')}
                className="min-h-[44px] w-full rounded-full border border-[#E4D9CB] bg-white pl-9 pr-8 text-[13px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:outline-none"
              />
              {searchQuery && (
                <button
                  type="button"
                  aria-label={t('clearSearch')}
                  onClick={() => setSearchQuery('')}
                  className="absolute right-2 top-1/2 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-full text-[#8C7E72] hover:bg-[#F2ECE1]"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>

          {/* Dietary Quick Filters */}
          <div className="flex gap-1.5 overflow-x-auto no-scrollbar">
            {DIETARY_PILLS.map((pill) => {
              const Icon = pill.icon;
              const active = activeDietary === pill.key;
              return (
                <button
                  key={pill.key}
                  type="button"
                  onClick={() => setActiveDietary(active ? null : pill.key)}
                  className={`inline-flex min-h-[36px] shrink-0 items-center gap-1 rounded-full border px-3 text-[12px] font-semibold transition active:scale-95 ${
                    active
                      ? 'border-[#1F1916] bg-[#1F1916] text-white'
                      : 'border-[#E6DDD0] bg-white text-[#52463E]'
                  }`}
                >
                  <Icon className="h-3.5 w-3.5" />
                  {t(pill.label)}
                </button>
              );
            })}
          </div>

          {/* Large 44px+ Thumb-Zone Category Pills */}
          <nav aria-label={t('categories')} className="-mx-4 flex gap-2 overflow-x-auto px-4 pb-0.5 no-scrollbar">
            {categories.map((cat) => {
              const active = activeCategory === cat.key;
              return (
                <button
                  key={cat.key}
                  type="button"
                  onClick={() => setActiveCategory(cat.key)}
                  className={`min-h-[44px] shrink-0 rounded-full px-4 text-[13px] font-bold transition active:scale-95 ${
                    active
                      ? 'bg-[#C2532B] text-white shadow-xs'
                      : 'border border-[#E4D9CB] bg-white text-[#4E433B] hover:border-[#D4C3AE]'
                  }`}
                >
                  {cat.label}
                </button>
              );
            })}
          </nav>
        </div>
      </div>

      {/* Main Horizontal Menu Feed */}
      <main className="mx-auto max-w-4xl px-4 pt-4">
        <div className="mb-3 flex items-baseline justify-between">
          <h2 className="font-display text-[18px] font-semibold text-[#1F1916]">
            {categories.find((c) => c.key === activeCategory)?.label}
          </h2>
          <span className="text-[12px] font-medium text-[#7D6E62]">
            {menu && t(filteredItems.length === 1 ? 'dish' : 'dishes', { count: filteredItems.length })}
          </span>
        </div>

        {!menu && menuQuery.isError ? (
          <div className="rounded-3xl border border-dashed border-line bg-white px-6 py-14 text-center">
            <p className="font-display text-lg font-medium text-espresso">{t('menuDown')}</p>
            <p className="mt-1 text-[13px] text-muted">{t('menuDownHint')}</p>
            <button
              type="button"
              onClick={() => void menuQuery.refetch()}
              className="mt-4 min-h-[44px] rounded-full bg-espresso px-5 text-[13px] font-semibold text-white"
            >
              {t('tryAgain')}
            </button>
          </div>
        ) : !menu ? (
          <div aria-busy="true" className="grid grid-cols-1 gap-3 md:grid-cols-2">
            {Array.from({ length: 6 }, (_, index) => (
              <div key={index} className="h-[162px] animate-pulse rounded-2xl border border-line bg-white p-3.5">
                <div className="h-[94px] w-[94px] rounded-xl bg-sand" />
              </div>
            ))}
          </div>
        ) : filteredItems.length === 0 ? (
          <div className="rounded-3xl border border-dashed border-[#DFD3C2] bg-white px-6 py-14 text-center">
            <p className="font-display text-lg font-medium text-[#1F1916]">
              {t('noDishes')}
            </p>
            <p className="mt-1 text-[13px] text-[#6B5E54]">
              {t(activeDietary === 'halal' ? 'noHalalHint' : 'noDishesHint')}
            </p>
            <button
              type="button"
              onClick={() => {
                setActiveCategory(ALL);
                setActiveDietary(null);
                setSearchQuery('');
              }}
              className="mt-4 min-h-[44px] rounded-full bg-[#1F1916] px-5 text-[13px] font-semibold text-white"
            >
              {t('showAll')}
            </button>
          </div>
        ) : (
          <>
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            {filteredItems.map((item) => (
              <MenuCard
                key={item.id}
                item={item}
                quantity={quantities.get(item.id) ?? 0}
                note={latestOf(item.id)?.note ?? ''}
                onAdd={handleAdd}
                onIncrement={handleIncrement}
                onDecrement={handleDecrement}
                onCustomize={handleCustomize}
              />
            ))}
          </div>
          {activeDietary === 'halal' && (
            <p className="mt-3 text-center text-[12px] text-muted">{t('noHalalHint')}</p>
          )}
          </>
        )}
      </main>

      {/* Brief non-blocking confirmation toast */}
      {toast && (
        <div className="pointer-events-none fixed left-1/2 top-16 z-50 -translate-x-1/2">
          <div className="animate-slide-up whitespace-nowrap rounded-full bg-[#1F1916] px-4 py-2 text-[12px] font-semibold text-white shadow-lg">
            {toast}
          </div>
        </div>
      )}

      {/* Secondary Customize / Add Note Bottom Sheet */}
      {customizeItem && menu && CustomizeItemSheet && (
        <CustomizeItemSheet
          key={customizeItem.id}
          item={customizeItem}
          book={menu}
          line={latestOf(customizeItem.id)}
          onClose={() => setCustomizing(null)}
          onSave={(quantity, note, wanted, separate) =>
            handleSaveCustomization(customizeItem, quantity, note, wanted, separate)
          }
        />
      )}

      {/* Unmistakable Bottom View Basket Bar & Drawer */}
      <BasketBar
        totalCount={lines.reduce((sum, line) => sum + line.quantity, 0)}
        totalSen={totals.totalSen}
        tableLabel={tableLabel}
        onOpen={() => setCartOpen(true)}
      />
      {cartOpen && CartDrawer && (
        <CartDrawer
          onClose={() => setCartOpen(false)}
          lines={lines}
          phones={seat.guests}
          myId={myGuestId}
          totals={totals}
          myTotals={sums?.myTotals ?? preview(mine)}
          serviceChargeBp={outlet?.serviceChargeBp ?? 0}
          wait={sums?.wait}
          isPaused={outlet?.service.mode === 'paused'}
          tableLabel={tableLabel}
          submitting={sendOrder.isPending}
          onChangeQuantity={(id, by) => {
            vibrateLight();
            actions.changeQuantity(id, by);
          }}
          onRemove={(id) => actions.remove(id)}
          onNoteChange={(id, note) => actions.update(id, { note })}
          onNoteDone={actions.tidy}
          onRemoveSoldOut={() => removeSoldOut.mutate()}
          onNickname={(name) => nickname.mutate(name)}
          onSend={(wanted) => void handleSend(wanted)}
        />
      )}

      {billOpen && BillSheet && (
        <BillSheet
          tableText={t('table', { table: tableLabel })}
          onAsk={() => {
            setBillOpen(false);
            handleAsk('bill');
          }}
          onClose={() => setBillOpen(false)}
        />
      )}

      {/* Floating AI Waiter Pill (anchored above View Basket bar) */}
      {AiWaiterDrawer && (
        <AiWaiterDrawer
          tableLabel={tableLabel}
          weather={activeWeather}
          chosenMood={weatherChoice === 'live' ? undefined : weatherChoice}
          dishes={dishes}
          basket={mine}
          whenSaved={whenSaved}
          onAddItems={handleAddItemsFromAi}
          onAddCard={(dish) => addOrChoose(dish, true)}
          onRemoveItems={handleRemoveItemsFromAi}
          onOpenCart={() => setCartOpen(true)}
        />
      )}
    </div>
  );
}
