import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { Bell, ChefHat, QrCode, Settings, Volume2, VolumeX } from 'lucide-react';
import type { Round, RoundStatus } from '../../api/client';
import { useRush } from '../../api/kitchen';
import { usePrintingHealth, usePrintRound } from '../../api/printing';
import { useMenu, useOutlet } from '../../api/queries';
import { problemText, useBoard, useChangeRound, type RoundStep } from '../../api/staff';
import { useFloor } from '../../api/tables';
import { useTexts } from '../../i18n';
import { staffTexts, type StaffText } from '../../i18n/staff';
import { kitchenTexts } from '../../i18n/kitchen';
import { moneyTexts } from '../../i18n/money';
import { printingTexts } from '../../i18n/printing';
import { tableTexts } from '../../i18n/tables';
import { playNewOrderChime } from '../../shared/audioChime';
import { formatSen } from '../../shared/money';
import { useToast } from '../../shared/useToast';
import BillsPanel from '../bills/BillsPanel';
import MenuManagerPanel from '../menu-manager/MenuManagerPanel';
import PrintingBar from '../kitchen/PrintingBar';
import ServiceButton from '../kitchen/ServiceButton';
import ShiftPanel from '../shifts/ShiftPanel';
import ApprovalDialog from '../staff/ApprovalDialog';
import LiveBadge from '../staff/LiveBadge';
import { useMe } from '../staff/me';
import PersonButton from '../staff/PersonButton';
import FloorPanel from '../tables/FloorPanel';
import RequestBar from '../tables/RequestBar';
import TableQrModal from '../tables/TableQrModal';
import CancelOrderModal from './CancelOrderModal';
import OrderOverrideModal from './OrderOverrideModal';
import OrderTicket from './OrderTicket';

const BANNER_MS = 5_000;
const CLOCK_MS = 15_000;

type Tab = 'orders' | 'tables' | 'bills' | 'menu' | 'shift';
type Filter = 'active' | 'new' | 'preparing' | 'ready' | 'cancelled';
const FILTERS: { key: Filter; label: StaffText }[] = [
  { key: 'active', label: 'filterAll' },
  { key: 'new', label: 'filterNew' },
  { key: 'preparing', label: 'preparing' },
  { key: 'ready', label: 'readyCompleted' },
  { key: 'cancelled', label: 'cancelled' },
];

/** Which column shows each state. */
const COLUMN: Record<RoundStatus, Exclude<Filter, 'active'>> = {
  new: 'new',
  confirmed: 'preparing',
  preparing: 'preparing',
  ready: 'ready',
  served: 'ready',
  completed: 'ready',
  cancelled: 'cancelled',
};

const COLUMNS: {
  key: Exclude<Filter, 'active' | 'cancelled'>;
  title: StaffText;
  empty: StaffText;
  dot: string;
  count: string;
}[] = [
  {
    key: 'new',
    title: 'newOrders',
    empty: 'emptyNew',
    dot: 'bg-[#C2532B]',
    count: 'bg-[#F8EAE3] text-[#9E3E1D]',
  },
  {
    key: 'preparing',
    title: 'preparing',
    empty: 'emptyPreparing',
    dot: 'bg-[#C9821E]',
    count: 'bg-[#FFF1DF] text-[#9A5A0A]',
  },
  {
    key: 'ready',
    title: 'readyCompleted',
    empty: 'emptyReady',
    dot: 'bg-[#2F6449]',
    count: 'bg-[#E9F3EC] text-[#26593F]',
  },
];

/** Ready orders first, then the ones finished most recently. */
const readyFirst = (a: Round, b: Round) =>
  Number(b.status === 'ready') - Number(a.status === 'ready') ||
  b.updatedAt.localeCompare(a.updatedAt);

/** The newest order that arrived while the board was open. */
function useNewOrder(rounds: Round[] | undefined, onArrive: () => void) {
  const [arrived, setArrived] = useState<Round | null>(null);
  const seen = useRef<Set<string> | null>(null);
  useEffect(() => {
    if (!rounds) return;
    const before = seen.current;
    seen.current = new Set(rounds.map((round) => round.id));
    const fresh = before && rounds.find((round) => round.status === 'new' && !before.has(round.id));
    if (!fresh) return;
    setArrived(fresh);
    onArrive();
  }, [rounds, onArrive]);
  useEffect(() => {
    if (!arrived) return;
    const timer = setTimeout(() => setArrived(null), BANNER_MS);
    return () => clearTimeout(timer);
  }, [arrived]);
  return arrived;
}

export default function CounterPage() {
  const t = useTexts(staffTexts);
  const tables = useTexts(tableTexts);
  const kitchen = useTexts(kitchenTexts);
  const money = useTexts(moneyTexts);
  const { can } = useMe();
  const { data: outlet } = useOutlet();
  const { data: menu } = useMenu();
  const { data: board, isError, refetch } = useBoard();
  const { data: floor } = useFloor();
  const { changeRound, isPending: cancelling, waiting } = useChangeRound();
  const hasTablesTab = can('manage_tables');

  const [activeTab, setActiveTab] = useState<Tab>('orders');
  const tabs = (
    [
      { key: 'orders', label: t('liveOrders'), isShown: true },
      { key: 'tables', label: tables('tab'), isShown: hasTablesTab },
      { key: 'bills', label: money('billsTab'), isShown: can('take_payment') },
      { key: 'menu', label: t('menuManager'), isShown: can('edit_menu') || can('set_availability') },
      { key: 'shift', label: money('shiftTab'), isShown: can('manage_shift') },
    ] satisfies { key: Tab; label: string; isShown: boolean }[]
  ).filter(({ isShown }) => isShown);
  // Somebody with fewer rights may have taken over the device.
  const shown = tabs.some(({ key }) => key === activeTab) ? activeTab : 'orders';
  const [editingOrder, setEditingOrder] = useState<Round | null>(null);
  const [cancellingOrder, setCancellingOrder] = useState<Round | null>(null);
  const [toast, showToast] = useToast(2800);
  const [soundEnabled, setSoundEnabled] = useState(true);
  const [tableFilter, setTableFilter] = useState('all');
  const [statusFilter, setStatusFilter] = useState<Filter>('active');
  const [qrOpen, setQrOpen] = useState(false);
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    const timer = setInterval(() => setNowMs(Date.now()), CLOCK_MS);
    return () => clearInterval(timer);
  }, []);

  useEffect(() => {
    if (outlet) document.title = `${outlet.name} · Counter`;
  }, [outlet]);

  const handleArrival = useCallback(() => {
    if (soundEnabled) playNewOrderChime();
  }, [soundEnabled]);
  const flashNewOrder = useNewOrder(board?.rounds, handleArrival);

  const tableOptions = useMemo(
    () =>
      [...new Set(board?.rounds.map((round) => round.tableLabel))].sort((a, b) =>
        a.localeCompare(b, undefined, { numeric: true }),
      ),
    [board],
  );

  const columns = useMemo(() => {
    const groups: Record<Exclude<Filter, 'active'>, Round[]> = {
      new: [],
      preparing: [],
      ready: [],
      cancelled: [],
    };
    for (const round of board?.rounds ?? []) {
      const column = COLUMN[round.status];
      const wanted = statusFilter === 'active' || statusFilter === column;
      if (wanted && (tableFilter === 'all' || round.tableLabel === tableFilter)) {
        groups[column].push(round);
      }
    }
    groups.ready.sort(readyFirst);
    return groups;
  }, [board, tableFilter, statusFilter]);

  const handleAdvance = useCallback(
    (round: Round, step: RoundStep) =>
      changeRound({ round, step }, { onError: (error) => showToast(problemText(error)) }),
    [changeRound, showToast],
  );

  const { mutate: changeRush } = useRush();
  const handleRush = useCallback(
    (round: Round) => changeRush(round, { onError: (error) => showToast(problemText(error)) }),
    [changeRush, showToast],
  );

  const printing = useTexts(printingTexts);
  const { data: printers } = usePrintingHealth(can('reprint_ticket'));
  const { mutate: printRound } = usePrintRound();
  const handlePrint = useCallback(
    (round: Round) =>
      printRound(round.id, {
        onSuccess: () => showToast(printing('sent')),
        onError: (error) => showToast(problemText(error)),
      }),
    [printRound, printing, showToast],
  );

  function handleCancel(round: Round, reason: string) {
    changeRound(
      { round, reason },
      {
        onSuccess: () => {
          setCancellingOrder(null);
          showToast(t('cancelDone', { number: round.orderNumber }));
        },
        onError: (error) => {
          setCancellingOrder(null);
          showToast(problemText(error));
        },
      },
    );
  }

  const renderTickets = (rounds: Round[]) =>
    rounds.map((round) => (
      <OrderTicket
        key={round.id}
        order={round}
        nowMs={nowMs}
        onAdvance={handleAdvance}
        onCancel={setCancellingOrder}
        onEditOrder={setEditingOrder}
        onRush={handleRush}
        onPrint={printers?.isOn ? handlePrint : undefined}
      />
    ));

  return (
    <div className="min-h-screen bg-[#F6F2EB] text-[#1F1916]">
      {/* Header */}
      <header className="sticky top-0 z-30 border-b border-[#E5DBC9] bg-white/95 backdrop-blur-md">
        <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-3 px-4 py-3.5">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-2xl bg-[#1F1916] text-white">
              <ChefHat className="h-5 w-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h1 className="font-display text-xl font-semibold text-[#1F1916]">
                  {t('boardTitle')}
                </h1>
                <LiveBadge />
              </div>
              <p className="text-[12px] text-[#6B5E54]">
                {t('boardSubtitle', { name: outlet?.name ?? '' })}
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {/* View Switcher. What it offers depends on the role. */}
            <div className="inline-flex max-w-full overflow-x-auto rounded-full border border-[#E4D9CB] bg-[#F6F1E9] p-0.5 no-scrollbar">
              {tabs.map(({ key, label }) => (
                <button
                  key={key}
                  type="button"
                  onClick={() => setActiveTab(key)}
                  className={`shrink-0 rounded-full px-3 py-1 text-[12px] font-semibold transition ${
                    shown === key
                      ? 'bg-[#1F1916] text-white shadow-2xs'
                      : 'text-[#5D5148] hover:text-[#1F1916]'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            <ServiceButton onNotify={showToast} />
            {outlet?.kitchenUsesScreen && can('advance_round') && (
              <Link
                to="/kitchen"
                className="inline-flex items-center gap-1.5 rounded-full border border-[#DDD1C0] bg-white px-3 py-1.5 text-[12px] font-semibold text-[#1F1916] hover:border-[#C2532B]/50"
              >
                <ChefHat className="h-3.5 w-3.5" />
                {kitchen('open')}
              </Link>
            )}

            {/* Sound Alert Toggle */}
            <button
              type="button"
              onClick={() => {
                const next = !soundEnabled;
                setSoundEnabled(next);
                if (next) playNewOrderChime();
              }}
              className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-[12px] font-semibold transition ${
                soundEnabled
                  ? 'border-[#C6DFCF] bg-[#E9F3EC] text-[#26593F]'
                  : 'border-[#E6DDD0] bg-[#FAF7F2] text-[#7D6E62]'
              }`}
            >
              {soundEnabled ? (
                <Volume2 className="h-3.5 w-3.5" />
              ) : (
                <VolumeX className="h-3.5 w-3.5" />
              )}
              {t(soundEnabled ? 'chimeOn' : 'muted')}
            </button>

            {hasTablesTab && (
              <button
                type="button"
                onClick={() => setQrOpen(true)}
                className="inline-flex items-center gap-1.5 rounded-full border border-[#DDD1C0] bg-white px-3 py-1.5 text-[12px] font-semibold text-[#1F1916] hover:border-[#C2532B]/50"
              >
                <QrCode className="h-3.5 w-3.5" />
                {t('tableQrs')}
              </button>
            )}

            {can('manage_outlet') && (
              <Link
                to="/admin/settings"
                className="inline-flex items-center gap-1 rounded-full border border-[#DDD1C0] bg-white px-3 py-1.5 text-[12px] font-medium text-[#6B5E54] hover:text-[#1F1916]"
              >
                <Settings className="h-3.5 w-3.5" />
                {t('settings')}
              </Link>
            )}

            <PersonButton onNotify={showToast} />
          </div>
        </div>
      </header>

      <RequestBar requests={floor?.requests} onRing={handleArrival} onNotify={showToast} />
      <PrintingBar onNotify={showToast} />

      {/* Incoming Order Live Banner */}
      {flashNewOrder && (
        <div className="border-b border-[#F2C9B4] bg-[#FFF1E8]">
          <div className="mx-auto flex max-w-7xl items-center justify-between gap-2 px-4 py-2.5 text-[13px] font-semibold text-[#9E3E1D]">
            <span className="inline-flex items-center gap-2">
              <Bell className="h-4 w-4 animate-bounce" />
              {t('newOrder', {
                number: flashNewOrder.orderNumber,
                table: flashNewOrder.tableLabel,
                total: formatSen(flashNewOrder.totals.totalSen),
              })}
            </span>
            <span className="text-[11px] font-medium text-[#B05232]">
              {t(`source_${flashNewOrder.source}`)}
            </span>
          </div>
        </div>
      )}

      <main className="mx-auto max-w-7xl space-y-5 px-4 py-5">
        {shown === 'tables' && floor ? (
          <FloorPanel floor={floor} onNotify={showToast} />
        ) : shown === 'bills' ? (
          <BillsPanel onGoToShift={() => setActiveTab('shift')} onNotify={showToast} />
        ) : shown === 'shift' ? (
          <ShiftPanel onNotify={showToast} />
        ) : shown === 'menu' ? (
          <MenuManagerPanel menu={menu} onNotify={showToast} />
        ) : !board && isError ? (
          <div className="rounded-3xl border border-dashed border-[#DDD1C0] bg-white px-6 py-14 text-center">
            <p className="font-display text-lg font-medium">{t('boardDown')}</p>
            <button
              type="button"
              onClick={() => void refetch()}
              className="mt-4 rounded-full bg-[#1F1916] px-5 py-2.5 text-[13px] font-semibold text-white"
            >
              {t('tryAgain')}
            </button>
          </div>
        ) : (
          <>
            {/* Daily Summary Strip */}
            <section className="grid grid-cols-2 gap-3 lg:grid-cols-4">
              <div className="rounded-2xl border border-[#E8DFD2] bg-white p-4">
                <p className="text-[12px] font-medium text-[#7D6E62]">{t('activeOrders')}</p>
                <p className="mt-1 tabular-nums font-display text-3xl font-semibold text-[#1F1916]">
                  {board?.figures.active ?? 0}
                </p>
              </div>
              <div className="rounded-2xl border border-[#ECC8B8] bg-[#FFF7F3] p-4">
                <p className="text-[12px] font-medium text-[#9E3E1D]">{t('waiting')}</p>
                <p className="mt-1 tabular-nums font-display text-3xl font-semibold text-[#C2532B]">
                  {board?.figures.waiting ?? 0}
                </p>
              </div>
              <div className="rounded-2xl border border-[#E8DFD2] bg-white p-4">
                <p className="text-[12px] font-medium text-[#7D6E62]">{t('completedToday')}</p>
                <p className="mt-1 tabular-nums font-display text-3xl font-semibold text-[#2F6449]">
                  {board?.figures.served ?? 0}
                </p>
              </div>
              <div className="rounded-2xl border border-[#E8DFD2] bg-white p-4">
                <p className="text-[12px] font-medium text-[#7D6E62]">{t('netSales')}</p>
                <p className="mt-1 tabular-nums font-display text-3xl font-semibold text-[#1F1916]">
                  {formatSen(board?.figures.netSalesSen ?? 0)}
                </p>
              </div>
            </section>

            {/* Filter Bar */}
            <section className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[#E8DFD2] bg-white px-4 py-3">
              <div className="flex flex-wrap items-center gap-1.5">
                {FILTERS.map((item) => (
                  <button
                    key={item.key}
                    type="button"
                    onClick={() => setStatusFilter(item.key)}
                    className={`rounded-full px-3 py-1 text-[12px] font-semibold transition ${
                      statusFilter === item.key
                        ? 'bg-[#1F1916] text-white'
                        : 'bg-[#F5EFE6] text-[#5D5148] hover:bg-[#EAE1D4]'
                    }`}
                  >
                    {t(item.label)}
                  </button>
                ))}
              </div>

              <div className="flex items-center gap-2">
                <label htmlFor="table-filter" className="text-[12px] font-medium text-[#6B5E54]">
                  {t('tableFilter')}
                </label>
                <select
                  id="table-filter"
                  value={tableFilter}
                  onChange={(e) => setTableFilter(e.target.value)}
                  className="rounded-full border border-[#DDD1C0] bg-[#FAF7F2] px-3 py-1 text-[12px] font-semibold text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
                >
                  <option value="all">{t('allTables')}</option>
                  {tableOptions.map((table) => (
                    <option key={table} value={table}>
                      {t('table', { table })}
                    </option>
                  ))}
                </select>
              </div>
            </section>

            {/* Cancelled Filter View */}
            {statusFilter === 'cancelled' ? (
              <section className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
                {columns.cancelled.length === 0 ? (
                  <div className="col-span-full rounded-2xl border border-dashed border-[#DDD1C0] bg-white py-12 text-center text-[13px] text-[#7D6E62]">
                    {t('noCancelled')}
                  </div>
                ) : (
                  renderTickets(columns.cancelled)
                )}
              </section>
            ) : (
              /* 3-Column Live Kanban Board */
              <section className="grid grid-cols-1 gap-5 lg:grid-cols-3">
                {COLUMNS.map(({ key, title, empty, dot, count }) => (
                  <div
                    key={key}
                    className="flex flex-col rounded-3xl border border-[#E8DFD2] bg-[#FAF6F0] p-3.5"
                  >
                    <div className="mb-3 flex items-center justify-between px-1">
                      <div className="flex items-center gap-2">
                        <span className={`h-2.5 w-2.5 rounded-full ${dot}`} />
                        <h2 className="text-[14px] font-bold text-[#1F1916]">{t(title)}</h2>
                      </div>
                      <span
                        className={`rounded-full px-2.5 py-0.5 tabular-nums text-[12px] font-bold ${count}`}
                      >
                        {columns[key].length}
                      </span>
                    </div>
                    <div className="space-y-3">
                      {columns[key].length === 0 ? (
                        <p className="rounded-2xl border border-dashed border-[#E2D6C5] bg-white/50 py-10 text-center text-[12px] text-[#8C7E72]">
                          {t(empty)}
                        </p>
                      ) : (
                        renderTickets(columns[key])
                      )}
                    </div>
                  </div>
                ))}
              </section>
            )}
          </>
        )}
      </main>

      {/* Subtle Toast Notification */}
      {toast && (
        <div className="pointer-events-none fixed left-1/2 top-20 z-50 -translate-x-1/2">
          <div className="animate-slide-up rounded-full bg-[#1F1916] px-4 py-2 text-[12px] font-semibold text-white shadow-lg">
            {toast}
          </div>
        </div>
      )}

      {editingOrder && menu && (
        <OrderOverrideModal
          order={editingOrder}
          menu={menu}
          outlet={outlet}
          onClose={() => setEditingOrder(null)}
          onSaved={(updated, accepted) =>
            showToast(
              t(accepted ? 'updatedAccepted' : 'updated', {
                number: updated.orderNumber,
                table: updated.tableLabel,
              }),
            )
          }
          onStale={() => {
            setEditingOrder(null);
            showToast(t('changedElsewhere'));
          }}
        />
      )}

      {cancellingOrder && (
        <CancelOrderModal
          order={cancellingOrder}
          busy={cancelling}
          onClose={() => setCancellingOrder(null)}
          onConfirm={(reason) => handleCancel(cancellingOrder, reason)}
        />
      )}

      {waiting && <ApprovalDialog waiting={waiting} />}

      {qrOpen && floor && (
        <TableQrModal
          floor={floor}
          outletName={outlet?.name ?? ''}
          onNotify={showToast}
          onClose={() => setQrOpen(false)}
        />
      )}
    </div>
  );
}
