import type { Outlet, Totals } from '../api/client';

export function formatSen(sen: number): string {
  const sign = sen < 0 ? '-' : '';
  const abs = Math.abs(sen);
  return `${sign}RM ${Math.floor(abs / 100)}.${String(abs % 100).padStart(2, '0')}`;
}

/** Reads "18.90" as 1890 without going through a decimal number. */
export function parseSen(text: string): number | null {
  const match = /^\s*(\d{1,6})(?:\.(\d{1,2}))?\s*$/.exec(text);
  if (!match) return null;
  return Number(match[1]) * 100 + Number((match[2] ?? '').padEnd(2, '0'));
}

export const formatRate = (basisPoints: number) => `${basisPoints / 100}%`;

/** Rounds half up, like the server. */
const share = (sen: number, basisPoints: number) =>
  Math.floor((sen * basisPoints * 2 + 10_000) / 20_000);

type PreviewLine = { unitPriceSen: number; quantity: number; taxClass: string };
type Rates = Pick<Outlet, 'serviceChargeBp' | 'taxes' | 'pricesIncludeTax'>;

/** The tax inside a price that already holds it. */
const taxInside = (sen: number, basisPoints: number) =>
  Math.floor((sen * basisPoints * 2 + 10_000 + basisPoints) / (2 * (10_000 + basisPoints)));

/**
 * What a basket will probably cost, shown until the server answers. The
 * server's figure is always the real one.
 */
export function previewTotals(lines: PreviewLine[], rates: Rates | undefined): Totals {
  const sum = (list: PreviewLine[]) =>
    list.reduce((total, line) => total + line.unitPriceSen * line.quantity, 0);
  const taxOf = rates?.pricesIncludeTax ? taxInside : share;
  const taxes = (rates?.taxes ?? [])
    .map(({ class: taxClass, rateBp }) => ({
      class: taxClass,
      rateBp,
      amountSen: taxOf(sum(lines.filter((line) => line.taxClass === taxClass)), rateBp),
    }))
    .filter((tax) => tax.amountSen > 0);
  const taxSen = taxes.reduce((total, tax) => total + tax.amountSen, 0);
  const netSen = sum(lines) - (rates?.pricesIncludeTax ? taxSen : 0);
  const serviceChargeSen = share(netSen, rates?.serviceChargeBp ?? 0);
  return { netSen, serviceChargeSen, taxes, totalSen: netSen + serviceChargeSen + taxSen };
}
