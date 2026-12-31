import { expect, test } from 'vitest';
import { formatRate, formatSen, parseSen, previewTotals } from './money';

test('reads and writes ringgit without decimals going wrong', () => {
  expect(parseSen('18.90')).toBe(1890);
  expect(parseSen('0.7')).toBe(70);
  expect(parseSen(' 12 ')).toBe(1200);
  for (const bad of ['', '-1', '1.234', 'abc', '1,50']) expect(parseSen(bad)).toBeNull();
  expect(formatSen(1890)).toBe('RM 18.90');
  expect(formatSen(-5)).toBe('-RM 0.05');
  expect(formatRate(750)).toBe('7.5%');
});

test('the preview adds service charge and SST like the server', () => {
  const totals = previewTotals(
    [
      { unitPriceSen: 1890, quantity: 2, taxClass: 'fnb' },
      { unitPriceSen: 1650, quantity: 1, taxClass: 'fnb' },
      { unitPriceSen: 2000, quantity: 1, taxClass: 'alcohol_tobacco' },
    ],
    {
      serviceChargeBp: 1000,
      taxes: [{ class: 'fnb', rateBp: 600 }, { class: 'alcohol_tobacco', rateBp: 800 }],
    },
  );
  expect(totals.netSen).toBe(7430);
  expect(totals.serviceChargeSen).toBe(743);
  expect(totals.taxes.map((tax) => tax.amountSen)).toEqual([326, 160]);
  expect(totals.totalSen).toBe(8659);
});

test('no SST without a rate', () => {
  const line = { unitPriceSen: 1000, quantity: 1, taxClass: 'fnb' };
  expect(previewTotals([line], undefined)).toMatchObject({ taxes: [], totalSen: 1000 });
});
