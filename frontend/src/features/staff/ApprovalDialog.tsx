import { useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import { ShieldCheck } from 'lucide-react';
import { request, type PersonName } from '../../api/client';
import { problemText, type WaitingApproval } from '../../api/staff';
import { useTexts } from '../../i18n';
import { peopleTexts } from '../../i18n/people';
import { formatSen } from '../../shared/money';
import { useMe } from './me';
import PinPad from './PinPad';
import { StaffDialog } from './StaffCard';

/** A manager comes over and types their PIN. It allows this one change only. */
export default function ApprovalDialog({ waiting }: { waiting: WaitingApproval }) {
  const t = useTexts(peopleTexts);
  const { managers } = useMe();
  const [manager, setManager] = useState<PersonName | null>(
    managers.length === 1 ? managers[0]! : null,
  );
  const ask = useMutation({
    mutationFn: ({ staffId, pin }: { staffId: string; pin: string }) =>
      request<{ id: string }>('/staff/approvals', {
        method: 'POST',
        body: {
          action: waiting.action,
          targetId: waiting.targetId,
          amountSen: waiting.amountSen,
          staffId,
          pin,
        },
      }),
    onSuccess: ({ id }) => waiting.approve(id),
  });

  return (
    <StaffDialog
      icon={ShieldCheck}
      title={t('approveTitle')}
      hint={t(`approve_${waiting.action}`, { amount: formatSen(waiting.amountSen) })}
      closeLabel={t('close')}
      onClose={waiting.giveUp}
    >
      {managers.length === 0 && <p className="text-[13px]">{t('noManagers')}</p>}
      {managers.length > 1 && (
        <div>
          <p className="mb-2 text-[12px] font-semibold">{t('approveWho')}</p>
          <div className="grid grid-cols-2 gap-2">
            {managers.map((other) => (
              <button
                key={other.id}
                type="button"
                aria-pressed={manager?.id === other.id}
                onClick={() => {
                  ask.reset();
                  setManager(other);
                }}
                className={`min-h-[44px] truncate rounded-xl border px-3 text-[13px] font-semibold transition ${
                  manager?.id === other.id
                    ? 'border-terracotta bg-terracotta text-white'
                    : 'border-[#E6DDD0] bg-white text-[#3B312A] hover:border-terracotta/50'
                }`}
              >
                {other.name}
              </button>
            ))}
          </div>
        </div>
      )}
      {manager && (
        <PinPad
          key={manager.id}
          name={manager.name}
          busy={ask.isPending || ask.isSuccess}
          error={ask.error ? problemText(ask.error) : ''}
          onStart={ask.reset}
          onComplete={(pin) => ask.mutate({ staffId: manager.id, pin })}
        />
      )}
      <button
        type="button"
        onClick={waiting.giveUp}
        className="w-full text-center text-[12px] font-semibold text-muted hover:text-espresso"
      >
        {t('cancel')}
      </button>
    </StaffDialog>
  );
}
