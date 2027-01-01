import { useState } from 'react';
import { Clock, Plus, Smartphone, UtensilsCrossed } from 'lucide-react';
import type { Floor, FloorTable, Party } from '../../api/client';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { tableTexts } from '../../i18n/tables';
import { formatSen } from '../../shared/money';
import BillDialog from '../bills/BillDialog';
import { byLabel, partyAt, partyName } from './floor';
import FreeTableDialog from './FreeTableDialog';
import PartyDialog from './PartyDialog';

/** The colours of the order tickets: orange needs you, amber waits, green is fine. */
const LOOK = {
  vacant: 'border-[#E6DDD0] bg-white text-muted',
  occupied: 'border-[#C6DFCF] bg-[#E9F3EC] text-[#26593F]',
  bill_requested: 'border-[#ECC8B8] bg-[#FFF1E8] text-[#9E3E1D]',
  reserved: 'border-[#C9D9E3] bg-[#EEF4F8] text-[#2F5A75]',
  cleaning: 'border-[#F0D6A8] bg-[#FFF8EA] text-[#7D4B07]',
};

const formatTime = (time: string) =>
  new Date(time).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });

type Props = { floor: Floor; onNotify: (message: string) => void };

export default function FloorPanel({ floor, onNotify }: Props) {
  const t = useTexts(tableTexts);
  const money = useTexts(moneyTexts);
  const [billId, setBillId] = useState<string | null>(null);
  const [table, setTable] = useState<FloorTable | null>(null);
  const [partyId, setPartyId] = useState<string | null>(null);
  const [newTakeaway, setNewTakeaway] = useState(false);
  // From the latest floor, so a merge or a move shows at once.
  const party = floor.parties.find((other) => other.id === partyId);
  const takeaways = floor.parties.filter((other) => other.tableIds.length === 0);

  const details = (sitting: Party) => (
    <>
      <span className="tabular-nums text-[14px] font-bold text-espresso">
        {sitting.hasPaid && sitting.dueSen === 0 ? money('paid') : formatSen(sitting.dueSen)}
      </span>
      <span className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[11px] font-medium text-muted">
        <span className="inline-flex items-center gap-1">
          <Clock className="h-3 w-3" />
          {formatTime(sitting.openedAt)}
        </span>
        <span className="inline-flex items-center gap-1">
          <Smartphone className="h-3 w-3" />
          {sitting.guests}
        </span>
        {sitting.openOrders > 0 && (
          <span className="inline-flex items-center gap-1 font-semibold text-[#9E3E1D]">
            <UtensilsCrossed className="h-3 w-3" />
            {t('openOrders', { count: sitting.openOrders })}
          </span>
        )}
      </span>
    </>
  );

  return (
    <div className="space-y-5">
      {floor.tables.length === 0 && (
        <div className="rounded-3xl border border-dashed border-line bg-white px-6 py-14 text-center">
          <p className="font-display text-lg font-medium">{t('noTables')}</p>
          <p className="mt-1 text-[13px] text-muted">{t('noTablesHint')}</p>
        </div>
      )}
      {floor.zones.map((zone) => {
        const tables = floor.tables.filter((other) => other.zoneId === zone.id).sort(byLabel);
        return (
          <section key={zone.id} aria-label={zone.name}>
            <h2 className="mb-2 font-display text-lg font-semibold">{zone.name}</h2>
            {tables.length === 0 && <p className="text-[13px] text-muted">{t('noZoneTables')}</p>}
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">
              {tables.map((other) => {
                const sitting = partyAt(floor, other);
                const status = sitting?.status === 'bill_requested' ? 'bill_requested' : sitting ? 'occupied' : other.state;
                return (
                  <button
                    key={other.id}
                    type="button"
                    onClick={() => (sitting ? setPartyId(sitting.id) : setTable(other))}
                    className={`flex min-h-[104px] flex-col items-start justify-between gap-1.5 rounded-2xl border p-3.5 text-left transition hover:border-terracotta/50 ${LOOK[status]}`}
                  >
                    <span className="flex w-full flex-wrap items-center justify-between gap-x-2">
                      <span className="truncate font-display text-lg font-semibold text-espresso">
                        {t('table', { table: other.label })}
                      </span>
                      <span className="shrink-0 text-[11px] font-bold">{t(status)}</span>
                    </span>
                    {sitting && sitting.tableIds.length > 1 && (
                      <span className="text-[11px] font-semibold">
                        {t('oneBill', { tables: sitting.label })}
                      </span>
                    )}
                    {sitting && details(sitting)}
                  </button>
                );
              })}
            </div>
          </section>
        );
      })}

      <section aria-label={t('takeaway')}>
        <div className="mb-2 flex items-center justify-between gap-2">
          <h2 className="font-display text-lg font-semibold">{t('takeaway')}</h2>
          <button
            type="button"
            onClick={() => setNewTakeaway(true)}
            className="inline-flex items-center gap-1.5 rounded-full bg-terracotta px-3.5 py-2 text-[12px] font-semibold text-white hover:bg-terracotta-dark"
          >
            <Plus className="h-3.5 w-3.5" />
            {t('newTakeaway')}
          </button>
        </div>
        {takeaways.length === 0 && <p className="text-[13px] text-muted">{t('noTakeaway')}</p>}
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">
          {takeaways.map((bag) => (
            <button
              key={bag.id}
              type="button"
              onClick={() => setPartyId(bag.id)}
              className={`flex min-h-[104px] flex-col items-start justify-between gap-1.5 rounded-2xl border p-3.5 text-left transition hover:border-terracotta/50 ${LOOK[bag.status === 'bill_requested' ? 'bill_requested' : 'occupied']}`}
            >
              <span className="w-full truncate font-display text-lg font-semibold text-espresso">
                {partyName(bag, t)}
              </span>
              {details(bag)}
            </button>
          ))}
        </div>
      </section>

      {(table || newTakeaway) && (
        <FreeTableDialog
          table={table}
          onOpened={setPartyId}
          onNotify={onNotify}
          onClose={() => {
            setTable(null);
            setNewTakeaway(false);
          }}
        />
      )}
      {party && (
        <PartyDialog
          key={party.id}
          party={party}
          floor={floor}
          onGoTo={setPartyId}
          onOpenBill={(id) => {
            setPartyId(null);
            setBillId(id);
          }}
          onNotify={onNotify}
          onClose={() => setPartyId(null)}
        />
      )}
      {billId && (
        <BillDialog key={billId} billId={billId} onNotify={onNotify} onClose={() => setBillId(null)} />
      )}
    </div>
  );
}
