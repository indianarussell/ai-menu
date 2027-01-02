import { useEffect, useState } from 'react';
import { ShieldCheck } from 'lucide-react';
import PinPad from '@pos/features/staff/PinPad';
import { StaffDialog } from '@pos/features/staff/StaffCard';
import { useTexts } from '@pos/i18n';
import { core, problemText, useAction, type Approval, type Manager } from './core';
import { texts } from './texts';

type Props = {
  title: string;
  hint: string;
  action: (approval: Approval) => Promise<unknown>;
  onDone: () => void;
  onClose: () => void;
};

/** A manager chooses their name and types their PIN, for this one change. */
export default function ApprovalDialog({ title, hint, action, onDone, onClose }: Props) {
  const t = useTexts(texts);
  const [managers, setManagers] = useState<Manager[]>([]);
  const [chosen, setChosen] = useState<Manager | null>(null);
  const [offline, setOffline] = useState('');
  const { isBusy, problem, run, clear } = useAction();

  useEffect(() => {
    core.managers().then(
      (found) => {
        setManagers(found);
        if (found.length === 1) setChosen(found[0]!);
      },
      (error) => setOffline(problemText(error)),
    );
  }, []);

  return (
    <StaffDialog
      icon={ShieldCheck}
      title={title}
      hint={`${hint} ${t('approveHint')}`}
      closeLabel={t('close')}
      onClose={onClose}
    >
      {offline && (
        <p role="alert" className="text-[13px] font-medium text-[#B42323]">
          {offline}
        </p>
      )}
      {managers.length > 1 && (
        <div className="grid grid-cols-2 gap-2">
          {managers.map((manager) => (
            <button
              key={manager.id}
              type="button"
              aria-pressed={chosen?.id === manager.id}
              onClick={() => {
                clear();
                setChosen(manager);
              }}
              className={`min-h-[44px] truncate rounded-xl border px-3 text-[13px] font-semibold transition ${
                chosen?.id === manager.id
                  ? 'border-terracotta bg-terracotta text-white'
                  : 'border-[#E6DDD0] bg-white text-[#3B312A] hover:border-terracotta/50'
              }`}
            >
              {manager.name}
            </button>
          ))}
        </div>
      )}
      {chosen && (
        <PinPad
          key={chosen.id}
          name={chosen.name}
          busy={isBusy}
          error={problem}
          onStart={clear}
          onComplete={(pin) => void run(() => action({ staffId: chosen.id, pin }), onDone)}
        />
      )}
    </StaffDialog>
  );
}
