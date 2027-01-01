import type { ReactNode } from 'react';
import type { Shift } from '../../api/client';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { formatRate, formatSen } from '../../shared/money';

/** Short, over or exactly right, in words and a colour. */
function Difference({ sen }: { sen: number }) {
  const t = useTexts(moneyTexts);
  const amount = formatSen(Math.abs(sen));
  return (
    <span className={sen === 0 ? 'text-[#26593F]' : 'text-[#B42323]'}>
      {sen === 0 ? t('exactCount') : t(sen < 0 ? 'short' : 'over', { amount })}
    </span>
  );
}

function Block({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="rounded-2xl border border-line bg-white p-4">
      <h3 className="mb-2 font-display text-[15px] font-semibold">{title}</h3>
      <dl className="space-y-1.5 text-[13px]">{children}</dl>
    </section>
  );
}

function Row({ label, value, strong = false }: { label: ReactNode; value: ReactNode; strong?: boolean }) {
  return (
    <div className={`flex justify-between gap-3 ${strong ? 'font-bold' : ''}`}>
      <dt className={strong ? '' : 'text-muted'}>{label}</dt>
      <dd className="text-right tabular-nums">{value}</dd>
    </div>
  );
}

/** Everything that happened in one shift. Only after the cash was counted. */
export default function ZReportView({ shift }: { shift: Shift }) {
  const t = useTexts(moneyTexts);
  const { count, corrections } = shift;
  if (!count) return null;
  const { report } = count;
  const { sales } = report;
  const cash = report.methods.find(({ method }) => method === 'cash');
  const last = corrections.at(-1);

  return (
    <div className="grid items-start gap-3 md:grid-cols-2">
      <Block title={t('drawer')}>
        <Row label={t('float')} value={formatSen(report.floatSen)} />
        <Row label={t('cashTaken')} value={formatSen(cash?.takenSen ?? 0)} />
        {!!cash?.refundedSen && <Row label={t('cashRefunded')} value={formatSen(-cash.refundedSen)} />}
        {report.cashInSen > 0 && <Row label={t('cashIn')} value={formatSen(report.cashInSen)} />}
        {report.cashOutSen > 0 && <Row label={t('cashOut')} value={formatSen(-report.cashOutSen)} />}
        <Row strong label={t('expected')} value={formatSen(report.expectedCashSen)} />
        <Row label={t('inDrawer')} value={formatSen(count.countedSen)} />
        <Row strong label={t('difference')} value={<Difference sen={count.differenceSen} />} />
        {corrections.map((correction) => (
          <p key={correction.at} className="rounded-lg bg-[#FFF8EA] px-2.5 py-1.5 text-[12px] text-[#7D4B07]">
            {t('corrected', { amount: formatSen(correction.countedSen), reason: correction.reason })}
          </p>
        ))}
        {last && <Row strong label={t('difference')} value={<Difference sen={last.differenceSen} />} />}
      </Block>

      <Block title={t('byMethod')}>
        {report.methods.map(({ method, count: times, takenSen, refundedSen }) => (
          <Row
            key={method}
            label={
              <>
                {t(method)} <span className="text-[11px]">{t('times', { count: times })}</span>
              </>
            }
            value={
              <>
                {formatSen(takenSen)}
                {refundedSen > 0 && <span className="block text-[11px] text-[#B42323]">{formatSen(-refundedSen)}</span>}
              </>
            }
          />
        ))}
        {report.heldSen > 0 && <Row label={t('held')} value={formatSen(report.heldSen)} />}
        {report.heldBeforeSen > 0 && <Row label={t('heldBefore')} value={formatSen(report.heldBeforeSen)} />}
      </Block>

      <Block title={t('sales')}>
        <Row label={t('billCount')} value={sales.bills} />
        <Row label={t('gross')} value={formatSen(sales.grossSen)} />
        <Row label={t('discount')} value={formatSen(-sales.discountSen)} />
        <Row strong label={t('net')} value={formatSen(sales.netSen)} />
        <Row label={t('serviceCharge')} value={formatSen(sales.serviceChargeSen)} />
        {sales.taxes.map((tax) => (
          <Row
            key={`${tax.class} ${tax.rateBp}`}
            label={t('sst', { rate: formatRate(tax.rateBp) })}
            value={formatSen(tax.amountSen)}
          />
        ))}
        <Row label={t('rounding')} value={formatSen(sales.roundingSen)} />
        <Row strong label={t('total')} value={formatSen(sales.totalSen + sales.roundingSen)} />
      </Block>

      <Block title={t('refunds')}>
        {(
          [
            ['refunds', report.refunds],
            ['voidedPayments', report.voidedPayments],
            ['voidedOrders', report.voidedOrders],
          ] as const
        ).map(([label, { count: times, amountSen }]) => (
          <Row
            key={label}
            label={
              <>
                {t(label)} <span className="text-[11px]">{t('times', { count: times })}</span>
              </>
            }
            value={formatSen(amountSen)}
          />
        ))}
      </Block>
    </div>
  );
}
