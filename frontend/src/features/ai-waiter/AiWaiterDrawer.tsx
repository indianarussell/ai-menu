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
import type { AddedItem, AiReply, BasketLine, Dish, Mood, RemovedItem } from '../../api/client';
import { ApiProblem } from '../../api/client';
import { guestTexts, type GuestText } from '../../i18n/guest';
import { useLanguage, useTexts } from '../../i18n';
import { hasPrices, photoSources, tintStyle } from '../../shared/dish';
import { formatSen } from '../../shared/money';
import { newId } from '../../shared/newId';
import { askWaiter } from './askWaiter';
import type { MenuWeather } from '../guest-menu/weather';

/** Shown in the diner's language, sent in English: the built-in rules read English. */
const STARTER_CHIPS: { text: GuestText; message: string }[] = [
  { text: 'aiChipPopular', message: "What's popular today?" },
  { text: 'aiChipWeather', message: 'Recommend for this weather' },
  { text: 'aiChipSpecials', message: "Today's specials" },
];

const BANNERS: Record<Mood, GuestText> = {
  rainy: 'aiWeatherRainy',
  hot: 'aiWeatherHot',
  evening: 'aiWeatherEvening',
};

type Message = {
  id: string;
  role: 'user' | 'assistant';
  /** The welcome is translated as it is shown, so it follows the language. */
  text: string | null;
  addedItems: AddedItem[];
  removedItems: RemovedItem[];
  suggestedItemIds: string[];
};

const message = (role: Message['role'], text: string | null, reply?: AiReply): Message => ({
  id: newId(),
  role,
  text,
  addedItems: reply?.addedItems ?? [],
  removedItems: reply?.removedItems ?? [],
  suggestedItemIds: reply?.suggestedItemIds ?? [],
});

function WeatherIcon({ mood, className }: { mood: Mood; className: string }) {
  if (mood === 'rainy') return <CloudRain className={className} />;
  if (mood === 'evening') return <Moon className={className} />;
  return <Sun className={className} />;
}

type MiniCardProps = { item: Dish; qtyInCart: number; onQuickAdd: (item: Dish) => void };

function MiniDishCard({ item, qtyInCart, onQuickAdd }: MiniCardProps) {
  const t = useTexts(guestTexts);
  const [imgErr, setImgErr] = useState(false);

  return (
    <div className="flex items-center gap-2.5 rounded-2xl border border-[#EAE0D2] bg-white p-2 shadow-2xs">
      <div
        className="flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-xl"
        style={tintStyle(item)}
      >
        {item.photoUrl && !imgErr ? (
          <img
            {...photoSources(item.photoUrl)}
            sizes="48px"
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
          {hasPrices(item) ? t('from', { price: formatSen(item.priceSen) }) : formatSen(item.priceSen)}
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
            {t('aiInBasket', { count: qtyInCart })}
          </>
        ) : (
          <>
            <Plus className="h-3 w-3 stroke-[2.5]" />
            {t('add')}
          </>
        )}
      </button>
    </div>
  );
}

type Props = {
  tableLabel: string;
  weather: MenuWeather;
  /** Set when the diner picked another weather in the menu. */
  chosenMood: Mood | undefined;
  dishes: Dish[];
  /** This phone's own lines. */
  basket: BasketLine[];
  /** Resolves when the server has the basket as it is on this screen. */
  whenSaved: () => Promise<void>;
  onAddItems: (items: Pick<AddedItem, 'dishId' | 'quantity' | 'note'>[]) => void;
  /** A card's button. Opens the choices when the dish has any. */
  onAddCard: (dish: Dish) => void;
  onRemoveItems: (items: RemovedItem[]) => void;
  onOpenCart: () => void;
};

export default function AiWaiterDrawer({
  tableLabel,
  weather,
  chosenMood,
  dishes,
  basket,
  whenSaved,
  onAddItems,
  onAddCard,
  onRemoveItems,
  onOpenCart,
}: Props) {
  const t = useTexts(guestTexts);
  const language = useLanguage((state) => state.language);
  const [isOpen, setIsOpen] = useState(false);
  const [input, setInput] = useState('');
  const [loading, setLoading] = useState(false);
  const [mode, setMode] = useState<AiReply['mode']>('live');
  const [messages, setMessages] = useState<Message[]>(() => [message('assistant', null)]);

  const scrollRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (isOpen && scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [messages, loading, isOpen]);

  useEffect(() => {
    if (!isOpen) return;
    const timer = setTimeout(() => inputRef.current?.focus(), 180);
    return () => clearTimeout(timer);
  }, [isOpen]);

  const getCartQty = (dishId: string) =>
    basket.reduce((sum, line) => sum + (line.dishId === dishId ? line.quantity : 0), 0);

  async function sendMessage(shown: string, sent = shown) {
    const trimmed = sent.trim();
    if (!trimmed || loading) return;
    setMessages((prev) => [...prev, message('user', shown.trim())]);
    setInput('');
    setLoading(true);
    try {
      await whenSaved();
      const reply = await askWaiter({ message: trimmed, mood: chosenMood ?? null, language });
      setMode(reply.mode);
      if (reply.addedItems.length > 0) onAddItems(reply.addedItems);
      if (reply.removedItems.length > 0) onRemoveItems(reply.removedItems);
      setMessages((prev) => [...prev, message('assistant', reply.text, reply)]);
    } catch (error) {
      const tooMany = error instanceof ApiProblem && error.code === 'slow_down';
      setMessages((prev) => [...prev, message('assistant', t(tooMany ? 'aiSlowDown' : 'aiTrouble'))]);
    } finally {
      setLoading(false);
    }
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
              {t('aiAsk')}
            </span>
          </button>
        </div>
      )}

      {/* Compact Bottom Sheet Drawer (65% viewport height) */}
      {isOpen && (
        <div className="fixed inset-0 z-50 flex items-end justify-center bg-[#1F1916]/40 backdrop-blur-[1px] sm:items-end sm:justify-end sm:p-5">
          <button
            type="button"
            aria-label={t('aiClose')}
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
                      {t('aiName')}
                    </h2>
                    <span className="text-[10px] font-semibold text-[#7D6E62]">
                      {t('table', { table: tableLabel })}
                    </span>
                  </div>
                </div>

                <button
                  type="button"
                  onClick={() => setIsOpen(false)}
                  aria-label={t('aiMinimize')}
                  className="flex h-9 w-9 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] hover:bg-[#E6DDD0]"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            </div>

            {mode === 'basic' && (
              <div className="flex items-center gap-1.5 border-b border-[#EEDAB6] bg-[#FFF8EB] px-4 py-1.5 text-[11px] font-medium text-[#84500B]">
                <AlertCircle className="h-3.5 w-3.5 shrink-0" />
                <span className="leading-snug">{t('aiSimple')}</span>
              </div>
            )}

            {/* Live Weather Context Banner */}
            <div className="flex items-center gap-2 border-b border-[#EFE3D0] bg-[#FFF8EB] px-4 py-2 text-[11px] font-medium text-[#7D4B07]">
              <WeatherIcon mood={weather.mood} className="h-3.5 w-3.5 shrink-0 text-[#C2532B]" />
              <span className="line-clamp-1">{t(BANNERS[weather.mood], {
                  condition: weather.condition,
                  temp: weather.tempC,
                  place: weather.locationLabel,
                })}</span>
            </div>

            {/* Starter Chips */}
            <div className="flex gap-1.5 overflow-x-auto border-b border-[#EFE7DB] bg-[#FDFBF7] px-4 py-2 no-scrollbar">
              {STARTER_CHIPS.map((chip) => (
                <button
                  key={chip.text}
                  type="button"
                  disabled={loading}
                  onClick={() => sendMessage(t(chip.text), chip.message)}
                  className="min-h-[34px] shrink-0 rounded-full border border-[#E2D4C1] bg-white px-3 text-[12px] font-medium text-[#3B312A] transition hover:border-[#C2532B] hover:text-[#C2532B] disabled:opacity-50"
                >
                  {t(chip.text)}
                </button>
              ))}
            </div>

            {/* Messages */}
            <div ref={scrollRef} className="flex-1 space-y-3 overflow-y-auto px-4 py-3">
              {messages.map((msg) => {
                const isUser = msg.role === 'user';
                const suggestedDishes = msg.suggestedItemIds
                  .map((id) => dishes.find((dish) => dish.id === id))
                  .filter((dish) => dish !== undefined)
                  .filter((dish) => dish.isAvailable);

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
                      {msg.text ?? t('aiWelcome', { table: tableLabel })}
                    </div>

                    {/* Interactive Mini-Cards inside chat for 1-tap Add to Basket */}
                    {!isUser && suggestedDishes.length > 0 && msg.addedItems.length === 0 && (
                      <div className="mt-2 w-full max-w-[92%] space-y-1.5">
                        {suggestedDishes.map((dish) => (
                          <MiniDishCard
                            key={`${msg.id}-${dish.id}`}
                            item={dish}
                            qtyInCart={getCartQty(dish.id)}
                            onQuickAdd={onAddCard}
                          />
                        ))}
                      </div>
                    )}

                    {/* Auto-removed confirmation pills */}
                    {msg.removedItems.length > 0 && (
                      <div className="mt-2 flex w-full max-w-[92%] flex-col gap-1.5">
                        {msg.removedItems.map((rem, i) => (
                          <div
                            key={`${msg.id}-rem-${i}`}
                            className="inline-flex items-center gap-2 rounded-xl border border-[#F0CFCB] bg-[#FDF5F4] px-3 py-1.5 text-[12px] font-medium text-[#9B2226]"
                          >
                            <MinusCircle className="h-3.5 w-3.5 shrink-0 text-[#B42323]" />
                            <span className="truncate">
                              {t('aiRemoved', { count: rem.quantity, name: rem.name })}
                            </span>
                            <span className="ml-auto shrink-0 tabular-nums text-[11px] font-semibold">
                              −{formatSen(rem.unitPriceSen * rem.quantity)}
                            </span>
                          </div>
                        ))}
                      </div>
                    )}

                    {/* Auto-added confirmation pills */}
                    {msg.addedItems.length > 0 && (
                      <div className="mt-2 flex w-full max-w-[92%] flex-col gap-1.5">
                        {msg.addedItems.map((added, i) => (
                          <div
                            key={`${msg.id}-add-${i}`}
                            className="inline-flex items-center gap-2 rounded-xl border border-[#BBD9C6] bg-[#EEF7F1] px-3 py-1.5 text-[12px] font-medium text-[#21513A]"
                          >
                            <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-[#2F6449]" />
                            <span className="truncate">
                              {t('aiAdded', { count: added.quantity, name: added.name })}
                              {added.note ? ` · ${added.note}` : ''}
                            </span>
                            <span className="ml-auto shrink-0 tabular-nums text-[11px] font-semibold">
                              {formatSen(added.unitPriceSen * added.quantity)}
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
                          {t('aiViewBasket')}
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
                void sendMessage(input);
              }}
              className="pb-safe border-t border-[#EAE1D4] bg-white px-3 pt-2.5"
            >
              <div className="flex items-center gap-2 rounded-2xl border border-[#E4D9CB] bg-[#FAF7F2] px-3 py-1 focus-within:border-[#C2532B] focus-within:bg-white">
                <input
                  ref={inputRef}
                  type="text"
                  value={input}
                  onChange={(e) => setInput(e.target.value)}
                  maxLength={500}
                  placeholder={t('aiPlaceholder')}
                  className="min-h-[40px] min-w-0 flex-1 bg-transparent text-[13px] text-[#1F1916] placeholder:text-[#9A8E83] focus:outline-none"
                />
                <button
                  type="submit"
                  disabled={!input.trim() || loading}
                  aria-label={t('aiSend')}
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
