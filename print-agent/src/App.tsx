import { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from '@tauri-apps/plugin-notification';
import { LANGUAGES, useLanguage, useTexts, type Language } from '@pos/i18n';
import { playNewOrderChime } from '@pos/shared/audioChime';
import { useToast } from '@pos/shared/useToast';
import ConnectScreen from './ConnectScreen';
import { core, useSnapshot, type Alert } from './core';
import JobsScreen, { useJobWords } from './JobsScreen';
import PrintersScreen from './PrintersScreen';
import StatusScreen, { useHeadline } from './StatusScreen';
import { texts } from './texts';

const TABS = [
  { key: 'status', label: 'tabStatus' },
  { key: 'printers', label: 'tabPrinters' },
  { key: 'jobs', label: 'tabJobs' },
] as const;
type Tab = (typeof TABS)[number]['key'];

async function notify(title: string, body: string) {
  const mayShow =
    (await isPermissionGranted()) || (await requestPermission()) === 'granted';
  if (mayShow) sendNotification({ title, body });
}

/** A sound and a notification, also while the window is closed. */
function useAlerts() {
  const t = useTexts(texts);
  const { what } = useJobWords();
  useEffect(() => {
    const listening = listen<Alert>('alert', ({ payload: { job, printer } }) => {
      playNewOrderChime();
      const state = t(job.outcome === 'part_way' ? 'result_part_way' : `state_${job.state ?? 'offline'}`);
      void notify(t('alertTitle'), `${what(job)}. ${t('printerState', { name: printer, state })}`);
    });
    return () => void listening.then((stop) => stop());
  });
}

export default function App() {
  const t = useTexts(texts);
  const { language, choose } = useLanguage();
  const now = useSnapshot();
  const headline = useHeadline();
  const [tab, setTab] = useState<Tab>('status');
  const [toast, showToast] = useToast(3200);
  useAlerts();

  const tooltip = now?.isConnected ? headline(now).title : t('connectTitle');
  useEffect(() => {
    void core.setTrayWords(tooltip, t('trayOpen'), t('trayQuit'));
  }, [tooltip, t]);

  if (!now) return null;
  return (
    <div className="min-h-screen bg-cream text-espresso">
      <header className="sticky top-0 z-30 border-b border-line bg-white/95 backdrop-blur-md">
        <div className="mx-auto flex max-w-2xl flex-wrap items-center justify-between gap-3 px-4 py-3">
          {now.isConnected ? (
            <nav className="flex gap-1.5">
              {TABS.map(({ key, label }) => (
                <button
                  key={key}
                  type="button"
                  aria-pressed={tab === key}
                  onClick={() => setTab(key)}
                  className={`min-h-[36px] rounded-full px-4 text-[13px] font-semibold transition ${
                    tab === key
                      ? 'bg-espresso text-white'
                      : 'border border-line bg-white text-muted hover:text-espresso'
                  }`}
                >
                  {t(label)}
                </button>
              ))}
            </nav>
          ) : (
            <p className="font-display text-lg font-semibold">Kopi Print</p>
          )}
          <select
            aria-label={t('language')}
            value={language}
            onChange={(e) => choose(e.target.value as Language)}
            className="rounded-full border border-line bg-white px-3 py-1.5 text-[12px] font-semibold"
          >
            {LANGUAGES.map(({ code, label }) => (
              <option key={code} value={code}>
                {label}
              </option>
            ))}
          </select>
        </div>
      </header>

      {now.isConnected ? (
        <main className="mx-auto max-w-2xl px-4 py-5">
          {tab === 'status' && <StatusScreen now={now} />}
          {tab === 'printers' && <PrintersScreen now={now} onNotify={showToast} />}
          {tab === 'jobs' && <JobsScreen onNotify={showToast} />}
        </main>
      ) : (
        <ConnectScreen server={now.server} />
      )}

      {toast && (
        <div
          role="status"
          className="pointer-events-none fixed bottom-6 left-1/2 z-[70] -translate-x-1/2"
        >
          <div className="animate-slide-up rounded-full bg-espresso px-4 py-2 text-[12px] font-semibold text-white shadow-lg">
            {toast}
          </div>
        </div>
      )}
    </div>
  );
}
