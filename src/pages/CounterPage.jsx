import { useEffect, useMemo, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import {
  ArrowRight,
  Bell,
  BellRing,
  CheckCircle2,
  ChefHat,
  Clock,
  Pencil,
  QrCode,
  RotateCcw,
  Sparkles,
  UtensilsCrossed,
  Volume2,
  VolumeX,
  XCircle,
} from 'lucide-react';
import { formatRM } from '../data/menuItems.js';
import { subscribeMenu } from '../services/menuService.js';
import {
  cancelOrder,
  resetDemoOrders,
  subscribeOrders,
  updateOrderStatus,
} from '../services/orderService.js';
import { playNewOrderChime } from '../utils/audioChime.js';
import TableQrModal from '../components/TableQrModal.jsx';
import MenuManagerPanel from '../components/MenuManagerPanel.jsx';
import OrderOverrideModal from '../components/OrderOverrideModal.jsx';

function formatElapsed(isoString, nowMs) {
  const diffSec = Math.max(0, Math.floor((nowMs - new Date(isoString).getTime()) / 1000));
  if (diffSec < 60) return 'Just now';
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  return `${hrs}h ${mins % 60}m ago`;
}

function formatTime(isoString) {
  return new Date(isoString).toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
  });
}

function OrderTicket({ order, nowMs, onAdvance, onCancel, onEditOrder }) {
  const isAi = order.source === 'AI Waiter Assisted';
  const isCancelled = order.status === 'cancelled';
  const isCompleted = order.status === 'completed';

  const elapsedMins = Math.floor((nowMs - new Date(order.createdAt).getTime()) / 60000);
  const isUrgent = order.status === 'new' && elapsedMins >= 5;

  return (
    <article
      className={`animate-slide-in rounded-2xl border bg-white p-4 shadow-[0_2px_10px_rgba(31,25,22,0.04)] transition ${
        isUrgent
          ? 'border-[#DC6B42] ring-1 ring-[#DC6B42]/20'
          : order.status === 'ready'
            ? 'border-[#BBD9C6]'
            : 'border-[#E8DFD2]'
      } ${isCancelled || isCompleted ? 'opacity-80' : ''}`}
    >
      {/* Ticket Header */}
      <div className="flex items-start justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <span className="font-display text-lg font-semibold text-[#1F1916]">
            #{order.orderNumber}
          </span>
          <span className="inline-flex items-center rounded-full bg-[#1F1916] px-2.5 py-0.5 text-[11px] font-semibold text-white">
            Table {order.tableNumber}
          </span>
          {isCompleted && (
            <span className="rounded-full bg-[#E9F3EC] px-2 py-0.5 text-[10px] font-semibold text-[#26593F]">
              Paid
            </span>
          )}
          {isCancelled && (
            <span className="rounded-full bg-[#FDECEC] px-2 py-0.5 text-[10px] font-semibold text-[#B42323]">
              Cancelled
            </span>
          )}
        </div>

        <div className="text-right">
          <p className="inline-flex items-center gap-1 tabular-nums text-[11px] font-semibold text-[#6B5E54]">
            <Clock className={`h-3 w-3 ${isUrgent ? 'text-[#C2532B]' : 'text-[#9A8E83]'}`} />
            {formatElapsed(order.createdAt, nowMs)}
          </p>
          <p className="tabular-nums text-[10px] text-[#9A8E83]">{formatTime(order.createdAt)}</p>
        </div>
      </div>

      {/* Source Tag */}
      <div className="mt-2 flex flex-wrap items-center gap-1.5">
        <span
          className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-semibold ${
            isAi
              ? 'border-[#ECC8B8] bg-[#F8EAE3] text-[#9E3E1D]'
              : 'border-[#E6DDD0] bg-[#FAF7F2] text-[#5D5148]'
          }`}
        >
          {isAi ? <Sparkles className="h-2.5 w-2.5" /> : <QrCode className="h-2.5 w-2.5" />}
          {order.source}
        </span>
        {order.modifiedByCounter && (
          <span className="inline-flex items-center gap-1 rounded-full border border-[#F0D6A8] bg-[#FFF8EA] px-2 py-0.5 text-[10px] font-semibold text-[#84500B]">
            <Pencil className="h-2.5 w-2.5" />
            Edited by Counter
          </span>
        )}
      </div>

      {/* Counter Override Remark */}
      {order.counterNote && (
        <p className="mt-2 rounded-lg border border-[#F0D6A8] bg-[#FFF8EA] px-2.5 py-1.5 text-[11px] font-medium text-[#7D4B07]">
          Counter note: {order.counterNote}
        </p>
      )}

      {/* Itemized List */}
      <ul className="mt-3 space-y-2 border-y border-dashed border-[#EBE2D5] py-3">
        {order.items.map((item) => (
          <li key={item.lineId} className="text-[13px]">
            <div className="flex items-start justify-between gap-2">
              <span className="font-medium text-[#1F1916]">
                <span className="mr-1.5 inline-flex h-5 min-w-[20px] items-center justify-center rounded-md bg-[#F2ECE1] px-1 tabular-nums text-[11px] font-bold text-[#3B312A]">
                  {item.quantity}×
                </span>
                {item.name}
              </span>
              <span className="shrink-0 tabular-nums text-[12px] text-[#6B5E54]">
                {formatRM(item.lineTotal)}
              </span>
            </div>
            {item.swappedFrom && (
              <p className="ml-7 mt-0.5 text-[10px] font-medium text-[#8C5308]">
                Swapped from: {item.swappedFrom}
              </p>
            )}
            {item.note && (
              <p className="ml-7 mt-1 inline-block rounded-md bg-[#FFF5E6] px-2 py-0.5 text-[11px] font-medium text-[#8C5308]">
                Note: {item.note}
              </p>
            )}
          </li>
        ))}
      </ul>

      {/* Total Row */}
      <div className="mt-3 flex items-center justify-between text-[13px]">
        <span className="text-[#6B5E54]">
          Total <span className="text-[11px] text-[#9A8E83]">(incl. 6% SST)</span>
        </span>
        <span className="tabular-nums text-[15px] font-bold text-[#1F1916]">
          {formatRM(order.total)}
        </span>
      </div>

      {/* Action Buttons */}
      {!isCompleted && !isCancelled && (
        <div className="mt-3 space-y-2">
          <div className="flex items-center gap-2">
            {order.status === 'new' && (
              <button
                type="button"
                onClick={() => onAdvance(order.orderId, 'preparing')}
                className="flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-[#C2532B] px-3 py-2.5 text-[12px] font-semibold text-white transition hover:bg-[#A4421F] active:scale-[0.98]"
              >
                Accept &amp; Prepare
                <ArrowRight className="h-3.5 w-3.5" />
              </button>
            )}
            {order.status === 'preparing' && (
              <button
                type="button"
                onClick={() => onAdvance(order.orderId, 'ready')}
                className="flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-[#2F6449] px-3 py-2.5 text-[12px] font-semibold text-white transition hover:bg-[#234E38] active:scale-[0.98]"
              >
                Mark Ready
                <BellRing className="h-3.5 w-3.5" />
              </button>
            )}
            {order.status === 'ready' && (
              <button
                type="button"
                onClick={() => onAdvance(order.orderId, 'completed')}
                className="flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-[#1F1916] px-3 py-2.5 text-[12px] font-semibold text-white transition hover:bg-[#352B26] active:scale-[0.98]"
              >
                <CheckCircle2 className="h-3.5 w-3.5" />
                Complete / Paid
              </button>
            )}

            <button
              type="button"
              onClick={() => onCancel(order.orderId)}
              title="Cancel order"
              className="flex h-[38px] w-[38px] shrink-0 items-center justify-center rounded-xl border border-[#F0CFCB] bg-[#FDF5F4] text-[#B42323] transition hover:bg-[#FBE4E2]"
            >
              <XCircle className="h-4 w-4" />
            </button>
          </div>

          {(order.status === 'new' || order.status === 'preparing') && (
            <button
              type="button"
              onClick={() => onEditOrder(order)}
              className="flex w-full items-center justify-center gap-1.5 rounded-xl border border-[#DDD1C0] bg-[#FAF7F2] px-3 py-2 text-[12px] font-semibold text-[#3B312A] transition hover:border-[#C2532B]/50 hover:text-[#C2532B]"
            >
              <Pencil className="h-3.5 w-3.5" />
              {order.status === 'new' ? 'Edit / Swap Before Accepting' : 'Edit / Override Order'}
            </button>
          )}
        </div>
      )}
    </article>
  );
}

export default function CounterPage() {
  const [orders, setOrders] = useState([]);
  const [menuItems, setMenuItems] = useState([]);
  const [activeTab, setActiveTab] = useState('orders'); // 'orders' | 'menu'
  const [editingOrder, setEditingOrder] = useState(null);
  const [toast, setToast] = useState(null);
  const [soundEnabled, setSoundEnabled] = useState(true);
  const [tableFilter, setTableFilter] = useState('all');
  const [statusFilter, setStatusFilter] = useState('active');
  const [qrOpen, setQrOpen] = useState(false);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [flashNewOrder, setFlashNewOrder] = useState(null);

  const soundRef = useRef(soundEnabled);
  soundRef.current = soundEnabled;

  useEffect(() => {
    const timer = setInterval(() => setNowMs(Date.now()), 15000);
    return () => clearInterval(timer);
  }, []);

  useEffect(() => {
    return subscribeOrders((nextOrders, meta) => {
      setOrders(nextOrders);
      if (meta?.type === 'ORDER_CREATED' && meta.order) {
        setFlashNewOrder(meta.order);
        if (soundRef.current) {
          playNewOrderChime();
        }
        setTimeout(() => {
          setFlashNewOrder((prev) =>
            prev?.orderId === meta.order.orderId ? null : prev
          );
        }, 5000);
      }
    });
  }, []);

  useEffect(() => {
    return subscribeMenu((items) => {
      setMenuItems(items);
    });
  }, []);

  function showToast(msg) {
    setToast(msg);
    setTimeout(() => {
      setToast((prev) => (prev === msg ? null : prev));
    }, 2800);
  }

  // Available tables for filter dropdown
  const tableOptions = useMemo(() => {
    const set = new Set(orders.map((o) => o.tableNumber));
    return Array.from(set).sort((a, b) => a - b);
  }, [orders]);

  // Daily summary metrics
  const metrics = useMemo(() => {
    const todayStr = new Date().toDateString();
    const todayOrders = orders.filter(
      (o) => new Date(o.createdAt).toDateString() === todayStr
    );
    const activeOrders = orders.filter((o) =>
      ['new', 'preparing', 'ready'].includes(o.status)
    ).length;
    const newCount = orders.filter((o) => o.status === 'new').length;
    const completedToday = todayOrders.filter((o) => o.status === 'completed').length;
    const totalSales = todayOrders
      .filter((o) => o.status !== 'cancelled')
      .reduce((sum, o) => sum + Number(o.total || 0), 0);

    return { activeOrders, newCount, completedToday, totalSales };
  }, [orders]);

  // Filtered orders
  const filteredOrders = useMemo(() => {
    return orders.filter((o) => {
      if (tableFilter !== 'all' && o.tableNumber !== Number(tableFilter)) return false;
      if (statusFilter === 'active' && o.status === 'cancelled') return false;
      if (statusFilter === 'new' && o.status !== 'new') return false;
      if (statusFilter === 'preparing' && o.status !== 'preparing') return false;
      if (statusFilter === 'ready' && !['ready', 'completed'].includes(o.status)) return false;
      if (statusFilter === 'cancelled' && o.status !== 'cancelled') return false;
      return true;
    });
  }, [orders, tableFilter, statusFilter]);

  const newOrders = filteredOrders.filter((o) => o.status === 'new');
  const preparingOrders = filteredOrders.filter((o) => o.status === 'preparing');
  const readyCompletedOrders = filteredOrders
    .filter((o) => o.status === 'ready' || o.status === 'completed')
    .sort((a, b) => {
      if (a.status === 'ready' && b.status !== 'ready') return -1;
      if (a.status !== 'ready' && b.status === 'ready') return 1;
      return new Date(b.updatedAt).getTime() - new Date(a.updatedAt).getTime();
    });
  const cancelledOrders = filteredOrders.filter((o) => o.status === 'cancelled');

  async function handleAdvance(orderId, status) {
    await updateOrderStatus(orderId, status);
  }

  async function handleCancel(orderId) {
    await cancelOrder(orderId);
  }

  return (
    <div className="min-h-screen bg-[#F6F2EB] text-[#1F1916]">
      {/* Header */}
      <header className="sticky top-0 z-30 border-b border-[#E5DBC9] bg-white/95 backdrop-blur-md">
        <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-3 px-4 py-3.5">
          <div className="flex min-w-0 items-center gap-3">
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl bg-[#1F1916] text-white">
              <ChefHat className="h-5 w-5" />
            </div>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                <h1 className="font-display text-[17px] font-semibold leading-snug text-[#1F1916] sm:text-xl">
                  Counter Order Board
                </h1>
                <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full bg-[#E9F3EC] px-2 py-0.5 text-[10px] font-semibold text-[#26593F]">
                  <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-[#2F6449]" />
                  Live Sync
                </span>
              </div>
              <p className="text-[11px] text-[#6B5E54] sm:text-[12px]">
                Kopi &amp; Hearth · Orders update in real time across tabs
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {/* View Switcher: Live Orders vs Menu Manager */}
            <div className="inline-flex rounded-full border border-[#E4D9CB] bg-[#F6F1E9] p-0.5">
              <button
                type="button"
                onClick={() => setActiveTab('orders')}
                className={`rounded-full px-3 py-1 text-[12px] font-semibold transition ${
                  activeTab === 'orders'
                    ? 'bg-[#1F1916] text-white shadow-2xs'
                    : 'text-[#5D5148] hover:text-[#1F1916]'
                }`}
              >
                Live Orders
              </button>
              <button
                type="button"
                onClick={() => setActiveTab('menu')}
                className={`rounded-full px-3 py-1 text-[12px] font-semibold transition ${
                  activeTab === 'menu'
                    ? 'bg-[#1F1916] text-white shadow-2xs'
                    : 'text-[#5D5148] hover:text-[#1F1916]'
                }`}
              >
                Menu Manager
              </button>
            </div>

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
              {soundEnabled ? <Volume2 className="h-3.5 w-3.5" /> : <VolumeX className="h-3.5 w-3.5" />}
              {soundEnabled ? 'Chime On' : 'Muted'}
            </button>

            <button
              type="button"
              onClick={() => setQrOpen(true)}
              className="inline-flex items-center gap-1.5 rounded-full border border-[#DDD1C0] bg-white px-3 py-1.5 text-[12px] font-semibold text-[#1F1916] hover:border-[#C2532B]/50"
            >
              <QrCode className="h-3.5 w-3.5" />
              Table QRs
            </button>

            <button
              type="button"
              onClick={resetDemoOrders}
              title="Reset sample orders"
              className="inline-flex items-center gap-1 rounded-full border border-[#DDD1C0] bg-white px-3 py-1.5 text-[12px] font-medium text-[#6B5E54] hover:text-[#1F1916]"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              Reset Demo
            </button>

            <Link
              to="/menu?table=4"
              className="inline-flex items-center gap-1.5 rounded-full bg-[#C2532B] px-3.5 py-1.5 text-[12px] font-semibold text-white hover:bg-[#A4421F]"
            >
              <UtensilsCrossed className="h-3.5 w-3.5" />
              Open Menu (T4)
            </Link>
          </div>
        </div>
      </header>

      {/* Incoming Order Live Banner */}
      {flashNewOrder && (
        <div className="border-b border-[#F2C9B4] bg-[#FFF1E8]">
          <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-x-2 gap-y-0.5 px-4 py-2.5 text-[13px] font-semibold text-[#9E3E1D]">
            <span className="inline-flex items-center gap-2">
              <Bell className="h-4 w-4 animate-bounce" />
              New order received! Order #{flashNewOrder.orderNumber} from Table{' '}
              {flashNewOrder.tableNumber} ({formatRM(flashNewOrder.total)})
            </span>
            <span className="text-[11px] font-medium text-[#B05232]">
              {flashNewOrder.source}
            </span>
          </div>
        </div>
      )}

      <main className="mx-auto max-w-7xl space-y-5 px-4 py-5">
        {activeTab === 'menu' ? (
          <MenuManagerPanel menuItems={menuItems} onNotify={showToast} />
        ) : (
        <>
        {/* Daily Summary Strip */}
        <section className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          <div className="rounded-2xl border border-[#E8DFD2] bg-white p-4">
            <p className="text-[12px] font-medium text-[#7D6E62]">Active Orders</p>
            <p className="mt-1 tabular-nums font-display text-[22px] sm:text-3xl font-semibold text-[#1F1916]">
              {metrics.activeOrders}
            </p>
          </div>
          <div className="rounded-2xl border border-[#ECC8B8] bg-[#FFF7F3] p-4">
            <p className="text-[12px] font-medium text-[#9E3E1D]">Waiting to Accept</p>
            <p className="mt-1 tabular-nums font-display text-[22px] sm:text-3xl font-semibold text-[#C2532B]">
              {metrics.newCount}
            </p>
          </div>
          <div className="rounded-2xl border border-[#E8DFD2] bg-white p-4">
            <p className="text-[12px] font-medium text-[#7D6E62]">Completed Today</p>
            <p className="mt-1 tabular-nums font-display text-[22px] sm:text-3xl font-semibold text-[#2F6449]">
              {metrics.completedToday}
            </p>
          </div>
          <div className="rounded-2xl border border-[#E8DFD2] bg-white p-4">
            <p className="text-[12px] font-medium text-[#7D6E62]">Total Sales (RM)</p>
            <p className="mt-1 whitespace-nowrap tabular-nums font-display text-[22px] font-semibold text-[#1F1916] sm:text-3xl">
              {formatRM(metrics.totalSales)}
            </p>
          </div>
        </section>

        {/* Filter Bar */}
        <section className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[#E8DFD2] bg-white px-4 py-3">
          <div className="flex flex-wrap items-center gap-1.5">
            {[
              { key: 'active', label: 'All Orders' },
              { key: 'new', label: 'New' },
              { key: 'preparing', label: 'Preparing' },
              { key: 'ready', label: 'Ready / Completed' },
              { key: 'cancelled', label: 'Cancelled' },
            ].map((item) => (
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
                {item.label}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-2">
            <label htmlFor="table-filter" className="text-[12px] font-medium text-[#6B5E54]">
              Table:
            </label>
            <select
              id="table-filter"
              value={tableFilter}
              onChange={(e) => setTableFilter(e.target.value)}
              className="rounded-full border border-[#DDD1C0] bg-[#FAF7F2] px-3 py-1 text-[12px] font-semibold text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
            >
              <option value="all">All Tables</option>
              {tableOptions.map((t) => (
                <option key={t} value={t}>
                  Table {t}
                </option>
              ))}
            </select>
          </div>
        </section>

        {/* Cancelled Filter View */}
        {statusFilter === 'cancelled' ? (
          <section className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
            {cancelledOrders.length === 0 ? (
              <div className="col-span-full rounded-2xl border border-dashed border-[#DDD1C0] bg-white py-12 text-center text-[13px] text-[#7D6E62]">
                No cancelled orders.
              </div>
            ) : (
              cancelledOrders.map((order) => (
                <OrderTicket
                  key={order.orderId}
                  order={order}
                  nowMs={nowMs}
                  onAdvance={handleAdvance}
                  onCancel={handleCancel}
                  onEditOrder={setEditingOrder}
                />
              ))
            )}
          </section>
        ) : (
          /* 3-Column Live Kanban Board */
          <section className="grid grid-cols-1 gap-5 lg:grid-cols-3">
            {/* Column 1: New Orders */}
            <div className="flex flex-col rounded-3xl border border-[#E8DFD2] bg-[#FAF6F0] p-3.5">
              <div className="mb-3 flex items-center justify-between px-1">
                <div className="flex items-center gap-2">
                  <span className="h-2.5 w-2.5 rounded-full bg-[#C2532B]" />
                  <h2 className="text-[14px] font-bold text-[#1F1916]">New Orders</h2>
                </div>
                <span className="rounded-full bg-[#F8EAE3] px-2.5 py-0.5 tabular-nums text-[12px] font-bold text-[#9E3E1D]">
                  {newOrders.length}
                </span>
              </div>
              <div className="space-y-3">
                {newOrders.length === 0 ? (
                  <p className="rounded-2xl border border-dashed border-[#E2D6C5] bg-white/50 py-10 text-center text-[12px] text-[#8C7E72]">
                    Waiting for incoming QR orders…
                  </p>
                ) : (
                  newOrders.map((order) => (
                    <OrderTicket
                      key={order.orderId}
                      order={order}
                      nowMs={nowMs}
                      onAdvance={handleAdvance}
                      onCancel={handleCancel}
                      onEditOrder={setEditingOrder}
                    />
                  ))
                )}
              </div>
            </div>

            {/* Column 2: Preparing */}
            <div className="flex flex-col rounded-3xl border border-[#E8DFD2] bg-[#FAF6F0] p-3.5">
              <div className="mb-3 flex items-center justify-between px-1">
                <div className="flex items-center gap-2">
                  <span className="h-2.5 w-2.5 rounded-full bg-[#C9821E]" />
                  <h2 className="text-[14px] font-bold text-[#1F1916]">Preparing</h2>
                </div>
                <span className="rounded-full bg-[#FFF1DF] px-2.5 py-0.5 tabular-nums text-[12px] font-bold text-[#9A5A0A]">
                  {preparingOrders.length}
                </span>
              </div>
              <div className="space-y-3">
                {preparingOrders.length === 0 ? (
                  <p className="rounded-2xl border border-dashed border-[#E2D6C5] bg-white/50 py-10 text-center text-[12px] text-[#8C7E72]">
                    No tickets currently on the stove.
                  </p>
                ) : (
                  preparingOrders.map((order) => (
                    <OrderTicket
                      key={order.orderId}
                      order={order}
                      nowMs={nowMs}
                      onAdvance={handleAdvance}
                      onCancel={handleCancel}
                      onEditOrder={setEditingOrder}
                    />
                  ))
                )}
              </div>
            </div>

            {/* Column 3: Ready / Completed */}
            <div className="flex flex-col rounded-3xl border border-[#E8DFD2] bg-[#FAF6F0] p-3.5">
              <div className="mb-3 flex items-center justify-between px-1">
                <div className="flex items-center gap-2">
                  <span className="h-2.5 w-2.5 rounded-full bg-[#2F6449]" />
                  <h2 className="text-[14px] font-bold text-[#1F1916]">Ready / Completed</h2>
                </div>
                <span className="rounded-full bg-[#E9F3EC] px-2.5 py-0.5 tabular-nums text-[12px] font-bold text-[#26593F]">
                  {readyCompletedOrders.length}
                </span>
              </div>
              <div className="space-y-3">
                {readyCompletedOrders.length === 0 ? (
                  <p className="rounded-2xl border border-dashed border-[#E2D6C5] bg-white/50 py-10 text-center text-[12px] text-[#8C7E72]">
                    Ready and paid orders appear here.
                  </p>
                ) : (
                  readyCompletedOrders.map((order) => (
                    <OrderTicket
                      key={order.orderId}
                      order={order}
                      nowMs={nowMs}
                      onAdvance={handleAdvance}
                      onCancel={handleCancel}
                      onEditOrder={setEditingOrder}
                    />
                  ))
                )}
              </div>
            </div>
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

      {editingOrder && (
        <OrderOverrideModal
          order={editingOrder}
          menuItems={menuItems}
          acceptMode={editingOrder.status === 'new'}
          onClose={() => setEditingOrder(null)}
          onSaved={(updated, accepted) =>
            showToast(
              accepted
                ? `Order #${updated.orderNumber} updated & accepted for Table ${updated.tableNumber}`
                : `Order #${updated.orderNumber} overridden — synced to Table ${updated.tableNumber}`
            )
          }
        />
      )}

      <TableQrModal isOpen={qrOpen} onClose={() => setQrOpen(false)} activeTable={4} />
    </div>
  );
}
