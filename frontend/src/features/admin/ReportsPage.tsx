import { useState } from 'react';
import type { SalesReport } from '../../api/client';
import { useSalesReport } from '../../api/money';
import { problemText, useBoard } from '../../api/staff';
import { useLanguage, useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { formatRate, formatSen } from '../../shared/money';
import { Field, INPUT } from '../staff/StaffCard';
import AdminLayout, { Section } from './AdminLayout';

/** Days back from today: the first and the last one shown. */
const PRESETS = [
  { label: 'today', first: 0, last: 0 },
  { label: 'yesterday', first: 1, last: 1 },
  { label: 'days7', first: 6, last: 0 },
  { label: 'days30', first: 29, last: 0 },
] as const;

/** Trading days are plain dates, so they are counted in UTC. */
function daysBefore(day: string, count: number): string {
  const date = new Date(`${day}T00:00:00Z`);
  date.setUTCDate(date.getUTCDate() - count);
  return date.toISOString().slice(0, 10);
}

export default function ReportsPage() {
  const t = useTexts(moneyTexts);
  const { language } = useLanguage();
  const { data: board } = useBoard();
  const today = board?.businessDate ?? '';
  const [chosen, setChosen] = useState<{ from: string; to: string } | null>(null);
  const { from, to } = chosen ?? { from: today, to: today };
  const { data: report, error } = useSalesReport(from, to);

  return (
    <AdminLayout title={t('reportTitle')} hint={t('reportHint')} toast={null}>
      <div className="space-y-3 rounded-2xl border border-line bg-white p-4">
        <div className="flex flex-wrap gap-1.5">
          {today &&
            PRESETS.map(({ label, first, last }) => {
              const range = { from: daysBefore(today, first), to: daysBefore(today, last) };
              const isActive = range.from === from && range.to === to;
              return (
                <button
                  key={label}
                  type="button"
                  aria-pressed={isActive}
                  onClick={() => setChosen(range)}
                  className={`min-h-[36px] rounded-full px-3.5 text-[12px] font-semibold ${
                    isActive ? 'bg-espresso text-white' : 'border border-line bg-white text-muted hover:text-espresso'
                  }`}
                >
                  {t(label)}
                </button>
              );
            })}
        </div>
        <div className="grid grid-cols-2 gap-3">
          {(['from', 'to'] as const).map((end) => (
            <Field key={end} label={t(end)}>
              <input
                type="date"
                lang={language}
                value={end === 'from' ? from : to}
                max={today}
                onChange={(e) => e.target.value && setChosen({ from, to, [end]: e.target.value })}
                className={INPUT}
              />
            </Field>
          ))}
        </div>
      </div>
      {error && <p className="py-10 text-center text-[13px]">{problemText(error)}</p>}
      {report && !error && <Report report={report} isOneDay={from === to} />}
    </AdminLayout>
  );
}

type Row = { name: string; quantity: number; netSen: number };

function Report({ report, isOneDay }: { report: SalesReport; isOneDay: boolean }) {
  const t = useTexts(moneyTexts);
  const { sales } = report;
  if (sales.bills === 0 && report.refunds.count === 0) {
    return (
      <p className="rounded-3xl border border-dashed border-line bg-white px-6 py-14 text-center text-[14px] font-medium">
        {t('noSales')}
      </p>
    );
  }
  const items = (title: string, column: string, rows: Row[]) => (
    <Section title={title}>
      <table className="w-full text-[13px]">
        <thead className="text-left text-[11px] text-muted">
          <tr>
            <th className="pb-1 font-medium">{column}</th>
            <th className="pb-1 text-right font-medium">{t('sold')}</th>
            <th className="w-28 pb-1 text-right font-medium">{t('net')}</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-line">
          {rows.map(({ name, quantity, netSen }) => (
            <tr key={name}>
              <td className="py-2 pr-2">{name || t('noCategory')}</td>
              <td className="py-2 text-right tabular-nums text-muted">{quantity}</td>
              <td className="py-2 text-right tabular-nums font-semibold">{formatSen(netSen)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Section>
  );
  const line = (label: string, sen: number, count?: number) => (
    <div key={label} className="flex justify-between gap-3 py-1 text-[13px]">
      <dt className="text-muted">
        {label} {count !== undefined && <span className="text-[11px]">{t('times', { count })}</span>}
      </dt>
      <dd className="tabular-nums">{formatSen(sen)}</dd>
    </div>
  );

  return (
    <>
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
        {(
          [
            ['net', formatSen(sales.netSen)],
            ['billCount', sales.bills],
            ['averageBill', formatSen(sales.bills && Math.round(sales.netSen / sales.bills))],
          ] as const
        ).map(([label, value]) => (
          <div
            key={label}
            className="rounded-2xl border border-line bg-white p-4 first:col-span-2 sm:first:col-span-1"
          >
            <p className="text-[12px] font-medium text-muted">{t(label)}</p>
            <p className="mt-1 tabular-nums font-display text-2xl font-semibold">{value}</p>
          </div>
        ))}
      </div>
      <div className="grid items-start gap-4 sm:grid-cols-2">
        <Section title={t('sales')}>
          <dl>
            {line(t('gross'), sales.grossSen)}
            {line(t('discount'), -sales.discountSen)}
            {line(t('net'), sales.netSen)}
            {line(t('serviceCharge'), sales.serviceChargeSen)}
            {sales.taxes.map((tax) => line(t('sst', { rate: formatRate(tax.rateBp) }), tax.amountSen))}
            {line(t('rounding'), sales.roundingSen)}
            {line(t('total'), sales.totalSen + sales.roundingSen)}
          </dl>
        </Section>
        <Section title={t('byMethod')}>
          <dl>
            {report.methods.map(({ method, takenSen, count }) => line(t(method), takenSen, count))}
            {line(t('refunds'), -report.refunds.amountSen, report.refunds.count)}
          </dl>
        </Section>
      </div>
      {!isOneDay && report.days.length > 0 && (
        <Section title={t('byDay')}>
          <dl>
            {report.days.map(({ day, sales: own }) => line(day, own.netSen, own.bills))}
          </dl>
        </Section>
      )}
      {items(t('byCategory'), t('category'), report.categories)}
      {items(t('byDish'), t('dishes'), report.dishes)}
    </>
  );
}
