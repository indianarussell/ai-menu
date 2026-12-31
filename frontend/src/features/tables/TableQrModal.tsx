import { useState } from 'react';
import { QRCodeSVG } from 'qrcode.react';
import { Check, Copy, ExternalLink, QrCode, X } from 'lucide-react';
import { useTexts } from '../../i18n';
import { staffTexts } from '../../i18n/staff';

const PRESET_TABLES = [1, 2, 3, 4, 5, 6, 7, 8];

type Props = { isOpen: boolean; onClose: () => void; activeTable: number; outletName: string };

export default function TableQrModal({ isOpen, onClose, activeTable, outletName }: Props) {
  const t = useTexts(staffTexts);
  const [selectedTable, setSelectedTable] = useState(activeTable);
  const [copied, setCopied] = useState(false);

  if (!isOpen) return null;

  const menuUrl = `${window.location.origin}/menu?table=${selectedTable}`;

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(menuUrl);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#1F1916]/50 p-4 backdrop-blur-[2px]">
      <button
        type="button"
        aria-label={t('closeQr')}
        onClick={onClose}
        className="absolute inset-0 cursor-default"
      />

      <div className="animate-slide-up relative z-10 w-full max-w-md overflow-hidden rounded-3xl bg-[#FAF7F2] shadow-2xl">
        <div className="flex items-center justify-between border-b border-[#EAE1D4] bg-white px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#F8EAE3] text-[#C2532B]">
              <QrCode className="h-5 w-5" />
            </div>
            <div>
              <h2 className="font-display text-lg font-semibold text-[#1F1916]">
                {t('qrTitle')}
              </h2>
              <p className="text-[12px] text-[#6B5E54]">
                {t('qrHint')}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('close')}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] hover:bg-[#E6DDD0]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-4 p-5">
          {/* Table selector pills */}
          <div>
            <p className="mb-2 text-[12px] font-semibold uppercase tracking-wide text-[#7D6E62]">
              {t('selectTable')}
            </p>
            <div className="grid grid-cols-4 gap-2">
              {PRESET_TABLES.map((num) => (
                <button
                  key={num}
                  type="button"
                  onClick={() => setSelectedTable(num)}
                  className={`rounded-xl border py-2 text-[13px] font-semibold transition ${
                    selectedTable === num
                      ? 'border-[#C2532B] bg-[#C2532B] text-white shadow-sm'
                      : 'border-[#E6DDD0] bg-white text-[#3B312A] hover:border-[#C2532B]/50'
                  }`}
                >
                  {t('table', { table: num })}
                </button>
              ))}
            </div>
          </div>

          {/* QR Code Card */}
          <div className="flex flex-col items-center rounded-2xl border border-[#EAE1D4] bg-white p-5">
            <div className="rounded-2xl border border-[#EFE7DB] bg-white p-3 shadow-xs">
              <QRCodeSVG
                value={menuUrl}
                size={168}
                fgColor="#1F1916"
                bgColor="#FFFFFF"
                level="M"
              />
            </div>
            <p className="mt-3 font-display text-lg font-semibold text-[#1F1916]">
              {outletName} · {t('table', { table: selectedTable })}
            </p>
            <p className="mt-0.5 break-all text-center font-mono text-[11px] text-[#6B5E54]">
              {menuUrl}
            </p>
          </div>

          {/* Action Buttons */}
          <div className="grid grid-cols-2 gap-2.5">
            <button
              type="button"
              onClick={handleCopy}
              className="flex items-center justify-center gap-1.5 rounded-xl border border-[#DDD1C0] bg-white px-3 py-2.5 text-[13px] font-semibold text-[#1F1916] transition hover:bg-[#F2ECE1]"
            >
              {copied ? <Check className="h-4 w-4 text-[#2F6449]" /> : <Copy className="h-4 w-4" />}
              {t(copied ? 'copied' : 'copyLink')}
            </button>
            <a
              href={`/menu?table=${selectedTable}`}
              target="_blank"
              rel="noreferrer"
              className="flex items-center justify-center gap-1.5 rounded-xl bg-[#1F1916] px-3 py-2.5 text-[13px] font-semibold text-white transition hover:bg-[#352B26]"
            >
              <ExternalLink className="h-4 w-4" />
              {t('openTab')}
            </a>
          </div>
        </div>
      </div>
    </div>
  );
}
