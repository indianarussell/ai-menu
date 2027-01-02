import { CheckCircle2, CircleAlert, TriangleAlert } from 'lucide-react';
import { useTexts } from '@pos/i18n';
import type { Printer, Snapshot } from './core';
import { useJobWords } from './JobsScreen';
import { texts, type Text } from './texts';

const LOOK = {
  green: { icon: CheckCircle2, card: 'border-[#C6DFCF] bg-[#E9F3EC]', text: 'text-[#26593F]' },
  amber: { icon: CircleAlert, card: 'border-[#F0D6A8] bg-[#FFF8EA]', text: 'text-[#84500B]' },
  red: { icon: TriangleAlert, card: 'border-[#F2C7C7] bg-[#FDF4F4]', text: 'text-[#B42323]' },
};

const isStuck = ({ state }: Printer) => state !== null && state !== 'ready' && state !== 'unknown';

/** The one thing to know now, worst first, and what to do about it. */
export function useHeadline() {
  const t = useTexts(texts);
  return (now: Snapshot): { title: string; hint: string } => {
    const both = (title: Text, hint: Text) => ({ title: t(title), hint: t(hint) });
    if (now.line === 'offline') return both('noLine', 'noLineHint');
    const stuck = now.printers.find(isStuck);
    if (stuck) {
      const state = stuck.state as 'paper_out' | 'cover_open' | 'trouble' | 'offline';
      return {
        title: t('printerState', { name: stuck.name, state: t(`state_${state}`) }),
        hint: t(`help_${state}`),
      };
    }
    if (now.line === 'connecting') return both('connecting', 'connectingHint');
    if (now.printers.length === 0) return both('noPrinterYet', 'noPrinterYetHint');
    if (now.needsUpdate) return both('update', 'updateHint');
    return now.line === 'sleeping' ? both('closed', 'closedHint') : both('allGood', 'allGoodHint');
  };
}

export default function StatusScreen({ now }: { now: Snapshot }) {
  const t = useTexts(texts);
  const headline = useHeadline()(now);
  const words = useJobWords();
  const { icon: Icon, card, text } = LOOK[now.light];
  return (
    <div className="space-y-4">
      <section role="status" className={`rounded-3xl border px-5 py-6 ${card}`}>
        <div className="flex items-start gap-4">
          <Icon className={`h-10 w-10 shrink-0 ${text}`} />
          <div>
            <h1 className={`font-display text-2xl font-semibold ${text}`}>{headline.title}</h1>
            <p className="mt-1 text-[14px] text-espresso">{headline.hint}</p>
          </div>
        </div>
      </section>

      {now.printers.length > 0 && (
        <ul className="divide-y divide-line rounded-2xl border border-line bg-white px-5">
          {now.printers.map((printer) => (
            <li key={printer.id} className="flex items-center justify-between gap-3 py-3.5">
              <p className="text-[14px] font-semibold">{printer.name}</p>
              <div className="flex items-center gap-2">
                {printer.waiting > 0 && (
                  <span className="text-[12px] text-muted">
                    {t('waiting', { count: printer.waiting })}
                  </span>
                )}
                <StateLabel state={printer.state} />
              </div>
            </li>
          ))}
        </ul>
      )}

      <section className="rounded-2xl border border-line bg-white px-5 py-4">
        <h2 className="text-[12px] font-semibold text-muted">{t('last')}</h2>
        <p className="mt-1 text-[14px] font-medium">
          {now.lastPrinted
            ? `${words.what(now.lastPrinted)} · ${words.time(now.lastPrinted)}`
            : t('lastNone')}
        </p>
      </section>
    </div>
  );
}

export function StateLabel({ state }: { state: Printer['state'] }) {
  const t = useTexts(texts);
  const colour =
    state === 'ready'
      ? 'bg-[#E9F3EC] text-[#26593F]'
      : state === null || state === 'unknown'
        ? 'bg-[#FFF1DF] text-[#9A5A0A]'
        : 'bg-[#FDECEC] text-[#B42323]';
  return (
    <span className={`shrink-0 rounded-full px-2.5 py-1 text-[11px] font-semibold ${colour}`}>
      {t(`state_${state ?? 'checking'}`)}
    </span>
  );
}
