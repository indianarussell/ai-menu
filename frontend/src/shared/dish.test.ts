import { expect, test } from 'vitest';
import { matchesHalalFilter, noteChips, photoSources } from './dish';

test('chips ignore capitals', () => {
  const chips = noteChips(['Less spicy', 'Extra sambal']);
  expect(chips.filter((chip) => chip.toLowerCase() === 'less spicy')).toEqual(['Less spicy']);
});

test('only recorded dishes match the halal filter', () => {
  const match = (halalStatus: Parameters<typeof matchesHalalFilter>[0]['halalStatus']) =>
    matchesHalalFilter({ halalStatus });
  expect([match('certified'), match('muslim_friendly')]).toEqual([true, true]);
  expect([match('non_halal'), match('unspecified')]).toEqual([false, false]);
});

test('both upload formats have a small size, and pasted links do not', () => {
  expect(photoSources('/p/a-640.webp').srcSet).toBe('/p/a-320.webp 320w, /p/a-640.webp 640w');
  expect(photoSources('/p/a-640.jpg').srcSet).toBe('/p/a-320.jpg 320w, /p/a-640.jpg 640w');
  expect(photoSources('https://example.com/a.jpg')).toEqual({ src: 'https://example.com/a.jpg' });
});
