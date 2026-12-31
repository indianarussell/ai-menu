import { useEffect, useState } from 'react';
import { Delete } from 'lucide-react';
import { useTexts } from '../../i18n';
import { peopleTexts } from '../../i18n/people';

const LENGTH = 6;
const KEYS = ['1', '2', '3', '4', '5', '6', '7', '8', '9'];
const KEY =
  'flex h-14 items-center justify-center rounded-2xl border border-[#E6DDD0] bg-white font-display text-xl font-semibold text-[#1F1916] transition hover:border-[#C2532B]/50 active:scale-[0.97] disabled:opacity-50';

type Props = {
  name: string;
  busy: boolean;
  error: string;
  onComplete: (pin: string) => void;
  /** Called on the first key after a wrong PIN. */
  onStart: () => void;
};

/** Six dots and a keypad. It sends itself at the sixth digit. */
export default function PinPad({ name, busy, error, onComplete, onStart }: Props) {
  const t = useTexts(peopleTexts);
  const [pin, setPin] = useState('');

  useEffect(() => {
    if (error) setPin('');
  }, [error]);

  function press(key: string) {
    if (busy) return;
    if (error) onStart();
    if (key === 'Backspace') setPin(pin.slice(0, -1));
    if (!/^\d$/.test(key) || pin.length === LENGTH) return;
    setPin(pin + key);
    if (pin.length + 1 === LENGTH) onComplete(pin + key);
  }

  // A real keyboard works too. Added again after each render, so it always
  // sees the digits typed so far.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => press(event.key);
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  return (
    <div className="space-y-4">
      <p className="text-center text-[13px] font-semibold text-[#3B312A]">
        {t('enterPin', { name })}
      </p>
      <div
        className="flex justify-center gap-3"
        role="status"
        aria-label={t('digits', { count: pin.length })}
      >
        {Array.from({ length: LENGTH }, (_, index) => (
          <span
            key={index}
            className={`h-3.5 w-3.5 rounded-full border-2 ${
              index < pin.length ? 'border-[#C2532B] bg-[#C2532B]' : 'border-[#D8CBB8] bg-white'
            }`}
          />
        ))}
      </div>
      <p
        role="alert"
        className="min-h-[32px] text-center text-[12px] font-medium leading-snug text-[#B42323]"
      >
        {error}
      </p>
      <div className="mx-auto grid max-w-[260px] grid-cols-3 gap-2.5">
        {KEYS.map((key) => (
          <button
            key={key}
            type="button"
            disabled={busy}
            onClick={() => press(key)}
            className={KEY}
          >
            {key}
          </button>
        ))}
        <span />
        <button type="button" disabled={busy} onClick={() => press('0')} className={KEY}>
          0
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => press('Backspace')}
          aria-label={t('clear')}
          className={KEY}
        >
          <Delete className="h-5 w-5" />
        </button>
      </div>
    </div>
  );
}
