import { useEffect, useState } from 'react';
import { ArrowRight, ShoppingBag } from 'lucide-react';
import { useTexts } from '../../i18n';
import { guestTexts } from '../../i18n/guest';
import { formatSen } from '../../shared/money';

type Props = { totalCount: number; totalSen: number; tableLabel: string; onOpen: () => void };

/** Unmistakable sticky full-width bar. What it opens loads after the menu. */
export default function BasketBar({ totalCount, totalSen, tableLabel, onOpen }: Props) {
  const t = useTexts(guestTexts);
  const [pulseKey, setPulseKey] = useState(0);

  useEffect(() => {
    if (totalCount > 0) {
      setPulseKey((k) => k + 1);
    }
  }, [totalCount]);

  return (
    <div className="pb-safe fixed inset-x-0 bottom-0 z-30 border-t border-[#EAE1D4]/90 bg-[#FAF7F2]/95 px-4 pt-2.5 backdrop-blur-md">
      <div className="mx-auto max-w-4xl">
        <button
          type="button"
          onClick={onOpen}
          className={`flex min-h-[54px] w-full items-center justify-between rounded-2xl px-4 text-left text-white shadow-[0_10px_26px_rgba(31,25,22,0.18)] transition active:scale-[0.99] ${
            totalCount > 0
              ? 'bg-[#C2532B] hover:bg-[#A4421F]'
              : 'bg-[#1F1916] hover:bg-[#312823]'
          }`}
        >
          <div className="flex items-center gap-3">
            <div
              key={pulseKey}
              className={`relative flex h-9 w-9 items-center justify-center rounded-xl ${
                totalCount > 0 ? 'animate-pop bg-white/20' : 'bg-white/12'
              }`}
            >
              <ShoppingBag className="h-4 w-4 text-white" />
              {totalCount > 0 && (
                <span className="absolute -right-1.5 -top-1.5 flex h-5 min-w-[20px] items-center justify-center rounded-full bg-[#1F1916] px-1 tabular-nums text-[11px] font-bold text-white shadow-xs">
                  {totalCount}
                </span>
              )}
            </div>
            <div>
              <p className="text-[11px] font-medium text-white/85">
                {totalCount === 0
                  ? t('tapToAdd', { table: tableLabel })
                  : t(totalCount === 1 ? 'item' : 'items', { count: totalCount, table: tableLabel })}
              </p>
              <p className="tabular-nums text-[16px] font-bold leading-tight text-white">
                {formatSen(totalSen)}
              </p>
            </div>
          </div>

          <span className="inline-flex items-center gap-1 rounded-full bg-white/18 px-3.5 py-2 text-[13px] font-bold text-white">
            {t('viewBasket')}
            <ArrowRight className="h-3.5 w-3.5" />
          </span>
        </button>
      </div>
    </div>
  );
}
