import { useState } from 'react';
import { Printer } from 'lucide-react';
import { StaffDialog } from '@pos/features/staff/StaffCard';
import { useLanguage, useTexts } from '@pos/i18n';
import { core, problemText, useJobs, type Job } from './core';
import { texts } from './texts';

/** How people speak of a slip. */
export function useJobWords() {
  const t = useTexts(texts);
  const { language } = useLanguage();
  return {
    what: (job: Job) => {
      const table = job.isTakeaway ? job.table : t('table', { table: job.table });
      return `${t('order', { number: job.orderNumber })} · ${table}`;
    },
    time: (job: Job) =>
      new Date(job.at).toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit' }),
  };
}

const RESULT = {
  printed: 'text-[#26593F]',
  failed: 'text-[#B42323]',
  part_way: 'text-[#B42323]',
  busy: 'text-[#9A5A0A]',
};
const SMALL =
  'min-h-[36px] rounded-lg border border-line bg-white px-3 text-[12px] font-semibold hover:bg-sand disabled:opacity-60';

export default function JobsScreen({ onNotify }: { onNotify: (message: string) => void }) {
  const t = useTexts(texts);
  const words = useJobWords();
  const jobs = useJobs();
  const [picture, setPicture] = useState<string | null>(null);
  const fail = (error: unknown) => onNotify(problemText(error));

  if (!jobs) return null;
  if (jobs.length === 0) {
    return (
      <p className="rounded-3xl border border-dashed border-line bg-white px-6 py-14 text-center text-[14px] font-medium">
        {t('jobsEmpty')}
      </p>
    );
  }
  return (
    <>
      <ul className="divide-y divide-line rounded-2xl border border-line bg-white px-5">
        {jobs.map((job) => {
          const marks = [
            job.kind && job.kind !== 'order' && t(`kind_${job.kind}`),
            job.isCopy && t('copy'),
            job.isDuplicate && t('duplicate'),
            job.isBackup && t('standIn'),
          ].filter(Boolean);
          const result = job.outcome ?? 'busy';
          return (
            <li key={job.id} className="flex flex-wrap items-center justify-between gap-3 py-3.5">
              <div>
                <p className="text-[14px] font-semibold">{words.what(job)}</p>
                <p className="text-[12px] text-muted">
                  {[words.time(job), job.printer, ...marks].join(' · ')}
                </p>
                <p className={`text-[12px] font-semibold ${RESULT[result]}`}>
                  {t(`result_${result}`)}
                  {job.outcome === 'failed' && job.state && ` · ${t(`state_${job.state}`)}`}
                </p>
              </div>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => void core.preview(job.id).then(setPicture, fail)}
                  className={SMALL}
                >
                  {t('preview')}
                </button>
                <button
                  type="button"
                  disabled={!job.outcome}
                  onClick={() =>
                    void core.printAgain(job.id).then(() => onNotify(t('againSent')), fail)
                  }
                  className={SMALL}
                >
                  {t('again')}
                </button>
              </div>
            </li>
          );
        })}
      </ul>
      {picture && <PaperDialog picture={picture} onClose={() => setPicture(null)} />}
    </>
  );
}

/** A slip as it comes out of the printer. The same code drew it. */
export function PaperDialog({ picture, onClose }: { picture: string; onClose: () => void }) {
  const t = useTexts(texts);
  return (
    <StaffDialog
      icon={Printer}
      title={t('preview')}
      hint=""
      closeLabel={t('close')}
      onClose={onClose}
    >
      <div className="bg-white p-4 shadow-md">
        <img src={picture} alt={t('preview')} className="mx-auto w-full max-w-[320px]" />
      </div>
    </StaffDialog>
  );
}
