import { useState, type FormEvent } from 'react';
import { useMutation } from '@tanstack/react-query';
import { KeyRound, Pencil, Plus, Tablet, UserRound } from 'lucide-react';
import { request, type Device, type DeviceCode, type Person, type Role } from '../../api/client';
import { problemText, useDevices, usePeople, useStaffChange } from '../../api/staff';
import { useLanguage, useTexts } from '../../i18n';
import { peopleTexts } from '../../i18n/people';
import { useToast } from '../../shared/useToast';
import { Field, INPUT, PinField, PRIMARY, StaffDialog } from '../staff/StaffCard';
import AdminLayout, { Section } from './AdminLayout';

const ROLES: Role[] = ['cashier', 'waiter', 'kitchen', 'owner'];
const SMALL =
  'inline-flex items-center gap-1 rounded-lg border border-line bg-white px-2.5 py-1.5 text-[11px] font-semibold hover:bg-sand';

type Done = (message: string) => void;

/** Adds someone, or changes their name and role. */
function PersonDialog({
  person,
  onClose,
  onDone,
}: {
  person: Person | null;
  onClose: () => void;
  onDone: Done;
}) {
  const t = useTexts(peopleTexts);
  const [name, setName] = useState(person?.name ?? '');
  const [role, setRole] = useState<Role>(person?.role ?? 'cashier');
  const [isApprover, setIsApprover] = useState(person?.isApprover ?? false);
  const [pin, setPin] = useState('');
  const save = useStaffChange('people', () => {
    const body = { name, role, isApprover };
    return person
      ? request(`/admin/staff/${person.id}`, {
          method: 'PUT',
          body: { ...body, version: person.version },
        })
      : request('/admin/staff', { method: 'POST', body: { ...body, pin } });
  });

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    save.mutate(undefined, {
      onSuccess: () => {
        onDone(t('personSaved', { name }));
        onClose();
      },
    });
  }

  return (
    <StaffDialog
      icon={UserRound}
      title={person ? t('editPerson', { name: person.name }) : t('addPerson')}
      hint={t('rolesHint')}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        <Field label={t('personName')}>
          <input
            type="text"
            required
            maxLength={80}
            value={name}
            onChange={(e) => setName(e.target.value)}
            className={INPUT}
          />
        </Field>
        <Field label={t('role')}>
          <select value={role} onChange={(e) => setRole(e.target.value as Role)} className={INPUT}>
            {ROLES.map((other) => (
              <option key={other} value={other}>
                {t(`role_${other}`)}
              </option>
            ))}
          </select>
        </Field>
        {role !== 'owner' && (
          <label className="flex cursor-pointer items-center gap-2 text-[12px] font-semibold">
            <input
              type="checkbox"
              checked={isApprover}
              onChange={(e) => setIsApprover(e.target.checked)}
              className="h-4 w-4 accent-[#C2532B]"
            />
            {t('approver')}
          </label>
        )}
        {!person && <PinField label={t('pin')} value={pin} onChange={setPin} />}
        {save.error && (
          <p role="alert" className="text-[12px] font-medium text-[#B42323]">
            {problemText(save.error)}
          </p>
        )}
        <button type="submit" disabled={save.isPending} className={`w-full ${PRIMARY}`}>
          {t('save')}
        </button>
      </form>
    </StaffDialog>
  );
}

function NewPinDialog({
  person,
  onClose,
  onDone,
}: {
  person: Person;
  onClose: () => void;
  onDone: Done;
}) {
  const t = useTexts(peopleTexts);
  const [pin, setPin] = useState('');
  const save = useStaffChange('people', () =>
    request(`/admin/staff/${person.id}/pin`, { method: 'PUT', body: { pin } }),
  );
  return (
    <StaffDialog
      icon={KeyRound}
      title={t('givePinFor', { name: person.name })}
      hint={t('givePinHint')}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <form
        className="space-y-4"
        onSubmit={(e) => {
          e.preventDefault();
          save.mutate(undefined, {
            onSuccess: () => {
              onDone(t('pinGiven', { name: person.name }));
              onClose();
            },
          });
        }}
      >
        <PinField label={t('pin')} value={pin} onChange={setPin} />
        {save.error && (
          <p role="alert" className="text-[12px] font-medium text-[#B42323]">
            {problemText(save.error)}
          </p>
        )}
        <button type="submit" disabled={save.isPending} className={`w-full ${PRIMARY}`}>
          {t('save')}
        </button>
      </form>
    </StaffDialog>
  );
}

function CodeDialog({ code, onClose }: { code: DeviceCode; onClose: () => void }) {
  const t = useTexts(peopleTexts);
  const { language } = useLanguage();
  const time = new Date(code.expiresAt).toLocaleTimeString(language, {
    hour: '2-digit',
    minute: '2-digit',
  });
  return (
    <StaffDialog
      icon={Tablet}
      title={t('addDevice')}
      hint={t('addDeviceHint', { address: `${window.location.origin}/staff`, time })}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <p className="rounded-2xl border border-line bg-white py-6 text-center font-mono text-3xl font-bold tracking-[0.15em]">
        {code.code}
      </p>
    </StaffDialog>
  );
}

export default function StaffPage() {
  const t = useTexts(peopleTexts);
  const { language } = useLanguage();
  const [toast, notify] = useToast(3200);
  const { data: people = [] } = usePeople();
  const { data: devices = [] } = useDevices();
  /** `null` is a new person. */
  const [editing, setEditing] = useState<Person | null | undefined>(undefined);
  const [newPinFor, setNewPinFor] = useState<Person | null>(null);
  const [code, setCode] = useState<DeviceCode | null>(null);

  const remove = useStaffChange('people', (person: Person) =>
    request(`/admin/staff/${person.id}`, { method: 'DELETE' }),
  );
  const cancel = useStaffChange('devices', (device: Device) =>
    request(`/admin/devices/${device.id}`, { method: 'DELETE' }),
  );
  const makeCode = useMutation({
    mutationFn: () => request<DeviceCode>('/admin/devices/code', { method: 'POST' }),
    onSuccess: setCode,
    onError: (error) => notify(problemText(error)),
  });

  const nameOf = (id: string) => people.find((person) => person.id === id)?.name ?? t('someone');
  const onError = (error: Error) => notify(problemText(error));

  function handleRemove(person: Person) {
    if (!window.confirm(t('confirmRemove', { name: person.name }))) return;
    remove.mutate(person, {
      onSuccess: () => notify(t('personRemoved', { name: person.name })),
      onError,
    });
  }

  function handleCancel(device: Device) {
    if (!window.confirm(t('confirmCancelDevice', { name: device.name }))) return;
    cancel.mutate(device, {
      onSuccess: () => notify(t('deviceCancelled', { name: device.name })),
      onError,
    });
  }

  return (
    <AdminLayout title={t('staffTitle')} hint={t('staffHint')} toast={toast}>
      <Section
        title={t('people')}
        action={
          <button type="button" onClick={() => setEditing(null)} className={PRIMARY}>
            <Plus className="h-4 w-4" />
            {t('addPerson')}
          </button>
        }
      >
        <ul className="divide-y divide-line">
          {people
            .filter((person) => !person.isArchived)
            .map((person) => (
              <li
                key={person.id}
                className="flex flex-wrap items-center justify-between gap-2 py-3"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[14px] font-semibold">{person.name}</span>
                  <span className="rounded-full bg-sand px-2.5 py-0.5 text-[11px] font-semibold text-muted">
                    {t(`role_${person.role}`)}
                  </span>
                  {person.isApprover && person.role !== 'owner' && (
                    <span className="rounded-full bg-[#E9F3EC] px-2.5 py-0.5 text-[11px] font-semibold text-[#26593F]">
                      {t('approverTag')}
                    </span>
                  )}
                </div>
                <div className="flex gap-1.5">
                  <button type="button" onClick={() => setEditing(person)} className={SMALL}>
                    <Pencil className="h-3 w-3" />
                    {t('edit')}
                  </button>
                  <button type="button" onClick={() => setNewPinFor(person)} className={SMALL}>
                    <KeyRound className="h-3 w-3" />
                    {t('givePin')}
                  </button>
                  <button
                    type="button"
                    onClick={() => handleRemove(person)}
                    className={`${SMALL} text-[#B42323]`}
                  >
                    {t('remove')}
                  </button>
                </div>
              </li>
            ))}
        </ul>
      </Section>

      <Section
        title={t('devices')}
        action={
          <button
            type="button"
            disabled={makeCode.isPending}
            onClick={() => makeCode.mutate()}
            className={PRIMARY}
          >
            <Plus className="h-4 w-4" />
            {t('addDevice')}
          </button>
        }
      >
        <ul className="divide-y divide-line">
          {devices.map((device) => (
            <li key={device.id} className="flex flex-wrap items-center justify-between gap-2 py-3">
              <div>
                <p className="flex flex-wrap items-center gap-2 text-[14px] font-semibold">
                  {device.name}
                  {device.isThisOne && (
                    <span className="rounded-full bg-[#F8EAE3] px-2.5 py-0.5 text-[11px] text-terracotta-dark">
                      {t('thisDevice')}
                    </span>
                  )}
                </p>
                <p className="text-[12px] text-muted">
                  {device.signedInStaffId
                    ? t('inUseBy', { name: nameOf(device.signedInStaffId) })
                    : t('locked')}{' '}
                  ·{' '}
                  {t('lastUsed', {
                    time: new Date(device.lastUsedAt).toLocaleString(language, {
                      dateStyle: 'medium',
                      timeStyle: 'short',
                    }),
                  })}
                </p>
              </div>
              <button
                type="button"
                onClick={() => handleCancel(device)}
                className={`${SMALL} text-[#B42323]`}
              >
                {t('cancelDevice')}
              </button>
            </li>
          ))}
        </ul>
      </Section>

      {editing !== undefined && (
        <PersonDialog person={editing} onClose={() => setEditing(undefined)} onDone={notify} />
      )}
      {newPinFor && (
        <NewPinDialog person={newPinFor} onClose={() => setNewPinFor(null)} onDone={notify} />
      )}
      {code && <CodeDialog code={code} onClose={() => setCode(null)} />}
    </AdminLayout>
  );
}
