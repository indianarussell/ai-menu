import { useEffect, useRef } from 'react';
import { HandHelping } from 'lucide-react';
import type { WaitingRequest } from '../../api/client';
import { problemText } from '../../api/staff';
import { useTableChange } from '../../api/tables';
import { useTexts } from '../../i18n';
import { tableTexts } from '../../i18n/tables';
import { useMe } from '../staff/me';

type Props = {
  requests: WaitingRequest[] | undefined;
  /** A new wish, or one a table repeats. */
  onRing: () => void;
  onNotify: (message: string) => void;
};

/** What tables have asked for, until somebody says they are on their way. */
export default function RequestBar({ requests, onRing, onNotify }: Props) {
  const t = useTexts(tableTexts);
  const { can } = useMe();
  const answer = useTableChange();
  // Not when the page opens: only for what arrives while it is open.
  const newest = useRef<string | null>(null);
  useEffect(() => {
    if (!requests) return;
    const latest = requests.reduce((max, { askedAt }) => (askedAt > max ? askedAt : max), '');
    if (newest.current !== null && latest > newest.current) onRing();
    if (newest.current === null || latest > newest.current) newest.current = latest;
  }, [requests, onRing]);

  if (!requests || requests.length === 0) return null;
  return (
    <section aria-live="polite" className="border-b border-[#F0D6A8] bg-[#FFF8EA]">
      <ul className="mx-auto max-w-7xl divide-y divide-[#F0D6A8] px-4">
        {requests.map((request) => (
          <li
            key={request.id}
            className="flex items-center justify-between gap-3 py-2 text-[13px] font-semibold text-[#7D4B07]"
          >
            <span className="inline-flex min-w-0 items-center gap-2">
              <HandHelping className="h-4 w-4 shrink-0" />
              {t('asks', {
                name: t('table', { table: request.tableLabel }),
                wish: t(`wish_${request.kind}`),
              })}
            </span>
            {can('answer_requests') && (
              <button
                type="button"
                disabled={answer.isPending}
                onClick={() =>
                  answer.mutate(
                    { path: `/service-requests/${request.id}/acknowledge` },
                    { onError: (error) => onNotify(problemText(error)) },
                  )
                }
                className="min-h-[36px] shrink-0 rounded-full bg-espresso px-4 text-[12px] font-semibold text-white disabled:opacity-60"
              >
                {t('onMyWay')}
              </button>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}
