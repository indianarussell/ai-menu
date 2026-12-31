import { Baby, Check, CupSoda, ReceiptText, Sparkles, UserRound, Utensils } from 'lucide-react';
import type { RequestKind, Seat } from '../../api/client';
import { useTexts } from '../../i18n';
import { guestTexts } from '../../i18n/guest';

const WISHES = [
  { kind: 'waiter', icon: UserRound },
  { kind: 'water', icon: CupSoda },
  { kind: 'cutlery', icon: Utensils },
  { kind: 'baby_chair', icon: Baby },
  { kind: 'clear_table', icon: Sparkles },
  { kind: 'bill', icon: ReceiptText },
] as const;

type Props = { requests: Seat['requests']; onAsk: (kind: RequestKind) => void };

/** Six things a table can ask for without waving. */
export default function AskStaff({ requests, onAsk }: Props) {
  const t = useTexts(guestTexts);
  return (
    <div className="grid grid-cols-2 gap-1 pb-1">
      {WISHES.map(({ kind, icon: Icon }) => {
        const asked = requests.findLast((request) => request.kind === kind);
        return (
          <button
            key={kind}
            type="button"
            onClick={() => onAsk(kind)}
            className="flex min-h-[56px] flex-col items-center justify-center gap-1 rounded-xl border border-line px-1 text-center text-[11px] font-semibold leading-tight text-espresso transition hover:border-terracotta/50"
          >
            <span className="flex items-center gap-1 text-terracotta">
              <Icon className="h-4 w-4" />
              {asked && <Check className="h-3 w-3 text-sage" />}
            </span>
            {t(`ask_${kind}`)}
            {asked && (
              <span className="text-[10px] font-medium text-muted">
                {t(asked.isAcknowledged ? 'onTheWay' : 'asked')}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
