import { useState, type FormEvent, type ReactNode } from 'react';
import { ArrowDownToLine, ArrowUpFromLine, Calculator, Clock, FileText, Wallet } from 'lucide-react';
import type { Shift } from '../../api/client';
import { useBills, useCurrentShift, useMoneyChange, useShift, useShifts } from '../../api/money';
import { problemText } from '../../api/staff';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { formatSen, parseSen } from '../../shared/money';
import ApprovalDialog from '../staff/ApprovalDialog';
import { useMe } from '../staff/me';
import { Field, INPUT, PLAIN, PRIMARY, StaffDialog } from '../staff/StaffCard';
import { formatTime } from '../bills/words';
import ZReportView from './ZReportView';

type Notify = (message: string) => void;
type Form = 'in' | 'out' | 'count' | 'correct';

const formatDay = (time: string) =>
  new Date(time).toLocaleString([], { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });

/** The cashier's shift: the change at the start, cash in and out, and the count. */
export default function ShiftPanel({ onNotify }: { onNotify: Notify }) {
  const t = useTexts(moneyTexts);
  const { data, error } = useCurrentShift();
  const { data: shifts } = useShifts();
  const [openId, setOpenId] = useState<string | null>(null);
  const earlier = shifts?.filter((shift) => shift.status === 'closed') ?? [];
  const nameOf = useNames();

  return (
    <div className="space-y-5">
      {error && !data && <p className="py-10 text-center text-[13px]">{problemText(error)}</p>}
      {data && !data.shift && <OpenShift onNotify={onNotify} />}
      {data?.shift && <Current key={data.shift.id} shift={data.shift} onNotify={onNotify} />}

      {earlier.length > 0 && (
        <section>
          <h2 className="mb-2 font-display text-lg font-semibold">{t('recentShifts')}</h2>
          <ul className="divide-y divide-line rounded-2xl border border-line bg-white px-4">
            {earlier.map((shift) => (
              <li key={shift.id}>
                <button
                  type="button"
                  onClick={() => setOpenId(shift.id)}
                  className="flex min-h-[52px] w-full items-center justify-between gap-3 py-2 text-left text-[13px] hover:text-terracotta-dark"
                >
                  <span className="min-w-0">
                    <span className="block font-semibold">{formatDay(shift.openedAt)}</span>
                    <span className="block truncate text-[11px] text-muted">
                      {t('openedBy', { name: nameOf(shift.openedById) })}
                    </span>
                  </span>
                  <span className="text-right">
                    <span className="block tabular-nums font-semibold">{formatSen(shift.netSen ?? 0)}</span>
                    <span className="block text-[11px] text-muted">{t('net')}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {openId && <EarlierShift id={openId} onNotify={onNotify} onClose={() => setOpenId(null)} />}
    </div>
  );
}

/** Names as the sign-in screen knows them. Someone who left has none. */
function useNames() {
  const { people } = useMe();
  return (id: string) => people.find((person) => person.id === id)?.name ?? '–';
}

function OpenShift({ onNotify }: { onNotify: Notify }) {
  const t = useTexts(moneyTexts);
  const [float, setFloat] = useState('');
  const { run, isPending } = useMoneyChange();

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const floatSen = parseSen(float);
    if (floatSen === null) {
      onNotify(t('badAmount'));
      return;
    }
    run(
      { path: '/shifts', body: { floatSen } },
      {
        onSuccess: () => onNotify(t('shiftOpened')),
        onError: (error) => onNotify(problemText(error)),
      },
    );
  }

  return (
    <form
      onSubmit={handleSubmit}
      className="mx-auto max-w-md space-y-4 rounded-3xl border border-line bg-white p-6 text-center"
    >
      <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-2xl bg-[#F8EAE3] text-terracotta">
        <Wallet className="h-6 w-6" />
      </div>
      <div>
        <h2 className="font-display text-xl font-semibold">{t('noShift')}</h2>
        <p className="mt-1 text-[13px] text-muted">{t('noShiftHint')}</p>
      </div>
      <div className="text-left">
        <Field label={t('floatRm')}>
          <input
            type="text"
            inputMode="decimal"
            value={float}
            placeholder="200.00"
            onChange={(e) => setFloat(e.target.value)}
            className={`${INPUT} tabular-nums text-[15px]`}
          />
        </Field>
      </div>
      <button type="submit" disabled={isPending || !float.trim()} className={`min-h-[48px] w-full ${PRIMARY}`}>
        {t('openShift')}
      </button>
    </form>
  );
}

function Card({ label, value, hint }: { label: string; value: ReactNode; hint?: string }) {
  return (
    <div className="rounded-2xl border border-line bg-white p-4">
      <p className="text-[12px] font-medium text-muted">{label}</p>
      <p className="mt-1 whitespace-nowrap tabular-nums font-display text-2xl font-semibold sm:text-3xl">{value}</p>
      {hint && <p className="text-[11px] text-muted">{hint}</p>}
    </div>
  );
}

function Current({ shift, onNotify }: { shift: Shift; onNotify: Notify }) {
  const t = useTexts(moneyTexts);
  const nameOf = useNames();
  const [form, setForm] = useState<Form | null>(null);
  const { run, isPending } = useMoneyChange();
  const moved = shift.moves.reduce(
    (sum, move) => sum + (move.kind === 'in' ? move.amountSen : -move.amountSen),
    0,
  );

  return (
    <div className="space-y-4">
      {shift.status === 'open' ? (
        <>
          <section className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <Card
              label={t('openSince')}
              value={formatTime(shift.openedAt)}
              hint={t('openedBy', { name: nameOf(shift.openedById) })}
            />
            <Card label={t('float')} value={formatSen(shift.floatSen)} />
            <Card label={t('paymentCount')} value={shift.payments} />
            <Card label={t('cashMoved')} value={formatSen(moved)} />
          </section>
          <section className="rounded-2xl border border-line bg-white p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="font-display text-lg font-semibold">{t('cashMoved')}</h2>
              <span className="flex gap-2">
                <button type="button" onClick={() => setForm('in')} className={PLAIN}>
                  <ArrowDownToLine className="h-4 w-4" />
                  {t('cashIn')}
                </button>
                <button type="button" onClick={() => setForm('out')} className={PLAIN}>
                  <ArrowUpFromLine className="h-4 w-4" />
                  {t('cashOut')}
                </button>
              </span>
            </div>
            {shift.moves.length === 0 && <p className="mt-2 text-[13px] text-muted">{t('noMoves')}</p>}
            <ul className="mt-2 divide-y divide-line">
              {shift.moves.map((move) => (
                <li key={move.at} className="flex items-baseline justify-between gap-3 py-2.5 text-[13px]">
                  <span>
                    {move.reason}
                    <span className="block text-[11px] text-muted">
                      {formatTime(move.at)} · {nameOf(move.byId)}
                    </span>
                  </span>
                  <span className="tabular-nums font-semibold">
                    {formatSen(move.kind === 'in' ? move.amountSen : -move.amountSen)}
                  </span>
                </li>
              ))}
            </ul>
          </section>
          <div className="flex justify-end">
            <button type="button" onClick={() => setForm('count')} className={`min-h-[48px] ${PRIMARY}`}>
              <Calculator className="h-4 w-4" />
              {t('countTitle')}
            </button>
          </div>
        </>
      ) : (
        <>
          <Heading shift={shift} />
          <ZReportView shift={shift} />
          <div className="flex flex-wrap items-center justify-end gap-2">
            <p className="mr-auto text-[12px] text-muted">{t('closeShiftHint')}</p>
            <button type="button" onClick={() => setForm('correct')} className={PLAIN}>
              {t('correct')}
            </button>
            <button
              type="button"
              disabled={isPending}
              onClick={() =>
                run(
                  { path: `/shifts/${shift.id}/close` },
                  {
                    onSuccess: () => onNotify(t('shiftClosed')),
                    onError: (error) => onNotify(problemText(error)),
                  },
                )
              }
              className={PRIMARY}
            >
              {t('closeShift')}
            </button>
          </div>
        </>
      )}
      {form && <CashForm form={form} shift={shift} onNotify={onNotify} onClose={() => setForm(null)} />}
    </div>
  );
}

function Heading({ shift }: { shift: Shift }) {
  const t = useTexts(moneyTexts);
  return (
    <div>
      <h2 className="font-display text-xl font-semibold">{t('zReport')}</h2>
      <p className="text-[12px] text-muted">
        {t('zHint', {
          from: formatDay(shift.openedAt),
          to: formatDay(shift.count?.at ?? shift.openedAt),
        })}
      </p>
    </div>
  );
}

function EarlierShift({ id, onNotify, onClose }: { id: string; onNotify: Notify; onClose: () => void }) {
  const t = useTexts(moneyTexts);
  const { data: shift } = useShift(id);
  const [isCorrecting, setIsCorrecting] = useState(false);
  if (shift && isCorrecting) {
    return (
      <CashForm form="correct" shift={shift} onNotify={onNotify} onClose={() => setIsCorrecting(false)} />
    );
  }
  return (
    <StaffDialog
      icon={FileText}
      title={t('zReport')}
      hint={
        shift
          ? t('zHint', { from: formatDay(shift.openedAt), to: formatDay(shift.closedAt ?? shift.openedAt) })
          : ''
      }
      closeLabel={t('close')}
      onClose={onClose}
      wide
    >
      {shift && <ZReportView shift={shift} />}
      <button type="button" onClick={() => setIsCorrecting(true)} className={`w-full ${PLAIN}`}>
        {t('correct')}
      </button>
    </StaffDialog>
  );
}

const TITLES = { in: 'cashIn', out: 'cashOut', count: 'countTitle', correct: 'correct' } as const;
const HINTS = { in: 'cashInHint', out: 'cashOutHint', count: 'countHint', correct: 'correctHint' } as const;

/** One amount and, mostly, a reason. */
function CashForm({
  form,
  shift,
  onNotify,
  onClose,
}: {
  form: Form;
  shift: Shift;
  onNotify: Notify;
  onClose: () => void;
}) {
  const t = useTexts(moneyTexts);
  const [amount, setAmount] = useState('');
  const [reason, setReason] = useState('');
  const [problem, setProblem] = useState('');
  const { run, isPending, waiting } = useMoneyChange();
  const { data: bills } = useBills('');
  const unpaid = bills?.filter((bill) => bill.status === 'issued').length ?? 0;
  const isMove = form === 'in' || form === 'out';

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const sen = parseSen(amount);
    if (sen === null) {
      setProblem(t('badAmount'));
      return;
    }
    if (form !== 'count' && !reason.trim()) {
      setProblem(t('problem_reason'));
      return;
    }
    if (form === 'count' && !window.confirm(t('confirmCount', { amount: formatSen(sen) }))) return;
    setProblem('');
    const path = `/shifts/${shift.id}`;
    run(
      isMove
        ? { path: `${path}/cash`, body: { kind: form, amountSen: sen, reason } }
        : form === 'count'
          ? { path: `${path}/count`, body: { countedSen: sen } }
          : {
              path: `${path}/corrections`,
              body: { countedSen: sen, reason },
              approval: { action: 'correct_count', targetId: shift.id },
            },
      {
        onSuccess: () => {
          if (form !== 'count') onNotify(t('cashSaved'));
          onClose();
        },
        onError: (error) => setProblem(problemText(error)),
      },
    );
  }

  return (
    <StaffDialog
      icon={form === 'count' ? Calculator : isMove ? Wallet : Clock}
      title={t(TITLES[form])}
      hint={t(HINTS[form])}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        {form === 'count' && unpaid > 0 && (
          <p className="rounded-xl bg-[#FFF8EA] px-3.5 py-2.5 text-[12px] font-medium text-[#7D4B07]">
            {t('unpaidLeft', { count: unpaid })}
          </p>
        )}
        <Field label={t(isMove ? 'amountRm' : 'counted')}>
          <input
            type="text"
            inputMode="decimal"
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            className={`${INPUT} tabular-nums text-[15px]`}
          />
        </Field>
        {form !== 'count' && (
          <Field label={t('reason')}>
            <input
              type="text"
              maxLength={200}
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              className={INPUT}
            />
          </Field>
        )}
        {problem && (
          <p role="alert" className="text-[12px] font-medium text-[#B42323]">
            {problem}
          </p>
        )}
        <button type="submit" disabled={isPending} className={`min-h-[48px] w-full ${PRIMARY}`}>
          {t(form === 'count' ? 'submitCount' : 'saveCash')}
        </button>
      </form>
      {waiting && <ApprovalDialog waiting={waiting} />}
    </StaffDialog>
  );
}
