import { CloudOff, HeartHandshake, QrCode, Store } from 'lucide-react';
import { ApiProblem } from '../../api/client';
import { useOutlet } from '../../api/queries';
import { LANGUAGES, useLanguage, useTexts } from '../../i18n';
import { guestTexts } from '../../i18n/guest';

/** Why a phone can't order right now, and what to do about it. */
const NOTICES = {
  no_guest: { icon: QrCode, title: 'scanTitle', hint: 'scanHint', retry: false },
  session_closed: { icon: HeartHandshake, title: 'closedTitle', hint: 'closedHint', retry: false },
  ask_staff: { icon: Store, title: 'askStaffTitle', hint: 'askStaffHint', retry: true },
  wrong_qr: { icon: Store, title: 'wrongQrTitle', hint: 'wrongQrHint', retry: false },
  other: { icon: CloudOff, title: 'menuDown', hint: 'menuDownHint', retry: true },
} as const;

export default function Notice({ error, onRetry }: { error: Error; onRetry: () => void }) {
  const t = useTexts(guestTexts);
  const { language, choose } = useLanguage();
  const { data: outlet } = useOutlet();
  const code = error instanceof ApiProblem ? error.code : '';
  const { icon: Icon, title, hint, retry } = NOTICES[code in NOTICES ? (code as 'no_guest') : 'other'];
  return (
    <div className="flex min-h-screen flex-col items-center justify-center gap-5 bg-cream p-4 text-espresso">
      <h1 className="font-display text-2xl font-semibold">{outlet?.name ?? '\u00a0'}</h1>
      <div className="w-full max-w-sm rounded-3xl border border-line bg-white px-6 py-10 text-center">
        <span className="mx-auto mb-4 flex h-14 w-14 items-center justify-center rounded-full bg-[#F8EAE3] text-terracotta">
          <Icon className="h-6 w-6" />
        </span>
        <h2 className="font-display text-xl font-semibold">{t(title)}</h2>
        <p className="mt-2 text-[13px] text-muted">{t(hint)}</p>
        {retry && (
          <button
            type="button"
            onClick={onRetry}
            className="mt-5 min-h-[44px] rounded-full bg-espresso px-5 text-[13px] font-semibold text-white"
          >
            {t('tryAgain')}
          </button>
        )}
      </div>
      <div className="flex gap-1">
        {LANGUAGES.map(({ code: other, label }) => (
          <button
            key={other}
            type="button"
            lang={other}
            aria-pressed={language === other}
            onClick={() => choose(other)}
            className={`min-h-[36px] rounded-full px-3 text-[12px] font-semibold ${
              language === other ? 'bg-espresso text-white' : 'text-muted'
            }`}
          >
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}
