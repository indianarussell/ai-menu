import { useCallback, useEffect, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { ArrowLeft, ChefHat, Volume2, VolumeX } from 'lucide-react';
import type { Ticket } from '../../api/client';
import { useKitchen, useTicketStep, type TicketStep } from '../../api/kitchen';
import { useOutlet } from '../../api/queries';
import { problemText } from '../../api/staff';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { peopleTexts } from '../../i18n/people';
import { staffTexts } from '../../i18n/staff';
import { playNewOrderChime } from '../../shared/audioChime';
import { readJson, writeJson } from '../../shared/storage';
import { useToast } from '../../shared/useToast';
import LiveBadge from '../staff/LiveBadge';
import { useMe } from '../staff/me';
import PersonButton from '../staff/PersonButton';
import KitchenTicket from './KitchenTicket';
import PrintingBar from './PrintingBar';
import ServiceButton from './ServiceButton';

const CLOCK_MS = 15_000;
/** This device's station. It stays chosen after a refresh. */
const STATION = 'kopi-kitchen-station';
const ALL = 'all';
/** Dishes without a station of their own. */
const KITCHEN = 'kitchen';

const stationOf = (ticket: Ticket) => ticket.stationId ?? KITCHEN;

/** Rings when a ticket arrives for the station on this screen. */
function useArrival(tickets: Ticket[] | undefined, station: string, onArrive: () => void) {
  const seen = useRef<Set<string> | null>(null);
  useEffect(() => {
    if (!tickets) return;
    const before = seen.current;
    seen.current = new Set(tickets.map(({ id }) => id));
    const isNew = (ticket: Ticket) =>
      ticket.status === 'waiting' &&
      !before?.has(ticket.id) &&
      (station === ALL || stationOf(ticket) === station);
    if (before && tickets.some(isNew)) onArrive();
  }, [tickets, station, onArrive]);
}

export default function KitchenPage() {
  const t = useTexts(kitchenTexts);
  const staff = useTexts(staffTexts);
  const people = useTexts(peopleTexts);
  const { can } = useMe();
  const { data: outlet } = useOutlet();
  const mayCook = can('advance_round');
  const isOn = outlet?.kitchenUsesScreen === true;
  const { data: kitchen, isError, refetch } = useKitchen(mayCook && isOn);
  const { mutate } = useTicketStep();
  const [toast, notify] = useToast(2800);
  const [hasSound, setHasSound] = useState(true);
  const [chosen, setChosen] = useState(() => readJson<string>(STATION, ALL));
  const [nowMs, setNowMs] = useState(() => Date.now());

  const stations = kitchen?.stations ?? [];
  // A station that has been removed shows everything instead of nothing.
  const station = [KITCHEN, ...stations.map(({ id }) => id)].includes(chosen) ? chosen : ALL;
  const nameOf = (id: string) => stations.find((other) => other.id === id)?.name ?? t('kitchen');
  const tickets = kitchen?.tickets.filter(
    (ticket) => station === ALL || stationOf(ticket) === station,
  );

  useEffect(() => {
    const timer = setInterval(() => setNowMs(Date.now()), CLOCK_MS);
    return () => clearInterval(timer);
  }, []);
  useEffect(() => {
    if (outlet) document.title = `${outlet.name} · ${t('title')}`;
  }, [outlet, t]);

  const ring = useCallback(() => {
    if (hasSound) playNewOrderChime();
  }, [hasSound]);
  useArrival(kitchen?.tickets, station, ring);

  const handleStep = useCallback(
    (ticket: Ticket, step: TicketStep) =>
      mutate({ id: ticket.id, step }, { onError: (error) => notify(problemText(error)) }),
    [mutate, notify],
  );
  function handleStation(id: string) {
    setChosen(id);
    writeJson(STATION, id);
  }

  return (
    <div className="min-h-screen bg-[#F6F2EB] text-espresso">
      <header className="sticky top-0 z-30 border-b border-[#E5DBC9] bg-white/95 backdrop-blur-md">
        <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-3 px-4 py-3.5">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-2xl bg-espresso text-white">
              <ChefHat className="h-5 w-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h1 className="font-display text-xl font-semibold">{t('title')}</h1>
                <LiveBadge />
              </div>
              <p className="text-[12px] text-muted">{t('subtitle', { name: outlet?.name ?? '' })}</p>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <ServiceButton onNotify={notify} />
            <button
              type="button"
              onClick={() => {
                setHasSound(!hasSound);
                if (!hasSound) playNewOrderChime();
              }}
              className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-[12px] font-semibold ${
                hasSound
                  ? 'border-[#C6DFCF] bg-[#E9F3EC] text-[#26593F]'
                  : 'border-[#E6DDD0] bg-[#FAF7F2] text-[#7D6E62]'
              }`}
            >
              {hasSound ? <Volume2 className="h-3.5 w-3.5" /> : <VolumeX className="h-3.5 w-3.5" />}
              {staff(hasSound ? 'chimeOn' : 'muted')}
            </button>
            <Link
              to="/counter"
              className="inline-flex items-center gap-1.5 rounded-full border border-[#DDD1C0] bg-white px-3 py-1.5 text-[12px] font-semibold hover:border-terracotta/50"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              {staff('backToBoard')}
            </Link>
            <PersonButton onNotify={notify} />
          </div>
        </div>
      </header>

      <PrintingBar onNotify={notify} />

      <main className="mx-auto max-w-7xl space-y-5 px-4 py-5">
        {!mayCook ? (
          <Message title={people('notAllowed')} />
        ) : !outlet ? null : !isOn ? (
          <Message title={t('screenOff')} hint={t('screenOffHint')} />
        ) : !kitchen ? (
          isError && (
            <Message title={t('down')}>
              <button
                type="button"
                onClick={() => void refetch()}
                className="mt-4 rounded-full bg-espresso px-5 py-2.5 text-[13px] font-semibold text-white"
              >
                {staff('tryAgain')}
              </button>
            </Message>
          )
        ) : (
          <>
            {stations.length > 0 && (
              <nav aria-label={t('station')} className="flex flex-wrap gap-2">
                {[
                  { id: ALL, name: t('allStations') },
                  { id: KITCHEN, name: t('kitchen') },
                  ...stations,
                ].map(({ id, name }) => (
                  <button
                    key={id}
                    type="button"
                    aria-pressed={station === id}
                    onClick={() => handleStation(id)}
                    className={`min-h-[44px] rounded-full px-4 text-[14px] font-semibold transition ${
                      station === id
                        ? 'bg-espresso text-white'
                        : 'border border-[#E6DDD0] bg-white text-[#5D5148] hover:border-terracotta/40'
                    }`}
                  >
                    {name}
                  </button>
                ))}
              </nav>
            )}
            {tickets?.length === 0 ? (
              <Message title={t('empty')} />
            ) : (
              <section className="grid grid-cols-1 items-start gap-4 md:grid-cols-2 xl:grid-cols-3">
                {tickets?.map((ticket) => (
                  <KitchenTicket
                    key={ticket.id}
                    ticket={ticket}
                    station={station === ALL && stations.length > 0 ? nameOf(stationOf(ticket)) : null}
                    nowMs={nowMs}
                    onStep={handleStep}
                  />
                ))}
              </section>
            )}
          </>
        )}
      </main>

      {toast && (
        <div role="status" className="pointer-events-none fixed left-1/2 top-20 z-50 -translate-x-1/2">
          <div className="animate-slide-up rounded-full bg-espresso px-4 py-2 text-[12px] font-semibold text-white shadow-lg">
            {toast}
          </div>
        </div>
      )}
    </div>
  );
}

type MessageProps = { title: string; hint?: string; children?: React.ReactNode };

const Message = ({ title, hint, children }: MessageProps) => (
  <div className="rounded-3xl border border-dashed border-[#DDD1C0] bg-white px-6 py-14 text-center">
    <p className="font-display text-lg font-medium">{title}</p>
    {hint && <p className="mt-1 text-[13px] text-muted">{hint}</p>}
    {children}
  </div>
);
