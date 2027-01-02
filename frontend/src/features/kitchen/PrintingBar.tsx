import { Printer } from 'lucide-react';
import { useProblem, usePrintingHealth } from '../../api/printing';
import { useOutlet } from '../../api/queries';
import { problemText } from '../../api/staff';
import { useTexts } from '../../i18n';
import { printingTexts } from '../../i18n/printing';
import { staffTexts } from '../../i18n/staff';
import { useMe } from '../staff/me';

const BUTTON =
  'min-h-[36px] rounded-full px-3 text-[12px] font-semibold transition active:scale-[0.98]';

/** What paper didn't say. Shows nothing while printing works, or isn't used. */
export default function PrintingBar({ onNotify }: { onNotify: (message: string) => void }) {
  const t = useTexts(printingTexts);
  const staff = useTexts(staffTexts);
  const { can } = useMe();
  const { data: outlet } = useOutlet();
  const { data: health } = usePrintingHealth(can('reprint_ticket'));
  const { mutate, isPending } = useProblem();
  if (!health?.isOn) return null;
  const { isOffline, stuck, problems } = health;
  if (!isOffline && stuck.length === 0 && problems.length === 0) return null;

  return (
    <section aria-label={t('title')} className="mx-auto max-w-7xl px-4 pt-4">
      <div className="space-y-2 rounded-2xl border border-[#F2C7C7] bg-[#FDF4F4] px-4 py-3">
        {isOffline && (
          <div role="alert">
            <p className="flex items-center gap-2 text-[14px] font-semibold text-[#B42323]">
              <Printer className="h-4 w-4 shrink-0" />
              {t(outlet?.kitchenUsesScreen ? 'offline' : 'offlineNoScreen')}
            </p>
            <p className="ml-6 text-[12px] text-[#7A3A32]">{t('offlineHint')}</p>
          </div>
        )}
        {/* A computer that is away can't know how its printers are. */}
        {!isOffline &&
          stuck.map(({ id, name, status }) => (
            <p
              key={id}
              role="alert"
              className="flex items-center gap-2 text-[14px] font-semibold text-[#B42323]"
            >
              <Printer className="h-4 w-4 shrink-0" />
              {t('stuck', { name, state: t(`state_${status}`) })}
            </p>
          ))}
        {problems.map(({ id, orderNumber, tableLabel, isTakeaway, kind, isLate }) => {
          const table = isTakeaway ? tableLabel : staff('table', { table: tableLabel });
          const label = `#${orderNumber} · ${table}`;
          return (
            <div key={id} className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-[13px] font-medium text-[#3B312A]">
                {t('notPrinted', { label })}{' '}
                <span className="text-[12px] text-[#7A3A32]">
                  ({t(`slip_${kind}`)}, {t(isLate ? 'late' : 'failed')})
                </span>
              </p>
              <div className="flex gap-2">
                <button
                  type="button"
                  disabled={isPending}
                  onClick={() =>
                    mutate(
                      { id, step: 'print' },
                      {
                        onSuccess: () => onNotify(t('sent')),
                        onError: (error) => onNotify(problemText(error)),
                      },
                    )
                  }
                  className={`${BUTTON} bg-espresso text-white`}
                >
                  {t('print')}
                </button>
                <button
                  type="button"
                  disabled={isPending}
                  aria-label={`${t('done')}. ${t('doneHint', { label })}`}
                  onClick={() =>
                    mutate(
                      { id, step: 'done' },
                      { onError: (error) => onNotify(problemText(error)) },
                    )
                  }
                  className={`${BUTTON} border border-[#DDD1C0] bg-white text-espresso`}
                >
                  {t('done')}
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
