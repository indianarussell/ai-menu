import { useState } from 'react';
import type { Round } from '../../api/client';
import { useTexts } from '../../i18n';
import { staffTexts } from '../../i18n/staff';

const REASONS = ['cancelChipStock', 'cancelChipCustomer', 'cancelChipDouble', 'cancelChipTable'] as const;

type Props = {
  order: Round;
  busy: boolean;
  onClose: () => void;
  onConfirm: (reason: string) => void;
};

/** Every cancelled order needs a reason (FR-ORD-07). */
export default function CancelOrderModal({ order, busy, onClose, onConfirm }: Props) {
  const t = useTexts(staffTexts);
  const [reason, setReason] = useState('');

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#1F1916]/50 p-4 backdrop-blur-[2px]">
      <button
        type="button"
        aria-label={t('close')}
        onClick={onClose}
        className="absolute inset-0 cursor-default"
      />
      <form
        role="dialog"
        aria-modal="true"
        aria-labelledby="cancel-title"
        onSubmit={(e) => {
          e.preventDefault();
          onConfirm(reason.trim());
        }}
        className="animate-slide-up relative z-10 w-full max-w-md overflow-hidden rounded-3xl bg-[#FAF7F2] shadow-2xl"
      >
        <div className="border-b border-[#EAE1D4] bg-white px-5 py-4">
          <h2 id="cancel-title" className="font-display text-xl font-semibold text-[#1F1916]">
            {t('cancelTitle', { number: order.orderNumber })}
          </h2>
          <p className="mt-0.5 text-[12px] text-[#6B5E54]">{t('cancelHint')}</p>
        </div>
        <div className="space-y-2 px-5 py-4">
          <label htmlFor="cancel-reason" className="block text-[12px] font-semibold text-[#3B312A]">
            {t('cancelWhy')}
          </label>
          <div className="flex flex-wrap gap-1.5">
            {REASONS.map((chip) => (
              <button
                key={chip}
                type="button"
                onClick={() => setReason(t(chip))}
                className={`rounded-full border px-2.5 py-1 text-[11px] font-medium transition ${
                  reason === t(chip)
                    ? 'border-[#C2532B] bg-[#C2532B] text-white'
                    : 'border-[#E6DDD0] bg-white text-[#5D5148] hover:border-[#C2532B]/50'
                }`}
              >
                {t(chip)}
              </button>
            ))}
          </div>
          <input
            id="cancel-reason"
            type="text"
            autoFocus
            maxLength={200}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            className="w-full rounded-xl border border-[#E4D9CB] bg-white px-3 py-2 text-[13px] text-[#1F1916] focus:border-[#C2532B] focus:outline-none"
          />
        </div>
        <div className="flex justify-end gap-2 border-t border-[#EAE1D4] bg-white px-5 py-3.5">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-[#DDD1C0] bg-white px-4 py-2.5 text-[13px] font-semibold text-[#3B312A] hover:bg-[#F2ECE1]"
          >
            {t('keepOrder')}
          </button>
          <button
            type="submit"
            disabled={busy || !reason.trim()}
            className="rounded-xl bg-[#B42323] px-5 py-2.5 text-[13px] font-semibold text-white hover:bg-[#951C1C] disabled:opacity-50"
          >
            {t('confirmCancel')}
          </button>
        </div>
      </form>
    </div>
  );
}
