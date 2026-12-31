import { useState, type FormEvent } from 'react';
import { Armchair, Pencil, Plus, Trash2 } from 'lucide-react';
import type { FloorTable, Zone } from '../../api/client';
import { problemText } from '../../api/staff';
import { useFloor, useTableChange } from '../../api/tables';
import { useTexts } from '../../i18n';
import { tableTexts } from '../../i18n/tables';
import { useToast } from '../../shared/useToast';
import { DANGER, Field, INPUT, PLAIN, PRIMARY, StaffDialog } from '../staff/StaffCard';
import { byLabel, parseLabels } from '../tables/floor';
import AdminLayout, { Section } from './AdminLayout';

type Notify = (message: string) => void;

/** One zone's name with its buttons, or an empty row for a new one. */
function ZoneRow({ zone, notify }: { zone?: Zone; notify: Notify }) {
  const t = useTexts(tableTexts);
  const [name, setName] = useState(zone?.name ?? '');
  const change = useTableChange();
  const done = {
    onSuccess: () => {
      notify(t('planSaved'));
      if (!zone) setName('');
    },
    onError: (error: Error) => notify(problemText(error)),
  };

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    change.mutate(
      zone
        ? { path: `/admin/zones/${zone.id}`, method: 'PUT', body: { name, version: zone.version } }
        : { path: '/admin/zones', body: { name } },
      done,
    );
  }

  function handleRemove(zone: Zone) {
    if (!window.confirm(t('confirmRemoveZone', { name: zone.name }))) return;
    change.mutate({ path: `/admin/zones/${zone.id}`, method: 'DELETE' }, done);
  }

  return (
    <form onSubmit={handleSubmit} className="flex gap-2">
      <input
        type="text"
        required
        maxLength={60}
        value={name}
        aria-label={zone ? zone.name : t('newZone')}
        placeholder={t('newZone')}
        onChange={(e) => setName(e.target.value)}
        className={INPUT}
      />
      <button
        type="submit"
        disabled={change.isPending || name.trim() === (zone?.name ?? '')}
        className={PLAIN}
      >
        {zone ? t('save') : t('add')}
      </button>
      {zone && (
        <button
          type="button"
          aria-label={t('confirmRemoveZone', { name: zone.name })}
          disabled={change.isPending}
          onClick={() => handleRemove(zone)}
          className={DANGER}
        >
          <Trash2 className="h-4 w-4" />
        </button>
      )}
    </form>
  );
}

type DialogProps = { zones: Zone[]; notify: Notify; onClose: () => void };

function TableDialog({ table, zones, notify, onClose }: DialogProps & { table: FloorTable | null }) {
  const t = useTexts(tableTexts);
  const [label, setLabel] = useState(table?.label ?? '');
  const [zoneId, setZoneId] = useState(table?.zoneId ?? zones[0]?.id ?? '');
  const [error, setError] = useState('');
  const change = useTableChange();
  const done = {
    onSuccess: () => {
      notify(t('planSaved'));
      onClose();
    },
    onError: (problem: Error) => setError(problemText(problem)),
  };

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (table) {
      const body = { label, zoneId, version: table.version };
      change.mutate({ path: `/admin/tables/${table.id}`, method: 'PUT', body }, done);
      return;
    }
    const labels = parseLabels(label);
    if (labels) change.mutate({ path: '/admin/tables', body: { zoneId, labels } }, done);
    else setError(t('badRange'));
  }

  function handleRemove(table: FloorTable) {
    if (!window.confirm(t('confirmRemoveTable', { name: t('table', { table: table.label }) }))) return;
    change.mutate({ path: `/admin/tables/${table.id}`, method: 'DELETE' }, done);
  }

  return (
    <StaffDialog
      icon={Armchair}
      title={table ? t('editTable', { name: t('table', { table: table.label }) }) : t('addTables')}
      hint={t(table ? 'planTitle' : 'addTablesHint')}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        <Field label={t(table ? 'tableName' : 'tableNames')}>
          <input
            type="text"
            required
            maxLength={table ? 10 : 300}
            placeholder={table ? '' : '1-12'}
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            className={INPUT}
          />
        </Field>
        <Field label={t('zone')}>
          <select value={zoneId} onChange={(e) => setZoneId(e.target.value)} className={INPUT}>
            {zones.map((zone) => (
              <option key={zone.id} value={zone.id}>
                {zone.name}
              </option>
            ))}
          </select>
        </Field>
        {error && (
          <p role="alert" className="text-[12px] font-medium text-[#B42323]">
            {error}
          </p>
        )}
        <button type="submit" disabled={change.isPending} className={`w-full ${PRIMARY}`}>
          {t('save')}
        </button>
        {table && (
          <button
            type="button"
            disabled={change.isPending}
            onClick={() => handleRemove(table)}
            className={`w-full ${DANGER}`}
          >
            {t('remove')}
          </button>
        )}
      </form>
    </StaffDialog>
  );
}

export default function TablesPage() {
  const t = useTexts(tableTexts);
  const [toast, notify] = useToast(3200);
  const { data: floor } = useFloor();
  /** `null` adds tables. */
  const [editing, setEditing] = useState<FloorTable | null | undefined>(undefined);
  const zones = floor?.zones ?? [];

  return (
    <AdminLayout title={t('planTitle')} hint={t('planHint')} toast={toast}>
      <Section title={t('zones')}>
        {zones.map((zone) => (
          <ZoneRow key={`${zone.id} ${zone.version}`} zone={zone} notify={notify} />
        ))}
        <ZoneRow notify={notify} />
      </Section>
      {zones.length > 0 && (
        <Section
          title={t('planTitle')}
          action={
            <button type="button" onClick={() => setEditing(null)} className={PRIMARY}>
              <Plus className="h-4 w-4" />
              {t('addTables')}
            </button>
          }
        >
          {zones.map((zone) => {
            const tables = floor?.tables.filter((table) => table.zoneId === zone.id) ?? [];
            return (
              <div key={zone.id}>
                <h3 className="mb-2 text-[12px] font-semibold text-muted">{zone.name}</h3>
                {tables.length === 0 && (
                  <p className="text-[13px] text-muted">{t('noZoneTables')}</p>
                )}
                <div className="grid grid-cols-3 gap-2 sm:grid-cols-6">
                  {[...tables].sort(byLabel).map((table) => (
                    <button
                      key={table.id}
                      type="button"
                      aria-label={t('editTable', { name: t('table', { table: table.label }) })}
                      onClick={() => setEditing(table)}
                      className={`${PLAIN} min-h-[44px] px-2`}
                    >
                      <span className="truncate">{table.label}</span>
                      <Pencil className="h-3 w-3 shrink-0 text-muted" />
                    </button>
                  ))}
                </div>
              </div>
            );
          })}
        </Section>
      )}
      {editing !== undefined && (
        <TableDialog
          table={editing}
          zones={zones}
          notify={notify}
          onClose={() => setEditing(undefined)}
        />
      )}
    </AdminLayout>
  );
}
