import { useState } from 'react';
import {
  ArrowRightLeft,
  Combine,
  DoorOpen,
  Minus,
  NotebookPen,
  Plus,
  ReceiptText,
  Scissors,
  Users,
} from 'lucide-react';
import type { Bill, Floor, Party, RoundLine } from '../../api/client';
import { useMoneyChange } from '../../api/money';
import { problemText } from '../../api/staff';
import { useParty, useTableChange } from '../../api/tables';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { tableTexts } from '../../i18n/tables';
import { ChoiceList } from '../../shared/ChoicePicker';
import { formatSen } from '../../shared/money';
import { useMe } from '../staff/me';
import { DANGER, PLAIN, PRIMARY, StaffDialog } from '../staff/StaffCard';
import { byLabel, freeTables, partyName } from './floor';
import PickGrid from './PickGrid';
import TakeOrderDialog from './TakeOrderDialog';

type Props = {
  party: Party;
  floor: Floor;
  onGoTo: (partyId: string) => void;
  onOpenBill: (billId: string) => void;
  onNotify: (message: string) => void;
  onClose: () => void;
};
type Mode = 'view' | 'move' | 'merge' | 'split' | 'order';
const TAKEAWAY = 'takeaway';

export default function PartyDialog({ party, floor, onGoTo, onOpenBill, onNotify, onClose }: Props) {
  const t = useTexts(tableTexts);
  const money = useTexts(moneyTexts);
  const { can } = useMe();
  const { data: detail } = useParty(party.id);
  const [mode, setMode] = useState<Mode>('view');
  const [picks, setPicks] = useState<Record<string, number>>({});
  const change = useTableChange<{ id: string; label: string }>();
  const { run: runBill, isPending: isMaking } = useMoneyChange<Bill>();
  const name = partyName(party, t);
  const free = freeTables(floor).map(({ id, label, state }) => ({
    id,
    label,
    hint: state === 'vacant' ? undefined : t(state),
  }));
  const others = floor.parties.filter((other) => other.id !== party.id).sort(byLabel);
  const rounds = [...(detail?.rounds ?? [])].reverse();
  const isOwing = party.dueSen > 0 || party.billId != null;
  const pickedCount = Object.values(picks).reduce((sum, quantity) => sum + quantity, 0);

  function act(action: string, body: object, onDone: (answer: { id: string; label: string }) => void) {
    change.mutate(
      { path: `/sessions/${party.id}/${action}`, body },
      { onSuccess: onDone, onError: (error) => onNotify(problemText(error)) },
    );
  }

  function handleBill() {
    if (party.billId) onOpenBill(party.billId);
    else {
      runBill(
        { path: `/sessions/${party.id}/bill` },
        {
          onSuccess: (bill) => onOpenBill(bill.id),
          onError: (error) => onNotify(problemText(error)),
        },
      );
    }
  }

  function handleMove(table: { id: string; label: string }) {
    act('move', { tableId: table.id }, () => {
      onNotify(t('moved', { name: t('table', { table: table.label }) }));
      setMode('view');
    });
  }

  function handleMerge(other: { id: string }) {
    const joining = floor.parties.find((candidate) => candidate.id === other.id);
    act('merge', { fromId: other.id }, () => {
      onNotify(t('merged', { name: joining ? partyName(joining, t) : '' }));
      setMode('view');
    });
  }

  function handleSplit(to: { id: string }) {
    const lines = Object.entries(picks).map(([lineId, quantity]) => ({ lineId, quantity }));
    const tableId = to.id === TAKEAWAY ? null : to.id;
    act('split', { lines, to: { tableId } }, ({ id, label }) => {
      const place = tableId ? t('table', { table: label }) : label;
      onNotify(t('splitDone', { count: pickedCount, name: place }));
      onGoTo(id);
    });
  }

  function handleClose() {
    if (!window.confirm(t('confirmClose', { name }))) return;
    act('close', {}, () => {
      onNotify(t('closed', { name }));
      onClose();
    });
  }

  const pick = (line: RoundLine, by: number) =>
    setPicks((before) => {
      const { [line.id]: old = 0, ...rest } = before;
      const next = Math.max(0, Math.min(line.quantity, old + by));
      return next > 0 ? { ...rest, [line.id]: next } : rest;
    });

  if (mode === 'order') {
    return (
      <TakeOrderDialog
        partyId={party.id}
        name={name}
        onNotify={onNotify}
        onClose={() => setMode('view')}
      />
    );
  }

  const heading = {
    view: {
      title: name,
      hint: [
        t('since', {
          time: new Date(party.openedAt).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
        }),
        party.guests === 0 ? t('noPhones') : party.guests === 1 ? t('phone') : t('phones', { count: party.guests }),
      ].join(' · '),
    },
    move: { title: t('moveTitle'), hint: t('moveHint') },
    merge: { title: t('mergeTitle'), hint: t('mergeHint') },
    split: { title: t('splitTitle'), hint: t('splitHint') },
  }[mode];
  const back = (
    <button type="button" onClick={() => setMode('view')} className={`w-full ${PLAIN}`}>
      {t('back')}
    </button>
  );

  return (
    <StaffDialog
      icon={Users}
      title={heading.title}
      hint={heading.hint}
      closeLabel={t('close')}
      onClose={onClose}
    >
      {(mode === 'view' || mode === 'split') && (
        <>
          {detail && rounds.length === 0 && (
            <p className="text-center text-[13px] text-muted">{t('noOrders')}</p>
          )}
          <ul className="space-y-2.5">
            {rounds
              .filter((round) => mode === 'view' || round.status !== 'cancelled')
              .map((round) => (
                <li key={round.id} className="rounded-2xl border border-line bg-white p-3.5">
                  <p className="mb-1.5 flex items-baseline justify-between gap-2 text-[12px] font-semibold">
                    <span>#{round.orderNumber}</span>
                    <span className="text-muted">{t(`status_${round.status}`)}</span>
                  </p>
                  <ul className={`space-y-1.5 text-[13px] ${round.status === 'cancelled' ? 'text-muted line-through' : ''}`}>
                    {round.lines.map((line) => (
                      <li key={line.id} className="flex items-center justify-between gap-2">
                        <span className="min-w-0">
                          {line.quantity}× {line.name}
                          <ChoiceList choices={line.choices} />
                          {line.note && <span className="block text-[11px] text-muted">{line.note}</span>}
                        </span>
                        {mode === 'view' ? (
                          <span className="tabular-nums text-muted">{formatSen(line.lineTotalSen)}</span>
                        ) : (
                          <span className="inline-flex shrink-0 items-center gap-1">
                            <button
                              type="button"
                              aria-label={t('less', { name: line.name })}
                              disabled={!picks[line.id]}
                              onClick={() => pick(line, -1)}
                              className="flex h-9 w-9 items-center justify-center rounded-full border border-line disabled:opacity-40"
                            >
                              <Minus className="h-3.5 w-3.5" />
                            </button>
                            <span className="min-w-[20px] text-center tabular-nums font-bold">
                              {picks[line.id] ?? 0}
                            </span>
                            <button
                              type="button"
                              aria-label={t('more', { name: line.name })}
                              disabled={(picks[line.id] ?? 0) >= line.quantity}
                              onClick={() => pick(line, 1)}
                              className="flex h-9 w-9 items-center justify-center rounded-full bg-terracotta text-white disabled:opacity-40"
                            >
                              <Plus className="h-3.5 w-3.5" />
                            </button>
                          </span>
                        )}
                      </li>
                    ))}
                  </ul>
                </li>
              ))}
          </ul>
        </>
      )}

      {mode === 'view' && (
        <>
          <p className="flex items-baseline justify-between text-[15px] font-bold">
            <span>{t('total')}</span>
            <span className="tabular-nums">{formatSen(detail?.totals.totalSen ?? party.totalSen)}</span>
          </p>
          {party.dueSen !== party.totalSen && (
            <p className="flex items-baseline justify-between text-[13px] font-semibold text-muted">
              <span>{money('toPay')}</span>
              <span className="tabular-nums">{formatSen(party.dueSen)}</span>
            </p>
          )}
          {isOwing && can('issue_bill') && (
            <button type="button" disabled={isMaking} onClick={handleBill} className={`w-full ${PRIMARY}`}>
              <ReceiptText className="h-4 w-4" />
              {money(party.billId ? 'openBill' : 'makeBill')}
            </button>
          )}
          {!party.billId && (
            <button
              type="button"
              onClick={() => setMode('order')}
              className={`w-full ${isOwing && can('issue_bill') ? PLAIN : PRIMARY}`}
            >
              <NotebookPen className="h-4 w-4" />
              {t('takeOrder')}
            </button>
          )}
          <div className="grid grid-cols-3 gap-2">
            <button type="button" onClick={() => setMode('move')} className={PLAIN}>
              <ArrowRightLeft className="h-4 w-4" />
              {t('move')}
            </button>
            <button
              type="button"
              disabled={party.billId != null}
              onClick={() => setMode('merge')}
              className={PLAIN}
            >
              <Combine className="h-4 w-4" />
              {t('merge')}
            </button>
            <button
              type="button"
              disabled={rounds.length === 0 || party.billId != null}
              onClick={() => {
                setPicks({});
                setMode('split');
              }}
              className={PLAIN}
            >
              <Scissors className="h-4 w-4" />
              {t('split')}
            </button>
          </div>
          {/* Paying and serving close a table. This is for people who left without eating. */}
          {!isOwing && party.openOrders === 0 && (
            <button
              type="button"
              disabled={change.isPending}
              onClick={handleClose}
              className={`w-full ${DANGER}`}
            >
              <DoorOpen className="h-4 w-4" />
              {t('closeTable')}
            </button>
          )}
        </>
      )}

      {mode === 'move' && (
        <>
          {free.length === 0 && <p className="text-[13px] text-muted">{t('noFreeTables')}</p>}
          <PickGrid options={free} busy={change.isPending} onPick={handleMove} />
          {back}
        </>
      )}
      {mode === 'merge' && (
        <>
          {others.length === 0 && <p className="text-[13px] text-muted">{t('noOtherParties')}</p>}
          <PickGrid options={others} busy={change.isPending} onPick={handleMerge} />
          {back}
        </>
      )}
      {mode === 'split' && (
        <>
          {pickedCount > 0 && (
            <div>
              <p className="mb-2 text-[12px] font-semibold">{t('splitTo')}</p>
              <PickGrid
                options={[...free, { id: TAKEAWAY, label: t('newTakeaway') }]}
                busy={change.isPending}
                onPick={handleSplit}
              />
            </div>
          )}
          {back}
        </>
      )}
    </StaffDialog>
  );
}
