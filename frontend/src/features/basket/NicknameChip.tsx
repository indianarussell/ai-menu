import { useState, type FormEvent } from 'react';
import { Check, Pencil } from 'lucide-react';
import type { Phone } from '../../api/client';
import { useTexts } from '../../i18n';
import { guestTexts } from '../../i18n/guest';
import { GUEST_COLOURS } from '../../shared/guestColours';

type Props = { me: Phone | undefined; onSave: (nickname: string) => void };

/** Tells friends whose dishes are whose. Optional. */
export default function NicknameChip({ me, onSave }: Props) {
  const t = useTexts(guestTexts);
  const [draft, setDraft] = useState<string | null>(null);
  if (!me) return null;

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    onSave(draft ?? '');
    setDraft(null);
  }

  if (draft !== null) {
    return (
      <form onSubmit={handleSubmit} className="flex items-center gap-1">
        <input
          type="text"
          autoFocus
          maxLength={20}
          value={draft}
          aria-label={t('nickname')}
          placeholder={t('nickname')}
          onChange={(e) => setDraft(e.target.value)}
          className="min-h-[36px] w-32 rounded-full border border-line bg-cream px-3 text-[12px] text-espresso focus:border-terracotta focus:outline-none"
        />
        <button
          type="submit"
          aria-label={t('saveNickname')}
          className="flex h-9 w-9 items-center justify-center rounded-full bg-terracotta text-white"
        >
          <Check className="h-4 w-4" />
        </button>
      </form>
    );
  }
  return (
    <button
      type="button"
      onClick={() => setDraft(me.nickname)}
      className="inline-flex items-center gap-1.5 rounded-full border border-line bg-white px-2.5 py-0.5 font-semibold text-espresso"
    >
      <span className="h-2 w-2 rounded-full" style={{ backgroundColor: GUEST_COLOURS[me.colour] }} />
      {t('youAre', { name: me.nickname || t('guest', { number: me.number }) })}
      <Pencil className="h-3 w-3" />
    </button>
  );
}
