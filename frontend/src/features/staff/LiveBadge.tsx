import { useLiveStatus } from '../../app/live';
import { useTexts } from '../../i18n';
import { staffTexts } from '../../i18n/staff';

const WORDS = { live: 'liveSync', polling: 'slowSync', offline: 'offline' } as const;

/** Whether this screen hears about changes at once. */
export default function LiveBadge() {
  const t = useTexts(staffTexts);
  const status = useLiveStatus((state) => state.status);
  const isLive = status === 'live';
  return (
    <span
      role="status"
      className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
        isLive ? 'bg-[#E9F3EC] text-[#26593F]' : 'bg-[#FFF1DF] text-[#9A5A0A]'
      }`}
    >
      <span
        className={`h-1.5 w-1.5 rounded-full ${isLive ? 'animate-pulse bg-[#2F6449]' : 'bg-[#C9821E]'}`}
      />
      {t(WORDS[status])}
    </span>
  );
}
