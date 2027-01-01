import type { Bill } from '../../api/client';
import { useTexts } from '../../i18n';
import { moneyTexts } from '../../i18n/money';
import { formatRate, formatSen } from '../../shared/money';

/** From the menu prices down to the total, in the order the server works it out. */
export default function BillTotals({ bill }: { bill: Bill }) {
  const t = useTexts(moneyTexts);
  const { totals } = bill;
  const row = (label: string, sen: number) => (
    <div key={label} className="flex justify-between gap-3 text-muted">
      <span>{label}</span>
      <span className="tabular-nums">{formatSen(sen)}</span>
    </div>
  );
  return (
    <div className="space-y-1.5 text-[13px]">
      {row(t('subtotal'), bill.grossSen)}
      {bill.discountSen > 0 && row(t('discount'), -bill.discountSen)}
      {totals.serviceChargeSen > 0 && row(t('serviceCharge'), totals.serviceChargeSen)}
      {totals.taxes.map((tax) =>
        row(t(bill.pricesIncludeTax ? 'includesSst' : 'sst', { rate: formatRate(tax.rateBp) }), tax.amountSen),
      )}
      {bill.roundingSen !== 0 && row(t('rounding'), bill.roundingSen)}
      <div className="flex justify-between gap-3 pt-1 text-[15px] font-bold text-espresso">
        <span>{t('total')}</span>
        <span className="tabular-nums">{formatSen(totals.totalSen + bill.roundingSen)}</span>
      </div>
    </div>
  );
}
