import type { Translate } from '../i18n';
import type { StaffText } from '../i18n/staff';

export const minutesSince = (time: string, nowMs: number) =>
  Math.max(0, Math.floor((nowMs - new Date(time).getTime()) / 60_000));

export function formatElapsed(minutes: number, t: Translate<StaffText>) {
  if (minutes < 1) return t('justNow');
  if (minutes < 60) return t('minutesAgo', { minutes });
  return t('hoursAgo', { hours: Math.floor(minutes / 60), minutes: minutes % 60 });
}
