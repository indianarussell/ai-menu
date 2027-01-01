import { useState } from 'react';
import { Gauge } from 'lucide-react';
import { request, type Service, type ServiceInput } from '../../api/client';
import { useOutlet } from '../../api/queries';
import { problemText, useStaffChange } from '../../api/staff';
import { useTexts } from '../../i18n';
import { kitchenTexts } from '../../i18n/kitchen';
import { Field, INPUT, PRIMARY, StaffDialog } from '../staff/StaffCard';
import { useMe } from '../staff/me';

const MODES = ['normal', 'busy', 'paused'] as const;
const EXTRA_MINUTES = [5, 10, 15, 20, 30, 45, 60];
const DURATIONS = [15, 30, 60, 120, 240, 480];
const COLOURS: Record<Service['mode'], string> = {
  normal: 'border-[#DDD1C0] bg-white text-espresso',
  busy: 'border-[#F0D6A8] bg-[#FFF1DF] text-[#84500B]',
  paused: 'border-[#F0CFCB] bg-[#FDECEC] text-[#B42323]',
};

/** How busy the kitchen is, for everyone who may change it. */
export default function ServiceButton({ onNotify }: { onNotify: (message: string) => void }) {
  const t = useTexts(kitchenTexts);
  const { can } = useMe();
  const { data: outlet } = useOutlet();
  const [isOpen, setIsOpen] = useState(false);
  if (!outlet || !can('set_busy_mode')) return null;
  const { mode, until } = outlet.service;
  const end =
    until && new Date(until).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });

  return (
    <>
      <button
        type="button"
        onClick={() => setIsOpen(true)}
        aria-label={t('serviceButton', { mode: t(mode) })}
        className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-[12px] font-semibold hover:border-terracotta/50 ${COLOURS[mode]}`}
      >
        <Gauge className="h-3.5 w-3.5" />
        {t(mode)}
        {end && <span className="font-medium">{t('until', { time: end })}</span>}
      </button>
      {isOpen && (
        <ServiceDialog service={outlet.service} onNotify={onNotify} onClose={() => setIsOpen(false)} />
      )}
    </>
  );
}

type Props = { service: Service; onNotify: (message: string) => void; onClose: () => void };

function ServiceDialog({ service, onNotify, onClose }: Props) {
  const t = useTexts(kitchenTexts);
  const [mode, setMode] = useState(service.mode);
  const [extraMinutes, setExtraMinutes] = useState(service.extraMinutes || 10);
  const [forMinutes, setForMinutes] = useState(30);
  const save = useStaffChange('outlet', (body: ServiceInput) =>
    request('/service', { method: 'PUT', body }),
  );

  const handleSave = () =>
    save.mutate(
      {
        mode,
        extraMinutes: mode === 'busy' ? extraMinutes : 0,
        forMinutes: mode === 'normal' ? 0 : forMinutes,
      },
      {
        onSuccess: () => {
          onNotify(t('serviceSaved', { mode: t(mode) }));
          onClose();
        },
      },
    );

  return (
    <StaffDialog
      icon={Gauge}
      title={t('serviceTitle')}
      hint={t('serviceHint')}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <div className="space-y-2">
        {MODES.map((other) => (
          <label
            key={other}
            className={`flex cursor-pointer items-start gap-2.5 rounded-xl border bg-white p-3.5 text-[13px] font-semibold ${
              mode === other ? 'border-terracotta' : 'border-line'
            }`}
          >
            <input
              type="radio"
              name="service"
              checked={mode === other}
              onChange={() => setMode(other)}
              className="mt-0.5 h-4 w-4 shrink-0 accent-[#C2532B]"
            />
            <span>
              {t(other)}
              <span className="mt-0.5 block text-[12px] font-normal text-muted">
                {t(`${other}Hint`)}
              </span>
            </span>
          </label>
        ))}
      </div>
      {mode === 'busy' && (
        <Field label={t('extraMinutes')}>
          <select
            value={extraMinutes}
            onChange={(e) => setExtraMinutes(Number(e.target.value))}
            className={INPUT}
          >
            {EXTRA_MINUTES.map((count) => (
              <option key={count} value={count}>
                {t('minutes', { count })}
              </option>
            ))}
          </select>
        </Field>
      )}
      {mode !== 'normal' && (
        <Field label={t('forHowLong')}>
          <select
            value={forMinutes}
            onChange={(e) => setForMinutes(Number(e.target.value))}
            className={INPUT}
          >
            {DURATIONS.map((count) => (
              <option key={count} value={count}>
                {count < 60 ? t('minutes', { count }) : t('hours', { count: count / 60 })}
              </option>
            ))}
          </select>
        </Field>
      )}
      {save.error && (
        <p role="alert" className="text-[12px] font-medium text-[#B42323]">
          {problemText(save.error)}
        </p>
      )}
      <button type="button" disabled={save.isPending} onClick={handleSave} className={`w-full ${PRIMARY}`}>
        {t('apply')}
      </button>
    </StaffDialog>
  );
}
