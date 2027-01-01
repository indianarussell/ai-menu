import { useEffect, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { X, type LucideIcon } from 'lucide-react';

export const INPUT =
  'w-full rounded-xl border border-line bg-white px-3.5 py-2.5 text-[13px] text-espresso placeholder:text-[#9A8E83] focus:border-terracotta focus:outline-none';
export const PRIMARY =
  'inline-flex items-center justify-center gap-1.5 rounded-xl bg-terracotta px-5 py-2.5 text-[13px] font-semibold text-white hover:bg-terracotta-dark disabled:opacity-60';
const OUTLINE =
  'inline-flex items-center justify-center gap-1.5 rounded-xl border border-line bg-white px-4 py-2.5 text-[13px] font-semibold hover:bg-sand disabled:opacity-60';
export const PLAIN = `${OUTLINE} text-espresso`;
/** For what can't be undone. */
export const DANGER = `${OUTLINE} text-[#B42323]`;

export function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <label className="block space-y-1">
      <span className="block text-[12px] font-semibold text-espresso">{label}</span>
      {children}
      {hint && <span className="block text-[11px] text-muted">{hint}</span>}
    </label>
  );
}

/** For a new PIN. Hidden while typing, with the number keys on a phone. */
export function PinField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (pin: string) => void;
}) {
  return (
    <Field label={label}>
      <input
        type="password"
        inputMode="numeric"
        autoComplete="off"
        required
        maxLength={6}
        value={value}
        onChange={(e) => onChange(e.target.value.replace(/\D/g, ''))}
        className={`${INPUT} tracking-[0.4em]`}
      />
    </Field>
  );
}

type Props = {
  icon: LucideIcon;
  title: string;
  hint: string;
  /** The button in the corner of a pop-up. */
  close?: ReactNode;
  /** For a report with two columns. */
  wide?: boolean;
  children: ReactNode;
};

/** The card of the table QR pop-up, used for everything about people. */
export default function StaffCard({ icon: Icon, title, hint, close, wide, children }: Props) {
  return (
    <div className={`w-full ${wide ? 'max-w-3xl' : 'max-w-md'} overflow-hidden rounded-3xl bg-cream shadow-2xl`}>
      <div className="flex items-center gap-2.5 border-b border-line bg-white px-5 py-4">
        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[#F8EAE3] text-terracotta">
          <Icon className="h-5 w-5" />
        </div>
        <div className="min-w-0 flex-1">
          <h2 className="font-display text-lg font-semibold text-espresso">{title}</h2>
          <p className="text-[12px] text-muted">{hint}</p>
        </div>
        {close}
      </div>
      <div className="max-h-[75vh] space-y-4 overflow-y-auto p-5">{children}</div>
    </div>
  );
}

/** The same card over the page. */
export function StaffDialog({
  onClose,
  closeLabel,
  ...card
}: Omit<Props, 'close'> & { onClose: () => void; closeLabel: string }) {
  // Otherwise a PIN typed on a keyboard would also land in the box behind.
  const dialog = useRef<HTMLDivElement>(null);
  useEffect(() => dialog.current?.focus(), []);
  // On the page, not on the card: the button that had the focus may be gone.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [onClose]);
  // Outside the page's header, whose blur would otherwise hold it in.
  return createPortal(
    <div
      ref={dialog}
      tabIndex={-1}
      role="dialog"
      aria-modal="true"
      aria-label={card.title}
      className="fixed inset-0 z-[60] flex items-center outline-none justify-center bg-[#1F1916]/50 p-4 backdrop-blur-[2px]"
    >
      <div onClick={onClose} className="absolute inset-0" />
      <div className="animate-slide-up relative z-10 flex w-full justify-center">
        <StaffCard
          {...card}
          close={
            <button
              type="button"
              aria-label={closeLabel}
              onClick={onClose}
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-sand text-espresso hover:bg-line"
            >
              <X className="h-4 w-4" />
            </button>
          }
        />
      </div>
    </div>,
    document.body,
  );
}
