import { useEffect, useRef, useState } from 'react';
import {
  AlertCircle,
  Check,
  CheckCircle2,
  CloudRain,
  MinusCircle,
  Moon,
  Plus,
  Send,
  Sparkles,
  Sun,
  UtensilsCrossed,
  X,
} from 'lucide-react';
import { formatRM } from '../data/menuItems.js';
import { askAiWaiter, getInitialAiStatus } from '../services/aiWaiterService.js';

const STARTER_CHIPS = [
  "What's popular today?",
  'Recommend for this weather',
  "Today's specials",
];

function WeatherIcon({ mood, className = 'h-3.5 w-3.5' }) {
  if (mood === 'rainy') return <CloudRain className={className} />;
  if (mood === 'evening') return <Moon className={className} />;
  return <Sun className={className} />;
}

function getWeatherBannerText(weather) {
  const place = weather.locationLabel?.replace(/\s*\(default\)/i, '') || 'Samarahan';
  if (weather.mood === 'rainy') {
    return `${weather.condition} & ${weather.tempC}°C in ${place} · great weather for hot broth & warm drinks`;
  }
  if (weather.mood === 'hot') {
    return `${weather.condition} & ${weather.tempC}°C in ${place} · great weather for iced drinks & light bites`;
  }
  return `${weather.condition} & ${weather.tempC}°C in ${place} · great weather for comfort mains & desserts`;
}

function MiniDishCard({ item, qtyInCart, onQuickAdd }) {
  const [imgErr, setImgErr] = useState(false);

  return (
    <div className="flex items-center gap-2.5 rounded-2xl border border-[#EAE0D2] bg-white p-2 shadow-2xs">
      <div
        className={`flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-xl bg-gradient-to-br ${item.fallbackTint}`}
      >
        {item.image && !imgErr ? (
          <img
            src={item.image}
            alt={item.name}
            onError={() => setImgErr(true)}
            className="h-full w-full object-cover"
          />
        ) : (
          <UtensilsCrossed className="h-4 w-4 text-[#5A4636]/70" />
        )}
      </div>

      <div className="min-w-0 flex-1">
        <p className="truncate text-[12px] font-semibold text-[#1F1916]">
          {item.name}
        </p>
        <p className="tabular-nums text-[12px] font-bold text-[#6B5E54]">
          {formatRM(item.price)}
        </p>
      </div>

      <button
        type="button"
        onClick={() => onQuickAdd(item)}
        className={`inline-flex min-h-[36px] shrink-0 items-center gap-1 rounded-full px-3 text-[11px] font-bold transition active:scale-95 ${
          qtyInCart > 0
            ? 'border border-[#BBD9C6] bg-[#EEF7F1] text-[#26593F]'
            : 'bg-[#C2532B] text-white hover:bg-[#A4421F]'
        }`}
      >
        {qtyInCart > 0 ? (
          <>
            <Check className="h-3 w-3" />
            In Basket ({qtyInCart})
          </>
        ) : (
          <>
            <Plus className="h-3 w-3 stroke-[2.5]" />
            Add
          </>
        )}
      </button>
    </div>
  );
}

export default function AiWaiterDrawer({
  tableNumber,
  weather,
  menuItems = [],
  cartItems,
  onAddItemsFromAi,
  onRemoveItemsFromAi,
  onOpenCart,
}) {
  const [isOpen, setIsOpen] = useState(false);
  const [input, setInput] = useState('');
  const [loading, setLoading] = useState(false);
  const [aiStatus, setAiStatus] = useState(() => getInitialAiStatus());
  const [lastSuggestedIds, setLastSuggestedIds] = useState([]);
  const [messages, setMessages] = useState(() => [
    {
      id: 'welcome',
      role: 'assistant',
      text: `Hi Table ${tableNumber}! Ask what pairs with today's weather, or say "I want something spicy and a cold drink" and I'll handle your basket.`,
      addedItems: [],
      removedItems: [],
      suggestedItemIds: [],
    },
  ]);

  const scrollRef = useRef(null);
  const inputRef = useRef(null);

  useEffect(() => {
    if (isOpen && scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [messages, loading, isOpen]);

  useEffect(() => {
    if (isOpen) {
      setTimeout(() => inputRef.current?.focus(), 180);
    }
  }, [isOpen]);

  const getCartQty = (id) =>
    cartItems.find((c) => c.id === id)?.quantity || 0;

  async function sendMessage(rawText) {
    const trimmed = (rawText ?? input).trim();
    if (!trimmed || loading) return;

    const userMsg = {
      id: `u-${Date.now()}`,
      role: 'user',
      text: trimmed,
      addedItems: [],
      removedItems: [],
      suggestedItemIds: [],
    };

    const nextHistory = [...messages, userMsg];
    setMessages(nextHistory);
    setInput('');
    setLoading(true);

    try {
      const response = await askAiWaiter({
        userMessage: trimmed,
        history: nextHistory,
        tableNumber,
        weather,
        menuItems,
        cartItems,
        lastSuggestedIds,
      });

      if (response.mode) {
        setAiStatus(response.mode);
      }

      if (response.addedItems && response.addedItems.length > 0) {
        onAddItemsFromAi?.(response.addedItems);
      }
      if (response.removedItems && response.removedItems.length > 0) {
        onRemoveItemsFromAi?.(response.removedItems);
      }
      if (response.suggestedItemIds && response.suggestedItemIds.length > 0) {
        setLastSuggestedIds(response.suggestedItemIds);
      }

      setMessages((prev) => [
        ...prev,
        {
          id: `a-${Date.now()}`,
          role: 'assistant',
          text: response.text,
          addedItems: response.addedItems || [],
          removedItems: response.removedItems || [],
          suggestedItemIds: response.suggestedItemIds || [],
          mode: response.mode,
        },
      ]);
    } catch {
      setMessages((prev) => [
        ...prev,
        {
          id: `e-${Date.now()}`,
          role: 'assistant',
          text: "Had a quick hiccup — try asking again or tap any dish on the menu.",
          addedItems: [],
          removedItems: [],
          suggestedItemIds: [],
        },
      ]);
    } finally {
      setLoading(false);
    }
  }

  function handleMiniCardAdd(item) {
    onAddItemsFromAi([
      {
        menuItemId: item.id,
        name: item.name,
        unitPrice: item.price,
        quantity: 1,
        note: '',
      },
    ]);
  }

  return (
    <>
      {/* Floating AI Waiter Pill — anchored cleanly ABOVE sticky View Basket bar */}
      {!isOpen && (
        <div
          className="fixed right-4 z-40"
          style={{ bottom: 'max(86px, calc(env(safe-area-inset-bottom) + 78px))' }}
        >
          <button
            type="button"
            onClick={() => setIsOpen(true)}
            className="animate-pulse-soft flex min-h-[46px] items-center gap-2 rounded-full border border-white/20 bg-[#1F1916] px-4 text-white shadow-[0_10px_26px_rgba(31,25,22,0.32)] transition hover:bg-[#332924] active:scale-[0.96]"
          >
            <span className="flex h-6 w-6 items-center justify-center rounded-full bg-[#C2532B]">
              <Sparkles className="h-3.5 w-3.5 text-white" />
            </span>
            <span className="text-[13px] font-bold tracking-tight whitespace-nowrap">
              Ask AI Waiter
            </span>
          </button>
        </div>
      )}

      {/* Compact Bottom Sheet Drawer (65% viewport height) */}
      {isOpen && (
        <div className="fixed inset-0 z-50 flex items-end justify-center bg-[#1F1916]/40 backdrop-blur-[1px] sm:items-end sm:justify-end sm:p-5">
          <button
            type="button"
            aria-label="Close AI Waiter"
            onClick={() => setIsOpen(false)}
            className="absolute inset-0 cursor-default"
          />

          <aside className="animate-slide-up relative z-10 flex h-[65vh] min-h-[430px] w-full flex-col overflow-hidden rounded-t-3xl border border-[#E6DCD0] bg-[#FAF7F2] shadow-2xl sm:w-[410px] sm:rounded-3xl">
            {/* Compact Handle & Header */}
            <div className="border-b border-[#EAE1D4] bg-white px-4 pb-2.5 pt-2">
              <div className="mx-auto mb-2 h-1 w-10 rounded-full bg-[#E1D7C8] sm:hidden" />
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2.5">
                  <div className="flex h-8 w-8 items-center justify-center rounded-xl bg-[#C2532B] text-white">
                    <Sparkles className="h-4 w-4" />
                  </div>
                  <div>
                    <h2 className="font-display text-[16px] font-semibold leading-tight text-[#1F1916]">
                      AI Waiter
                    </h2>
                    <span className="text-[10px] font-semibold text-[#7D6E62]">
                      Table {tableNumber}
                      {aiStatus === 'gemini-live' || aiStatus === 'gemini-ready'
                        ? ' · Gemini 3.5 Live'
                        : ' · Demo Mode'}
                    </span>
                  </div>
                </div>

                <button
                  type="button"
                  onClick={() => setIsOpen(false)}
                  aria-label="Minimize AI Waiter"
                  className="flex h-9 w-9 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] hover:bg-[#E6DDD0]"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            </div>

            {/* Honest API Key / Demo Mode Indicator Banner */}
            {(aiStatus === 'missing-key' || aiStatus === 'invalid-key' || aiStatus === 'api-error') && (
              <div
                className={`flex items-center gap-1.5 border-b px-4 py-1.5 text-[11px] font-medium ${
                  aiStatus === 'invalid-key'
                    ? 'border-[#F2C7C7] bg-[#FDF4F4] text-[#B42323]'
                    : 'border-[#EEDAB6] bg-[#FFF8EB] text-[#84500B]'
                }`}
              >
                <AlertCircle className="h-3.5 w-3.5 shrink-0" />
                <span className="leading-snug">
                  {aiStatus === 'invalid-key'
                    ? 'Demo Mode (Invalid VITE_GEMINI_API_KEY in .env — check your key)'
                    : aiStatus === 'api-error'
                      ? 'Demo Mode (Gemini unreachable right now — using local fallback)'
                      : 'Demo Mode (Add VITE_GEMINI_API_KEY in .env for full AI)'}
                </span>
              </div>
            )}

            {/* Live Weather Context Banner */}
            <div className="flex items-center gap-2 border-b border-[#EFE3D0] bg-[#FFF8EB] px-4 py-2 text-[11px] font-medium text-[#7D4B07]">
              <WeatherIcon mood={weather.mood} className="h-3.5 w-3.5 shrink-0 text-[#C2532B]" />
              <span className="line-clamp-1">{getWeatherBannerText(weather)}</span>
            </div>

            {/* Starter Chips */}
            <div className="flex gap-1.5 overflow-x-auto border-b border-[#EFE7DB] bg-[#FDFBF7] px-4 py-2 no-scrollbar">
              {STARTER_CHIPS.map((chip) => (
                <button
                  key={chip}
                  type="button"
                  disabled={loading}
                  onClick={() => sendMessage(chip)}
                  className="min-h-[34px] shrink-0 rounded-full border border-[#E2D4C1] bg-white px-3 text-[12px] font-medium text-[#3B312A] transition hover:border-[#C2532B] hover:text-[#C2532B] disabled:opacity-50"
                >
                  {chip}
                </button>
              ))}
            </div>

            {/* Messages */}
            <div ref={scrollRef} className="flex-1 space-y-3 overflow-y-auto px-4 py-3">
              {messages.map((msg) => {
                const isUser = msg.role === 'user';
                const suggestedDishes = (msg.suggestedItemIds || [])
                  .map((id) => menuItems.find((m) => m.id === id))
                  .filter((d) => d && d.available !== false);

                return (
                  <div
                    key={msg.id}
                    className={`flex flex-col ${isUser ? 'items-end' : 'items-start'}`}
                  >
                    <div
                      className={`max-w-[88%] whitespace-pre-line rounded-2xl px-3.5 py-2.5 text-[13px] leading-relaxed shadow-2xs ${
                        isUser
                          ? 'rounded-br-md bg-[#1F1916] text-white'
                          : 'rounded-bl-md border border-[#EAE1D4] bg-white text-[#2C241E]'
                      }`}
                    >
                      {msg.text}
                    </div>

                    {/* Interactive Mini-Cards inside chat for 1-tap Add to Basket */}
                    {!isUser && suggestedDishes.length > 0 && msg.addedItems?.length === 0 && (
                      <div className="mt-2 w-full max-w-[92%] space-y-1.5">
                        {suggestedDishes.map((dish) => (
                          <MiniDishCard
                            key={`${msg.id}-${dish.id}`}
                            item={dish}
                            qtyInCart={getCartQty(dish.id)}
                            onQuickAdd={handleMiniCardAdd}
                          />
                        ))}
                      </div>
                    )}

                    {/* Auto-removed confirmation pills */}
                    {msg.removedItems?.length > 0 && (
                      <div className="mt-2 flex w-full max-w-[92%] flex-col gap-1.5">
                        {msg.removedItems.map((rem, i) => (
                          <div
                            key={`${msg.id}-rem-${i}`}
                            className="inline-flex items-center gap-2 rounded-xl border border-[#F0CFCB] bg-[#FDF5F4] px-3 py-1.5 text-[12px] font-medium text-[#9B2226]"
                          >
                            <MinusCircle className="h-3.5 w-3.5 shrink-0 text-[#B42323]" />
                            <span className="truncate">
                              Removed {rem.quantity}× {rem.name}
                            </span>
                            <span className="ml-auto shrink-0 tabular-nums text-[11px] font-semibold">
                              −{formatRM(rem.unitPrice * rem.quantity)}
                            </span>
                          </div>
                        ))}
                      </div>
                    )}

                    {/* Auto-added confirmation pills */}
                    {msg.addedItems?.length > 0 && (
                      <div className="mt-2 flex w-full max-w-[92%] flex-col gap-1.5">
                        {msg.addedItems.map((added, i) => (
                          <div
                            key={`${msg.id}-add-${i}`}
                            className="inline-flex items-center gap-2 rounded-xl border border-[#BBD9C6] bg-[#EEF7F1] px-3 py-1.5 text-[12px] font-medium text-[#21513A]"
                          >
                            <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-[#2F6449]" />
                            <span className="truncate">
                              Added {added.quantity}× {added.name}
                              {added.note ? ` · ${added.note}` : ''}
                            </span>
                            <span className="ml-auto shrink-0 tabular-nums text-[11px] font-semibold">
                              {formatRM(added.unitPrice * added.quantity)}
                            </span>
                          </div>
                        ))}
                        <button
                          type="button"
                          onClick={() => {
                            setIsOpen(false);
                            onOpenCart();
                          }}
                          className="self-start text-[12px] font-bold text-[#C2532B] underline-offset-2 hover:underline"
                        >
                          View basket &amp; send order →
                        </button>
                      </div>
                    )}
                  </div>
                );
              })}

              {loading && (
                <div className="flex items-start">
                  <div className="inline-flex items-center gap-1.5 rounded-2xl rounded-bl-md border border-[#EAE1D4] bg-white px-4 py-3">
                    <span className="h-1.5 w-1.5 animate-bounce rounded-full bg-[#C2532B] [animation-delay:-0.2s]" />
                    <span className="h-1.5 w-1.5 animate-bounce rounded-full bg-[#C2532B] [animation-delay:-0.1s]" />
                    <span className="h-1.5 w-1.5 animate-bounce rounded-full bg-[#C2532B]" />
                  </div>
                </div>
              )}
            </div>

            {/* Composer */}
            <form
              onSubmit={(e) => {
                e.preventDefault();
                sendMessage();
              }}
              className="pb-safe border-t border-[#EAE1D4] bg-white px-3 pt-2.5"
            >
              <div className="flex items-center gap-2 rounded-2xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-1 focus-within:border-[#C2532B] focus-within:bg-white">
                <input
                  ref={inputRef}
                  type="text"
                  value={input}
                  onChange={(e) => setInput(e.target.value)}
                  placeholder='Try "Something spicy and a cold drink"'
                  className="min-h-[40px] min-w-0 flex-1 bg-transparent text-[13px] text-[#1F1916] placeholder:text-[#9A8E83] focus:outline-none"
                />
                <button
                  type="submit"
                  disabled={!input.trim() || loading}
                  aria-label="Send message"
                  className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[#C2532B] text-white transition hover:bg-[#A4421F] disabled:opacity-40"
                >
                  <Send className="h-4 w-4" />
                </button>
              </div>
            </form>
          </aside>
        </div>
      )}
    </>
  );
}
