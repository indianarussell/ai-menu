import { expect, test } from 'vitest';
import { byLabel, parseLabels } from './floor';

test('a range or a list becomes table names', () => {
  expect(parseLabels('1-4')).toEqual(['1', '2', '3', '4']);
  expect(parseLabels(' 9 – 11 ')).toEqual(['9', '10', '11']);
  expect(parseLabels('VIP 1, VIP 2,')).toEqual(['VIP 1', 'VIP 2']);
  expect(parseLabels('A-1')).toEqual(['A-1']);
  for (const wrong of ['', ' , ', '12-1', '1-900', 'The long table']) {
    expect(parseLabels(wrong)).toBeNull();
  }
});

test('table 2 comes before table 10', () => {
  const labels = ['10', '2', 'VIP 1'].map((label) => ({ label }));
  expect(labels.sort(byLabel).map(({ label }) => label)).toEqual(['2', '10', 'VIP 1']);
});
