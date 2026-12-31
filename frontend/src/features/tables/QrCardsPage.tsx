import { useEffect } from 'react';
import { QRCodeSVG } from 'qrcode.react';
import { Printer } from 'lucide-react';
import { Link, useSearchParams } from 'react-router-dom';
import { useOutlet } from '../../api/queries';
import { tableUrl, useFloor } from '../../api/tables';
import { useTexts } from '../../i18n';
import { tableTexts } from '../../i18n/tables';
import { PLAIN, PRIMARY } from '../staff/StaffCard';
import { byLabel } from './floor';

/** Cards to print, cut and put on the tables. `?table=` shows only one. */
export default function QrCardsPage() {
  const t = useTexts(tableTexts);
  const [search] = useSearchParams();
  const only = search.get('table');
  const { data: outlet } = useOutlet();
  const { data: floor } = useFloor();
  const tables = (floor?.tables ?? []).filter((table) => !only || table.id === only).sort(byLabel);

  useEffect(() => {
    if (outlet) document.title = `${outlet.name} · ${t('qrTitle')}`;
  }, [outlet, t]);

  return (
    <div className="min-h-screen bg-white p-4 text-espresso print:p-0">
      <div className="mx-auto mb-5 flex max-w-4xl items-center justify-between gap-3 print:hidden">
        <h1 className="font-display text-xl font-semibold">{t('qrTitle')}</h1>
        <div className="flex gap-2">
          <Link to="/counter" className={PLAIN}>
            {t('back')}
          </Link>
          <button type="button" onClick={() => window.print()} className={PRIMARY}>
            <Printer className="h-4 w-4" />
            {t('print')}
          </button>
        </div>
      </div>
      <div className="mx-auto grid max-w-4xl grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3 print:grid-cols-2">
        {tables.map((table) => (
          <article
            key={table.id}
            className="flex break-inside-avoid flex-col items-center gap-3 rounded-2xl border border-dashed border-line p-6 text-center"
          >
            <p className="font-display text-lg font-semibold">{outlet?.name}</p>
            {table.qrKey && <QRCodeSVG value={tableUrl(table.qrKey)} size={190} level="M" />}
            <p className="font-display text-3xl font-semibold">{t('table', { table: table.label })}</p>
            <p className="text-[12px] text-muted">{t('cardScan')}</p>
          </article>
        ))}
      </div>
    </div>
  );
}
