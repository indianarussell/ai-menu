import { useState, type FormEvent } from 'react';
import { ListChecks, Plus } from 'lucide-react';
import { request, type OptionGroup, type OptionGroupInput } from '../../api/client';
import { problemText, useStaffChange } from '../../api/staff';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { DANGER, Field, INPUT, PLAIN, PRIMARY, StaffDialog } from '../staff/StaffCard';
import ChoiceRows, { fromRows, newRow, toRows } from './ChoiceRows';

type Props = {
  groups: OptionGroup[];
  onNotify: (message: string) => void;
  onClose: () => void;
};

/** Every option group of the outlet, and one of them while it is being edited. */
export default function OptionsDialog({ groups, onNotify, onClose }: Props) {
  const t = useTexts(kitchenTexts);
  /** `null` is a new one. */
  const [editing, setEditing] = useState<OptionGroup | null | undefined>(undefined);

  return (
    <StaffDialog
      icon={ListChecks}
      title={t('optionsTitle')}
      hint={t('optionsHint')}
      closeLabel={t('close')}
      onClose={onClose}
    >
      {editing !== undefined ? (
        <GroupForm
          key={editing?.id ?? 'new'}
          group={editing}
          onNotify={onNotify}
          onDone={() => setEditing(undefined)}
        />
      ) : (
        <>
          {groups.map((group) => (
            <button
              key={group.id}
              type="button"
              onClick={() => setEditing(group)}
              className="block w-full rounded-2xl border border-line bg-white p-3.5 text-left hover:border-terracotta/50"
            >
              <span className="flex items-baseline justify-between gap-2 text-[14px] font-semibold">
                {group.name}
                <span className="shrink-0 text-[11px] font-medium text-muted">
                  {t('chooseRule', { min: group.min, max: group.max })}
                </span>
              </span>
              <span className="mt-0.5 block text-[12px] text-muted">
                {group.choices.map(({ name }) => name).join(' · ')}
              </span>
            </button>
          ))}
          <button type="button" onClick={() => setEditing(null)} className={`w-full ${PRIMARY}`}>
            <Plus className="h-4 w-4" />
            {t('newGroup')}
          </button>
        </>
      )}
    </StaffDialog>
  );
}

type FormProps = {
  group: OptionGroup | null;
  onNotify: (message: string) => void;
  onDone: () => void;
};

function GroupForm({ group, onNotify, onDone }: FormProps) {
  const t = useTexts(kitchenTexts);
  const [name, setName] = useState(group?.name ?? '');
  const [nameIn, setNameIn] = useState({ ms: '', zh: '', ...group?.nameIn });
  const [min, setMin] = useState(String(group?.min ?? 0));
  const [max, setMax] = useState(String(group?.max ?? 1));
  const [rows, setRows] = useState(() => (group ? toRows(group.choices) : [newRow('0.00')]));
  const [error, setError] = useState('');
  const save = useStaffChange('menu', (body: OptionGroupInput) =>
    group
      ? request(`/menu/options/${group.id}`, { method: 'PUT', body })
      : request('/menu/options', { method: 'POST', body }),
  );
  const remove = useStaffChange('menu', (id: string) =>
    request(`/menu/options/${id}`, { method: 'DELETE' }),
  );
  const onError = (problem: Error) => setError(problemText(problem));

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const choices = fromRows(rows);
    if (!choices) {
      setError(t('badPrice'));
      return;
    }
    setError('');
    save.mutate(
      { name, nameIn, min: Number(min) || 0, max: Number(max) || 1, choices, version: group?.version },
      {
        onSuccess: () => {
          onNotify(t('groupSaved'));
          onDone();
        },
        onError,
      },
    );
  }

  function handleDelete(id: string) {
    if (!window.confirm(t('confirmDeleteGroup', { name }))) return;
    remove.mutate(id, {
      onSuccess: () => {
        onNotify(t('groupDeleted'));
        onDone();
      },
      onError,
    });
  }

  return (
    <form onSubmit={handleSubmit} className="space-y-4">
      <Field label={t('groupName')}>
        <input
          type="text"
          required
          maxLength={60}
          value={name}
          onChange={(e) => setName(e.target.value)}
          className={INPUT}
        />
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label={t('nameMs')}>
          <input
            type="text"
            maxLength={60}
            value={nameIn.ms}
            onChange={(e) => setNameIn({ ...nameIn, ms: e.target.value })}
            className={INPUT}
          />
        </Field>
        <Field label={t('nameZh')}>
          <input
            type="text"
            maxLength={60}
            value={nameIn.zh}
            onChange={(e) => setNameIn({ ...nameIn, zh: e.target.value })}
            className={INPUT}
          />
        </Field>
        <Field label={t('atLeast')} hint={t('minHint')}>
          <input
            type="number"
            min="0"
            max="20"
            value={min}
            onChange={(e) => setMin(e.target.value)}
            className={INPUT}
          />
        </Field>
        <Field label={t('atMost')}>
          <input
            type="number"
            min="1"
            max="20"
            value={max}
            onChange={(e) => setMax(e.target.value)}
            className={INPUT}
          />
        </Field>
      </div>
      <ChoiceRows
        rows={rows}
        nameLabel={t('choiceName')}
        priceLabel={t('choicePrice')}
        addLabel={t('addChoice')}
        onChange={setRows}
      />
      {error && (
        <p role="alert" className="text-[12px] font-medium text-[#B42323]">
          {error}
        </p>
      )}
      <button type="submit" disabled={save.isPending} className={`w-full ${PRIMARY}`}>
        {t('saveGroup')}
      </button>
      <div className="grid grid-cols-2 gap-2">
        <button type="button" onClick={onDone} className={PLAIN}>
          {t('back')}
        </button>
        {group && (
          <button
            type="button"
            disabled={remove.isPending}
            onClick={() => handleDelete(group.id)}
            className={DANGER}
          >
            {t('deleteGroup')}
          </button>
        )}
      </div>
    </form>
  );
}
