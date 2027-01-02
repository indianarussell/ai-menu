import { useState } from 'react';
import { useMutation } from '@tanstack/react-query';
import { Monitor, Plus } from 'lucide-react';
import type { DeviceCode, PrintAgent } from '../../api/client';
import { makePrintCode, useDisconnect, usePrinting, useSetRoute } from '../../api/printing';
import { problemText } from '../../api/staff';
import { useLanguage, useTexts } from '../../i18n';
import { printingTexts } from '../../i18n/printing';
import { useToast } from '../../shared/useToast';
import { INPUT, StaffDialog } from '../staff/StaffCard';
import AdminLayout, { Section } from './AdminLayout';

/** Three missed reports, as on the server. */
const SILENT_MS = 90_000;
const SMALL =
  'inline-flex items-center gap-1 rounded-lg border border-line bg-white px-2.5 py-1.5 text-[11px] font-semibold hover:bg-sand';
const PILL = 'rounded-full px-2 py-0.5 text-[10px] font-semibold';
const GOOD = 'bg-[#E9F3EC] text-[#26593F]';
const BAD = 'bg-[#FDECEC] text-[#B42323]';
const PLAIN = 'bg-[#FFF1DF] text-[#9A5A0A]';

const useTime = () => {
  const { language } = useLanguage();
  return (at: string) =>
    new Date(at).toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit' });
};

function CodeDialog({ code, onClose }: { code: DeviceCode; onClose: () => void }) {
  const t = useTexts(printingTexts);
  const time = useTime();
  return (
    <StaffDialog
      icon={Monitor}
      title={t('connect')}
      hint={t('connectHint', { time: time(code.expiresAt) })}
      closeLabel={t('done')}
      onClose={onClose}
    >
      <dl className="space-y-3">
        <div>
          <dt className="text-[12px] font-semibold text-muted">{t('address')}</dt>
          <dd className="mt-1 break-all rounded-2xl border border-line bg-white px-4 py-3 text-center text-[14px] font-semibold">
            {window.location.host}
          </dd>
        </div>
        <div>
          <dt className="text-[12px] font-semibold text-muted">{t('code')}</dt>
          <dd className="mt-1 rounded-2xl border border-line bg-white py-6 text-center font-mono text-3xl font-bold tracking-[0.15em]">
            {code.code}
          </dd>
        </div>
      </dl>
    </StaffDialog>
  );
}

export default function PrintingPage() {
  const t = useTexts(printingTexts);
  const time = useTime();
  const [toast, notify] = useToast(3200);
  const { data } = usePrinting();
  const [code, setCode] = useState<DeviceCode | null>(null);
  const onError = (error: Error) => notify(problemText(error));
  const makeCode = useMutation({ mutationFn: makePrintCode, onSuccess: setCode, onError });
  const disconnect = useDisconnect();
  const setRoute = useSetRoute();

  const isHere = (agent: PrintAgent) => Date.now() - Date.parse(agent.lastSeenAt) < SILENT_MS;
  function handleDisconnect(agent: PrintAgent) {
    if (!window.confirm(t('disconnectAsk', { name: agent.name }))) return;
    disconnect.mutate(agent.id, {
      onSuccess: () => notify(t('disconnected', { name: agent.name })),
      onError,
    });
  }

  return (
    <AdminLayout title={t('title')} hint={t('hint')} toast={toast}>
      <Section
        title={t('computers')}
        hint={t('computersHint')}
        action={
          <button
            type="button"
            disabled={makeCode.isPending}
            onClick={() => makeCode.mutate()}
            className={SMALL}
          >
            <Plus className="h-3 w-3" />
            {t('connect')}
          </button>
        }
      >
        {data?.agents.length === 0 && <p className="text-[13px] text-muted">{t('noComputers')}</p>}
        <ul className="divide-y divide-line">
          {data?.agents.map((agent) => {
            const printers = data.printers.filter(({ agentId }) => agentId === agent.id);
            return (
              <li key={agent.id} className="space-y-2 py-3 first:pt-0 last:pb-0">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <p className="flex flex-wrap items-center gap-2 text-[14px] font-semibold">
                      {agent.name}
                      {isHere(agent) && <span className={`${PILL} ${GOOD}`}>{t('seenNow')}</span>}
                      {agent.needsUpdate && (
                        <span className={`${PILL} ${PLAIN}`}>{t('needsUpdate')}</span>
                      )}
                    </p>
                    {!isHere(agent) && (
                      <p className="text-[12px] text-muted">
                        {t('seenAt', { time: time(agent.lastSeenAt) })}
                      </p>
                    )}
                  </div>
                  <button type="button" onClick={() => handleDisconnect(agent)} className={SMALL}>
                    {t('disconnect')}
                  </button>
                </div>
                {printers.length === 0 && (
                  <p className="text-[12px] text-muted">{t('noPrinters')}</p>
                )}
                <ul className="space-y-1.5">
                  {printers.map(({ id, name, paperDots, status }) => (
                    <li
                      key={id}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-cream px-3 py-2"
                    >
                      <p className="text-[13px] font-medium">
                        {name}{' '}
                        <span className="text-[12px] text-muted">
                          {t('paper', { mm: paperDots === 384 ? 58 : 80 })}
                        </span>
                      </p>
                      {isHere(agent) && (
                        <span
                          className={`${PILL} ${
                            status === 'ready' ? GOOD : status === 'unknown' ? PLAIN : BAD
                          }`}
                        >
                          {t(`state_${status}`)}
                        </span>
                      )}
                    </li>
                  ))}
                </ul>
              </li>
            );
          })}
        </ul>
      </Section>

      {data && data.printers.length > 0 && (
        <Section title={t('routes')} hint={t('routesHint')}>
          <div className="space-y-3">
            {data.routes.map(({ purpose, stationName, printerId }) => {
              const isOwn = purpose === 'kitchen' || purpose === 'backup';
              const label = isOwn ? t(purpose) : stationName;
              const none =
                purpose === 'kitchen' ? 'nothing' : purpose === 'backup' ? 'noBackup' : 'sameAsKitchen';
              return (
                <div key={purpose}>
                  <label className="grid items-center gap-2 sm:grid-cols-[10rem_1fr]">
                    <span className="text-[13px] font-semibold">{label}</span>
                    <select
                      value={printerId ?? ''}
                      disabled={setRoute.isPending}
                      onChange={(e) =>
                        setRoute.mutate(
                          { purpose, printerId: e.target.value || null },
                          { onSuccess: () => notify(t('saved')), onError },
                        )
                      }
                      className={INPUT}
                    >
                      <option value="">{t(none)}</option>
                      {data.printers.map((printer) => (
                        <option key={printer.id} value={printer.id}>
                          {printer.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  {purpose === 'backup' && (
                    <p className="mt-1 text-[12px] text-muted sm:ml-[10.5rem]">{t('backupHint')}</p>
                  )}
                </div>
              );
            })}
          </div>
        </Section>
      )}

      {code && <CodeDialog code={code} onClose={() => setCode(null)} />}
    </AdminLayout>
  );
}
