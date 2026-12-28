import { useEffect, useMemo, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router-dom';
import {
  CloudRain,
  Flame,
  LayoutGrid,
  Leaf,
  Moon,
  QrCode,
  Search,
  ShieldCheck,
  Sun,
  X,
} from 'lucide-react';
import { subscribeMenu } from '../services/menuService.js';
import { createOrder, subscribeOrders } from '../services/orderService.js';
import {
  loadCart,
  loadTrackedOrderIds,
  reconcileCartWithMenu,
  saveCart,
  saveTrackedOrderIds,
} from '../services/cartService.js';
import { fetchLiveWeather, WEATHER_PRESETS } from '../services/weatherService.js';
import SpotlightStrip from '../components/SpotlightStrip.jsx';
import MenuCard from '../components/MenuCard.jsx';
import CustomizeItemSheet from '../components/CustomizeItemSheet.jsx';
import CartDrawer from '../components/CartDrawer.jsx';
import AiWaiterDrawer from '../components/AiWaiterDrawer.jsx';
import OrderTracker from '../components/OrderTracker.jsx';
import TableQrModal from '../components/TableQrModal.jsx';

const THUMB_CATEGORIES = [
  { key: 'All', label: 'All' },
  { key: 'Best Sellers', label: 'Best Sellers' },
  { key: "Today's Specials", label: 'Specials' },
  { key: 'Mains', label: 'Mains' },
  { key: 'Sides', label: 'Sides' },
  { key: 'Drinks', label: 'Drinks' },
  { key: 'Desserts', label: 'Desserts' },
];

const DIETARY_PILLS = [
  { key: 'Spicy', label: 'Spicy', icon: Flame },
  { key: 'Vegetarian', label: 'Veg', icon: Leaf },
  { key: 'Halal', label: 'Halal/No Pork', icon: ShieldCheck },
];

const WEATHER_OPTIONS = [
  { key: 'live', label: 'Live Weather' },
  { key: 'hot', label: 'Hot & Sunny 33°C' },
  { key: 'rainy', label: 'Rainy & Cool 24°C' },
  { key: 'evening', label: 'Evening Breeze 27°C' },
];

function WeatherMoodIcon({ mood, className = 'h-3.5 w-3.5' }) {
  if (mood === 'rainy') return <CloudRain className={`${className} text-[#3B6B8A]`} />;
  if (mood === 'evening') return <Moon className={`${className} text-[#6D5687]`} />;
  return <Sun className={`${className} text-[#C9821E]`} />;
}

function vibrateLight() {
  if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
    try {
      navigator.vibrate(12);
    } catch {
      // Ignore if unsupported
    }
  }
}

export default function MenuPage() {
  const [searchParams] = useSearchParams();
  const tableNumber = useMemo(() => {
    const raw = parseInt(searchParams.get('table') || '1', 10);
    return Number.isFinite(raw) && raw > 0 ? raw : 1;
  }, [searchParams]);

  const [menuItems, setMenuItems] = useState([]);
  const [activeCategory, setActiveCategory] = useState('All');
  const [activeDietary, setActiveDietary] = useState(null);
  const [searchQuery, setSearchQuery] = useState('');

  // Basket state (restored per-table so a refresh does not lose the order)
  const [cart, setCart] = useState(() => loadCart(tableNumber));
  const [cartOpen, setCartOpen] = useState(false);
  const [submitting, setSubmitting] = useState(false);

  // Secondary Customize / Add Note bottom sheet (only when tapped)
  const [customizeItem, setCustomizeItem] = useState(null);

  // Live submitted order tracking (also restored per-table across refreshes)
  const [trackedOrderIds, setTrackedOrderIds] = useState(() => loadTrackedOrderIds(tableNumber));
  const [allOrders, setAllOrders] = useState([]);

  // Compact weather/utilities popover + QR Modal
  const [weatherMenuOpen, setWeatherMenuOpen] = useState(false);
  const [qrOpen, setQrOpen] = useState(false);
  const popoverRef = useRef(null);

  const [liveWeather, setLiveWeather] = useState(WEATHER_PRESETS.hot);
  const [weatherOverride, setWeatherOverride] = useState('live');
  const activeWeather =
    weatherOverride === 'live' ? liveWeather : WEATHER_PRESETS[weatherOverride];

  const [toast, setToast] = useState(null);

  useEffect(() => {
    let active = true;
    fetchLiveWeather().then((data) => {
      if (active) setLiveWeather(data);
    });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    return subscribeOrders((orders) => setAllOrders(orders));
  }, []);

  useEffect(() => {
    return subscribeMenu((items) => setMenuItems(items));
  }, []);

  // Persist basket + tracked orders per table; reload them if the table
  // in the URL changes without a remount.
  const loadedTableRef = useRef(tableNumber);
  const cartRef = useRef(cart);
  cartRef.current = cart;

  useEffect(() => {
    if (loadedTableRef.current === tableNumber) return;
    loadedTableRef.current = tableNumber;
    setCart(loadCart(tableNumber));
    setTrackedOrderIds(loadTrackedOrderIds(tableNumber));
  }, [tableNumber]);

  useEffect(() => {
    if (loadedTableRef.current !== tableNumber) return;
    saveCart(tableNumber, cart);
  }, [cart, tableNumber]);

  useEffect(() => {
    saveTrackedOrderIds(tableNumber, trackedOrderIds);
  }, [trackedOrderIds, tableNumber]);

  // Revalidate the restored/live basket against the menu whenever it loads
  // or changes at the counter: drop sold-out/deleted dishes (with a toast)
  // and refresh stale names/prices so nobody is charged an old price.
  useEffect(() => {
    if (menuItems.length === 0) return;
    const { cart: nextCart, dropped } = reconcileCartWithMenu(cartRef.current, menuItems);
    const priceChanged = Object.values(nextCart).some((item) => {
      const prev = cartRef.current[item.id];
      return prev && (prev.price !== item.price || prev.name !== item.name || prev.available === false);
    });
    if (dropped.length === 0 && !priceChanged) return;
    setCart(nextCart);
    if (dropped.length > 0) {
      showToast(
        `${dropped.length} ${dropped.length === 1 ? 'item was' : 'items were'} removed from your basket — sold out or no longer on the menu`
      );
    }
    // Runs only when the menu itself changes, not on every basket edit.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [menuItems]);

  useEffect(() => {
    if (!weatherMenuOpen) return;
    function onDocClick(e) {
      if (popoverRef.current && !popoverRef.current.contains(e.target)) {
        setWeatherMenuOpen(false);
      }
    }
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  }, [weatherMenuOpen]);

  function showToast(msg) {
    setToast(msg);
    setTimeout(() => {
      setToast((prev) => (prev === msg ? null : prev));
    }, 2200);
  }

  // Instant frictionless + Add (no popup)
  function handleAdd(item) {
    vibrateLight();
    setCart((prev) => {
      const existing = prev[item.id];
      return {
        ...prev,
        [item.id]: {
          ...item,
          quantity: (existing?.quantity || 0) + 1,
          note: existing?.note || '',
          fromAi: existing?.fromAi || false,
        },
      };
    });
  }

  function handleIncrement(itemId) {
    vibrateLight();
    setCart((prev) => {
      const existing = prev[itemId];
      if (!existing) return prev;
      return {
        ...prev,
        [itemId]: { ...existing, quantity: existing.quantity + 1 },
      };
    });
  }

  function handleDecrement(itemId) {
    vibrateLight();
    setCart((prev) => {
      const existing = prev[itemId];
      if (!existing) return prev;
      if (existing.quantity <= 1) {
        const next = { ...prev };
        delete next[itemId];
        return next;
      }
      return {
        ...prev,
        [itemId]: { ...existing, quantity: existing.quantity - 1 },
      };
    });
  }

  function handleRemove(itemId) {
    setCart((prev) => {
      const next = { ...prev };
      delete next[itemId];
      return next;
    });
  }

  function handleNoteChange(itemId, note) {
    setCart((prev) => {
      const existing = prev[itemId];
      if (!existing) return prev;
      return {
        ...prev,
        [itemId]: { ...existing, note },
      };
    });
  }

  function handleSaveCustomization(item, qty, note) {
    vibrateLight();
    setCart((prev) => ({
      ...prev,
      [item.id]: {
        ...item,
        quantity: qty,
        note,
        fromAi: prev[item.id]?.fromAi || false,
      },
    }));
  }

  function handleAddItemsFromAi(addedItems) {
    vibrateLight();
    setCart((prev) => {
      const next = { ...prev };
      for (const entry of addedItems) {
        const menuItem = menuItems.find((m) => m.id === entry.menuItemId);
        if (!menuItem || menuItem.available === false) continue;
        const existing = next[menuItem.id];
        next[menuItem.id] = {
          ...menuItem,
          quantity: (existing?.quantity || 0) + entry.quantity,
          note: entry.note || existing?.note || '',
          fromAi: true,
        };
      }
      return next;
    });
    const totalAdded = addedItems.reduce((s, a) => s + a.quantity, 0);
    showToast(`Added ${totalAdded} ${totalAdded === 1 ? 'item' : 'items'} to basket`);
  }

  function handleRemoveItemsFromAi(removedItems) {
    vibrateLight();
    setCart((prev) => {
      const next = { ...prev };
      for (const entry of removedItems) {
        const existing = next[entry.menuItemId];
        if (!existing) continue;
        const remaining = existing.quantity - entry.quantity;
        if (remaining <= 0) {
          delete next[entry.menuItemId];
        } else {
          next[entry.menuItemId] = { ...existing, quantity: remaining };
        }
      }
      return next;
    });
    const totalRemoved = removedItems.reduce((s, r) => s + r.quantity, 0);
    showToast(`Removed ${totalRemoved} ${totalRemoved === 1 ? 'item' : 'items'} from basket`);
  }

  const cartItems = useMemo(() => Object.values(cart), [cart]);
  const hasAiItems = cartItems.some((item) => item.fromAi);

  async function handleSubmitOrder() {
    if (cartItems.length === 0 || submitting) return;
    setSubmitting(true);
    try {
      const created = await createOrder({
        tableNumber,
        items: cartItems.map((c) => ({
          menuItemId: c.id,
          name: c.name,
          unitPrice: c.price,
          quantity: c.quantity,
          note: c.note,
        })),
        source: hasAiItems ? 'AI Waiter Assisted' : 'QR Self-Order',
      });

      vibrateLight();
      setCart({});
      setCartOpen(false);
      setTrackedOrderIds((prev) => [created.orderId, ...prev]);
      showToast(`Order #${created.orderNumber} sent to kitchen!`);
      window.scrollTo({ top: 0, behavior: 'smooth' });
    } catch (err) {
      showToast(err.message || 'Could not send order. Please try again.');
    } finally {
      setSubmitting(false);
    }
  }

  const trackedOrders = useMemo(
    () =>
      trackedOrderIds
        .map((id) => allOrders.find((o) => o.orderId === id))
        .filter(Boolean),
    [trackedOrderIds, allOrders]
  );

  // Horizontal Spotlight Strip items (in-stock Best Sellers & Specials)
  const spotlightItems = useMemo(
    () =>
      menuItems
        .filter((i) => i.available !== false && (i.isBestSeller || i.isTodaySpecial))
        .slice(0, 6),
    [menuItems]
  );

  // Filtered Menu Items
  const filteredItems = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();
    return menuItems.filter((item) => {
      if (activeCategory === 'Best Sellers' && !item.isBestSeller) return false;
      if (activeCategory === "Today's Specials" && !item.isTodaySpecial) return false;
      if (
        !['All', 'Best Sellers', "Today's Specials"].includes(activeCategory) &&
        item.category !== activeCategory
      ) {
        return false;
      }

      if (activeDietary === 'Spicy' && !item.tags?.includes('Spicy')) return false;
      if (activeDietary === 'Vegetarian' && !item.tags?.includes('Vegetarian')) return false;
      if (activeDietary === 'Halal') {
        const hay = `${item.name} ${item.description}`.toLowerCase();
        if (/\b(pork|bacon|ham|lard|wine|alcohol)\b/.test(hay)) return false;
      }

      if (query) {
        const hay = `${item.name} ${item.description} ${item.category} ${item.addOnRemarks || ''} ${(item.tags || []).join(' ')} ${(item.aliases || []).join(' ')}`.toLowerCase();
        if (!hay.includes(query)) return false;
      }
      return true;
    });
  }, [menuItems, activeCategory, activeDietary, searchQuery]);

  const showSpotlight =
    activeCategory === 'All' && !activeDietary && !searchQuery.trim() && spotlightItems.length > 0;

  return (
    <div className="min-h-screen bg-[#FAF7F2] pb-44 text-[#1F1916]">
      {/* Compact Zero-Friction Top Bar: Brand + Table # Pill + Single Weather Pill */}
      <header className="relative z-30 border-b border-[#EAE1D4] bg-[#FAF7F2]">
        <div className="mx-auto flex max-w-4xl items-center justify-between gap-2 px-4 py-3">
          <div className="flex min-w-0 items-center gap-2">
            <h1 className="truncate font-display text-[21px] font-semibold tracking-tight text-[#1F1916] sm:text-2xl">
              Kopi &amp; Hearth
            </h1>
            <span className="inline-flex shrink-0 items-center rounded-full border border-[#DFD2C0] bg-white px-2.5 py-0.5 text-[11px] font-bold text-[#3B312A] shadow-2xs">
              Table {tableNumber}
            </span>
          </div>

          {/* Single subtle weather/status pill (tapping opens quick switcher + QR + Counter link) */}
          <div ref={popoverRef} className="relative shrink-0">
            <button
              type="button"
              onClick={() => setWeatherMenuOpen((open) => !open)}
              aria-label="Weather and quick menu options"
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
                  Weather Context (Demo)
                </p>
                {WEATHER_OPTIONS.map((opt) => {
                  const active = weatherOverride === opt.key;
                  return (
                    <button
                      key={opt.key}
                      type="button"
                      onClick={() => {
                        setWeatherOverride(opt.key);
                        setWeatherMenuOpen(false);
                      }}
                      className={`flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-left text-[12px] font-medium transition ${
                        active
                          ? 'bg-[#FFF1EA] font-semibold text-[#A4421F]'
                          : 'text-[#3B312A] hover:bg-[#F5EFE6]'
                      }`}
                    >
                      <span>
                        {opt.key === 'live'
                          ? `Live (${liveWeather.tempC}°C)`
                          : opt.label}
                      </span>
                      {active && <span className="h-1.5 w-1.5 rounded-full bg-[#C2532B]" />}
                    </button>
                  );
                })}

                <div className="my-1.5 border-t border-[#EFE7DB]" />

                <button
                  type="button"
                  onClick={() => {
                    setWeatherMenuOpen(false);
                    setQrOpen(true);
                  }}
                  className="flex w-full items-center gap-2 rounded-xl px-2.5 py-2 text-left text-[12px] font-semibold text-[#3B312A] hover:bg-[#F5EFE6]"
                >
                  <QrCode className="h-3.5 w-3.5 text-[#C2532B]" />
                  Table QR Links
                </button>
                <Link
                  to="/counter"
                  className="flex w-full items-center gap-2 rounded-xl px-2.5 py-2 text-left text-[12px] font-semibold text-[#3B312A] hover:bg-[#F5EFE6]"
                >
                  <LayoutGrid className="h-3.5 w-3.5 text-[#C2532B]" />
                  Counter Dashboard
                </Link>
              </div>
            )}
          </div>
        </div>
      </header>

      {/* Main Content Top (Live Order Tracker + Spotlight Strip) */}
      <div className="mx-auto max-w-4xl space-y-4 px-4 pt-4">
        {trackedOrders.length > 0 && (
          <OrderTracker
            orders={trackedOrders}
            onDismiss={(id) =>
              setTrackedOrderIds((prev) => prev.filter((item) => item !== id))
            }
          />
        )}

        {showSpotlight && (
          <SpotlightStrip
            items={spotlightItems}
            cart={cart}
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
                placeholder="Search menu..."
                className="min-h-[44px] w-full rounded-full border border-[#E4D9CB] bg-white pl-9 pr-8 text-[13px] text-[#1F1916] placeholder:text-[#9A8E83] focus:border-[#C2532B] focus:outline-none"
              />
              {searchQuery && (
                <button
                  type="button"
                  aria-label="Clear search"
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
                  {pill.label}
                </button>
              );
            })}
          </div>

          {/* Large 44px+ Thumb-Zone Category Pills */}
          <nav aria-label="Menu categories" className="-mx-4 flex gap-2 overflow-x-auto px-4 pb-0.5 no-scrollbar">
            {THUMB_CATEGORIES.map((cat) => {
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
            {THUMB_CATEGORIES.find((c) => c.key === activeCategory)?.label || 'Menu'}
          </h2>
          <span className="text-[12px] font-medium text-[#7D6E62]">
            {filteredItems.length} {filteredItems.length === 1 ? 'dish' : 'dishes'}
          </span>
        </div>

        {filteredItems.length === 0 ? (
          <div className="rounded-3xl border border-dashed border-[#DFD3C2] bg-white px-6 py-14 text-center">
            <p className="font-display text-lg font-medium text-[#1F1916]">
              No dishes match your filter
            </p>
            <p className="mt-1 text-[13px] text-[#6B5E54]">
              Try clearing your search or switching category.
            </p>
            <button
              type="button"
              onClick={() => {
                setActiveCategory('All');
                setActiveDietary(null);
                setSearchQuery('');
              }}
              className="mt-4 min-h-[44px] rounded-full bg-[#1F1916] px-5 text-[13px] font-semibold text-white"
            >
              Show All Dishes
            </button>
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            {filteredItems.map((item) => (
              <MenuCard
                key={item.id}
                item={item}
                quantity={cart[item.id]?.quantity || 0}
                note={cart[item.id]?.note || ''}
                onAdd={handleAdd}
                onIncrement={handleIncrement}
                onDecrement={handleDecrement}
                onCustomize={(dish) => setCustomizeItem(dish)}
              />
            ))}
          </div>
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
      {customizeItem && (
        <CustomizeItemSheet
          item={customizeItem}
          quantity={cart[customizeItem.id]?.quantity || 0}
          note={cart[customizeItem.id]?.note || ''}
          onClose={() => setCustomizeItem(null)}
          onSave={handleSaveCustomization}
        />
      )}

      {/* Unmistakable Bottom View Basket Bar & Drawer */}
      <CartDrawer
        isOpen={cartOpen}
        onOpen={() => setCartOpen(true)}
        onClose={() => setCartOpen(false)}
        cartItems={cartItems}
        tableNumber={tableNumber}
        hasAiItems={hasAiItems}
        submitting={submitting}
        onIncrement={handleIncrement}
        onDecrement={handleDecrement}
        onRemove={handleRemove}
        onNoteChange={handleNoteChange}
        onSubmitOrder={handleSubmitOrder}
      />

      {/* Floating AI Waiter Pill (anchored above View Basket bar) */}
      <AiWaiterDrawer
        tableNumber={tableNumber}
        weather={activeWeather}
        menuItems={menuItems}
        cartItems={cartItems}
        onAddItemsFromAi={handleAddItemsFromAi}
        onRemoveItemsFromAi={handleRemoveItemsFromAi}
        onOpenCart={() => setCartOpen(true)}
      />

      {/* Table QR Links Modal */}
      <TableQrModal
        isOpen={qrOpen}
        onClose={() => setQrOpen(false)}
        activeTable={tableNumber}
      />
    </div>
  );
}
