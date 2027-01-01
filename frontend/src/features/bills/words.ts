import type { Bill } from '../../api/client';
import { type Translate } from '../../i18n';
import type { MoneyText } from '../../i18n/money';

/** What to call one part of a divided bill: a name, a guest, or a number. */
export function partName(bill: Bill, index: number, t: Translate<MoneyText>): string {
  const part = bill.parts[index];
  if (part?.name) return part.name;
  if (part?.guestNumber) return t('guest', { number: part.guestNumber });
  if (bill.split === 'by_guest') return t('shared');
  return t('person', { number: index + 1 });
}

export const formatTime = (time: string) =>
  new Date(time).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
