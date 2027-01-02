import { useState } from 'react';
import type { AuditEntry } from '../../api/client';
import { problemText, useAuditLog, usePeople } from '../../api/staff';
import { useLanguage, useTexts, type Translate } from '../../i18n';
import { isPeopleText, peopleTexts, type PeopleText } from '../../i18n/people';
import { formatRate, formatSen } from '../../shared/money';
import { INPUT, PLAIN } from '../staff/StaffCard';
import AdminLayout from './AdminLayout';

/** The log stores plain values. This makes them readable. */
function readable(field: string, value: string | undefined, t: Translate<PeopleText>): string {
  if (value === undefined || value === '') return t('empty');
  if (field.endsWith('_sen')) return formatSen(Number(value));
  if (field.endsWith('_bp')) return formatRate(Number(value));
  if (value === 'true') return t('yes');
  if (value === 'false') return t('no');
  // Fixed words such as a role have their own text: `role_owner`.
  const word = `${field}_${value}`;
  return isPeopleText(word) ? t(word) : value;
}

function fieldName(field: string, t: Translate<PeopleText>): string {
  const key = `field_${field}`;
  return isPeopleText(key) ? t(key) : field.replaceAll('_', ' ');
}

function Entry({ entry, nameOf }: { entry: AuditEntry; nameOf: (id: string) => string }) {
  const t = useTexts(peopleTexts);
  const action = `log_${entry.action.replace('.', '_')}`;
  return (
    <li className="py-3">
      <div className="flex items-baseline justify-between gap-3">
        <p className="text-[13px]">
          <span className="font-semibold">
            {isPeopleText(action) ? t(action) : entry.action} {entry.target}
          </span>
        </p>
        <time dateTime={entry.at} className="shrink-0 tabular-nums text-[12px] text-muted">
          {new Date(entry.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
        </time>
      </div>
      <p className="text-[12px] text-muted">
        {entry.staffId
          ? nameOf(entry.staffId)
          : entry.deviceId || entry.after.computer
            ? ''
            : t('bySetup')}
        {entry.approverId && ` · ${t('approvedBy', { name: nameOf(entry.approverId) })}`}
      </p>
      {Object.keys(entry.after).length > 0 && (
        <ul className="mt-1.5 space-y-0.5 text-[12px]">
          {Object.entries(entry.after).map(([field, value]) => (
            <li key={field} className="break-words">
              <span className="text-muted">{fieldName(field, t)}: </span>
              {field in entry.before && (
                <span className="text-muted line-through">
                  {readable(field, entry.before[field], t)}
                </span>
              )}{' '}
              <span className="font-medium">{readable(field, value, t)}</span>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

export default function AuditPage() {
  const t = useTexts(peopleTexts);
  const { language } = useLanguage();
  const [day, setDay] = useState('');
  const [who, setWho] = useState('');
  const { data: people = [] } = usePeople();
  const { data, error, hasNextPage, fetchNextPage, isFetchingNextPage } = useAuditLog(day);
  const nameOf = (id: string) => people.find((person) => person.id === id)?.name ?? t('someone');

  const entries = (data?.pages ?? [])
    .flatMap((page) => page.entries)
    .filter((entry) => !who || entry.staffId === who || entry.approverId === who);

  return (
    <AdminLayout title={t('logTitle')} hint={t('logHint')} toast={null}>
      <div className="grid gap-3 sm:grid-cols-2">
        <input
          type="date"
          lang={language}
          aria-label={t('day')}
          value={day || (data?.pages[0]?.date ?? '')}
          onChange={(e) => setDay(e.target.value)}
          className={INPUT}
        />
        <select
          aria-label={t('people')}
          value={who}
          onChange={(e) => setWho(e.target.value)}
          className={INPUT}
        >
          <option value="">{t('everyone')}</option>
          {people.map((person) => (
            <option key={person.id} value={person.id}>
              {person.name}
            </option>
          ))}
        </select>
      </div>
      <section className="rounded-2xl border border-line bg-white px-5 py-2">
        {error && <p className="py-8 text-center text-[13px]">{problemText(error)}</p>}
        {data && entries.length === 0 && (
          <p className="py-8 text-center text-[13px] text-muted">{t('logEmpty')}</p>
        )}
        <ul className="divide-y divide-line">
          {entries.map((entry) => (
            <Entry key={entry.id} entry={entry} nameOf={nameOf} />
          ))}
        </ul>
        {hasNextPage && (
          <button
            type="button"
            disabled={isFetchingNextPage}
            onClick={() => void fetchNextPage()}
            className={`my-3 w-full ${PLAIN}`}
          >
            {t('loadMore')}
          </button>
        )}
      </section>
    </AdminLayout>
  );
}
