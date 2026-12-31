import { useState, type FormEvent } from 'react';
import { useMutation } from '@tanstack/react-query';
import { UserRound } from 'lucide-react';
import { request } from '../../api/client';
import { problemText, signOut, useDoorChange } from '../../api/staff';
import { useTexts } from '../../i18n';
import { peopleTexts } from '../../i18n/people';
import { useMe } from './me';
import { PinField, PLAIN, PRIMARY, StaffDialog } from './StaffCard';

/** Shows who is signed in. Tap it to hand the device over. */
export default function PersonButton({ onNotify }: { onNotify: (message: string) => void }) {
  const t = useTexts(peopleTexts);
  const me = useMe();
  const [open, setOpen] = useState(false);
  const [changing, setChanging] = useState(false);
  const [oldPin, setOldPin] = useState('');
  const [newPin, setNewPin] = useState('');
  const leave = useDoorChange(signOut);
  const save = useMutation({
    mutationFn: () => request('/staff/pin', { method: 'PUT', body: { oldPin, newPin } }),
    onSuccess: () => {
      close();
      onNotify(t('pinSaved'));
    },
  });

  function close() {
    setOpen(false);
    setChanging(false);
    setOldPin('');
    setNewPin('');
    save.reset();
  }

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    save.mutate();
  }

  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        aria-label={t('personButton', { name: me.name })}
        className="inline-flex max-w-[160px] items-center gap-1.5 rounded-full border border-[#DDD1C0] bg-white px-3 py-1.5 text-[12px] font-semibold text-[#1F1916] hover:border-[#C2532B]/50"
      >
        <UserRound className="h-3.5 w-3.5 shrink-0" />
        <span className="truncate">{me.name}</span>
      </button>
      {open && (
        <StaffDialog
          icon={UserRound}
          title={me.name}
          hint={t(`role_${me.role}`)}
          closeLabel={t('close')}
          onClose={close}
        >
          {changing ? (
            <form onSubmit={handleSubmit} className="space-y-4">
              <PinField label={t('oldPin')} value={oldPin} onChange={setOldPin} />
              <PinField label={t('newPin')} value={newPin} onChange={setNewPin} />
              {save.error && (
                <p role="alert" className="text-[12px] font-medium text-[#B42323]">
                  {problemText(save.error)}
                </p>
              )}
              <button type="submit" disabled={save.isPending} className={`w-full ${PRIMARY}`}>
                {t('save')}
              </button>
            </form>
          ) : (
            <div className="grid gap-2">
              <button
                type="button"
                disabled={leave.isPending}
                onClick={() => leave.mutate(undefined)}
                className={PRIMARY}
              >
                {t('switchPerson')}
              </button>
              <button type="button" onClick={() => setChanging(true)} className={PLAIN}>
                {t('changePin')}
              </button>
            </div>
          )}
        </StaffDialog>
      )}
    </>
  );
}
