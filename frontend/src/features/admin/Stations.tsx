import { useState, type FormEvent } from 'react';
import { Plus, Trash2 } from 'lucide-react';
import { request, type Station } from '../../api/client';
import { problemText, useStaffChange } from '../../api/staff';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { INPUT } from '../staff/StaffCard';
import { Section } from './AdminLayout';

type Notify = (message: string) => void;
const BUTTON =
  'inline-flex shrink-0 items-center gap-1 rounded-xl border border-line bg-cream px-4 text-[12px] font-semibold hover:bg-sand disabled:opacity-50';

/** The bar and other places that get their own kitchen tickets. */
export default function Stations({ stations, notify }: { stations: Station[]; notify: Notify }) {
  const t = useTexts(kitchenTexts);
  return (
    <Section title={t('stations')} hint={t('stationsHint')}>
      {stations.map((station) => (
        <StationRow key={`${station.id} ${station.version}`} station={station} notify={notify} />
      ))}
      <StationRow notify={notify} />
    </Section>
  );
}

/** One station, or the box for a new one. */
function StationRow({ station, notify }: { station?: Station; notify: Notify }) {
  const t = useTexts(kitchenTexts);
  const [name, setName] = useState(station?.name ?? '');
  const save = useStaffChange('menu', (body: { name: string; version?: number }) =>
    station
      ? request(`/admin/stations/${station.id}`, { method: 'PUT', body })
      : request('/admin/stations', { method: 'POST', body }),
  );
  const remove = useStaffChange('menu', (id: string) =>
    request(`/admin/stations/${id}`, { method: 'DELETE' }),
  );
  const onError = (error: Error) => notify(problemText(error));
  const label = t(station ? 'stationName' : 'newStation');

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    save.mutate(
      { name, ...(station && { version: station.version }) },
      {
        onSuccess: () => {
          notify(t('saved'));
          if (!station) setName('');
        },
        onError,
      },
    );
  }

  function handleRemove(id: string) {
    if (!window.confirm(t('confirmRemoveStation', { name }))) return;
    remove.mutate(id, { onSuccess: () => notify(t('saved')), onError });
  }

  return (
    <form onSubmit={handleSubmit} className="flex gap-2">
      <input
        type="text"
        required
        maxLength={40}
        value={name}
        aria-label={label}
        placeholder={label}
        onChange={(e) => setName(e.target.value)}
        className={INPUT}
      />
      <button
        type="submit"
        disabled={save.isPending || !name.trim() || name === station?.name}
        className={BUTTON}
      >
        {!station && <Plus className="h-3.5 w-3.5" />}
        {t(station ? 'portionsSave' : 'add')}
      </button>
      {station && (
        <button
          type="button"
          aria-label={t('removeRow', { name: station.name })}
          disabled={remove.isPending}
          onClick={() => handleRemove(station.id)}
          className={BUTTON}
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>
      )}
    </form>
  );
}
