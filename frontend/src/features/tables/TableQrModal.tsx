import { useState } from 'react';
import { QRCodeSVG } from 'qrcode.react';
import { Check, Copy, Printer, QrCode, RefreshCw, X } from 'lucide-react';
import { Link } from 'react-router-dom';
import type { Floor } from '../../api/client';
import { problemText } from '../../api/staff';
import { tableUrl, useTableChange } from '../../api/tables';
import { useTexts } from '../../i18n';
import { staffTexts } from '../../i18n/staff';
import { tableTexts } from '../../i18n/tables';
import { useMe } from '../staff/me';
import { byLabel } from './floor';
import PickGrid from './PickGrid';

type Props = {
  floor: Floor;
  outletName: string;
  onNotify: (message: string) => void;
  onClose: () => void;
};

const BUTTON =
  'flex items-center justify-center gap-1.5 rounded-xl border border-[#DDD1C0] bg-white px-3 py-2.5 text-[13px] font-semibold text-[#1F1916] transition hover:bg-[#F2ECE1] disabled:opacity-60';

export default function TableQrModal({ floor, outletName, onNotify, onClose }: Props) {
  const staff = useTexts(staffTexts);
  const t = useTexts(tableTexts);
  const { can } = useMe();
  const tables = [...floor.tables].sort(byLabel);
  const [selectedId, setSelectedId] = useState(tables[0]?.id);
  const [copied, setCopied] = useState(false);
  const rotate = useTableChange();
  const selected = tables.find((table) => table.id === selectedId);
  const name = t('table', { table: selected?.label ?? '' });
  const menuUrl = tableUrl(selected?.qrKey ?? '');

  function handleNewCode(tableId: string) {
    if (!window.confirm(t('confirmNewCode', { name }))) return;
    rotate.mutate(
      { path: `/admin/tables/${tableId}/key` },
      {
        onSuccess: () => onNotify(t('newCodeDone', { name })),
        onError: (error) => onNotify(problemText(error)),
      },
    );
  }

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
        aria-label={t('close')}
        onClick={onClose}
        className="absolute inset-0 cursor-default"
      />

      <div className="animate-slide-up relative z-10 w-full max-w-md overflow-hidden rounded-3xl bg-[#FAF7F2] shadow-2xl">
        <div className="flex items-center justify-between border-b border-[#EAE1D4] bg-white px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[#F8EAE3] text-[#C2532B]">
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
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-[#F2ECE1] text-[#3B312A] hover:bg-[#E6DDD0]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-4 p-5">
          {!selected && <p className="text-center text-[13px]">{t('noTablesHint')}</p>}
          <PickGrid
            options={tables.map(({ id, label }) => ({ id, label: t('table', { table: label }) }))}
            selected={selectedId}
            onPick={(table) => setSelectedId(table.id)}
          />

          {selected && (
            <>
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
                  {outletName} · {name}
                </p>
                <p className="mt-0.5 break-all text-center font-mono text-[11px] text-[#6B5E54]">
                  {menuUrl}
                </p>
              </div>

              {/* Action Buttons */}
              <div className="grid grid-cols-2 gap-2.5">
                <button type="button" onClick={handleCopy} className={BUTTON}>
                  {copied ? (
                    <Check className="h-4 w-4 text-[#2F6449]" />
                  ) : (
                    <Copy className="h-4 w-4" />
                  )}
                  {staff(copied ? 'copied' : 'copyLink')}
                </button>
                <Link to={`/counter/qr-cards?table=${selected.id}`} className={BUTTON}>
                  <Printer className="h-4 w-4" />
                  {t('printOne')}
                </Link>
                {can('rotate_table_key') && (
                  <button
                    type="button"
                    disabled={rotate.isPending}
                    onClick={() => handleNewCode(selected.id)}
                    className={BUTTON}
                  >
                    <RefreshCw className="h-4 w-4" />
                    {t('newCode')}
                  </button>
                )}
                <Link
                  to="/counter/qr-cards"
                  className="flex items-center justify-center gap-1.5 rounded-xl bg-[#1F1916] px-3 py-2.5 text-[13px] font-semibold text-white transition hover:bg-[#352B26]"
                >
                  <Printer className="h-4 w-4" />
                  {t('printAll')}
                </Link>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
