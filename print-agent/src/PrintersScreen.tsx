import { useState, type FormEvent } from 'react';
import { Plus, Printer as PrinterIcon, Search } from 'lucide-react';
import { DANGER, Field, INPUT, PLAIN, PRIMARY, StaffDialog } from '@pos/features/staff/StaffCard';
import { useTexts } from '@pos/i18n';
import ApprovalDialog from './ApprovalDialog';
import { core, useAction, type Printer, type PrinterSettings, type Snapshot } from './core';
import { PaperDialog } from './JobsScreen';
import { StateLabel } from './StatusScreen';
import { texts } from './texts';

const RAW_PORT = 9100;
const PAPERS = [576, 384] as const;
const SMALL =
  'inline-flex min-h-[36px] items-center rounded-lg border border-line bg-white px-3 text-[12px] font-semibold hover:bg-sand disabled:opacity-60';

type Asking =
  | { what: 'add'; printer: PrinterSettings }
  | { what: 'remove'; printer: PrinterSettings }
  | { what: 'disconnect' };

export default function PrintersScreen({
  now,
  onNotify,
}: {
  now: Snapshot;
  onNotify: (message: string) => void;
}) {
  const t = useTexts(texts);
  /** `null` is a new printer. */
  const [editing, setEditing] = useState<Printer | null | undefined>(undefined);
  const [asking, setAsking] = useState<Asking | null>(null);
  const [picture, setPicture] = useState<string | null>(null);

  return (
    <div className="space-y-4">
      <ul className="space-y-3 empty:hidden">
        {now.printers.map((printer) => (
          <PrinterCard
            key={printer.id}
            printer={printer}
            onEdit={() => setEditing(printer)}
            onRemove={() => setAsking({ what: 'remove', printer })}
            onTested={(png) =>
              printer.connection.kind === 'screen' ? setPicture(png) : onNotify(t('tested'))
            }
          />
        ))}
      </ul>
      <button type="button" onClick={() => setEditing(null)} className={`w-full ${PRIMARY}`}>
        <Plus className="h-4 w-4" />
        {t('add')}
      </button>

      <section className="rounded-2xl border border-line bg-white p-5">
        <p className="text-[13px] font-semibold">{t('connectedTo', { name: now.outlet })}</p>
        <p className="mt-0.5 break-all text-[12px] text-muted">{now.server}</p>
        <button
          type="button"
          onClick={() => setAsking({ what: 'disconnect' })}
          className={`mt-3 ${DANGER}`}
        >
          {t('disconnect')}
        </button>
      </section>

      {editing !== undefined && (
        <PrinterDialog
          printer={editing}
          onClose={() => setEditing(undefined)}
          onNew={(printer) => {
            setEditing(undefined);
            setAsking({ what: 'add', printer });
          }}
        />
      )}
      {asking && (
        <ApprovalDialog
          title={
            asking.what === 'remove'
              ? t('removeTitle', { name: asking.printer.name })
              : asking.what === 'disconnect'
                ? t('disconnect')
                : t('approve')
          }
          hint={
            asking.what === 'remove'
              ? t('removeHint')
              : asking.what === 'disconnect'
                ? t('disconnectHint')
                : ''
          }
          action={(approval) =>
            asking.what === 'add'
              ? core.addPrinter(asking.printer, approval)
              : asking.what === 'remove'
                ? core.removePrinter(asking.printer.id, approval)
                : core.disconnect(approval)
          }
          onDone={() => setAsking(null)}
          onClose={() => setAsking(null)}
        />
      )}
      {picture && <PaperDialog picture={picture} onClose={() => setPicture(null)} />}
    </div>
  );
}

function PrinterCard({
  printer,
  onEdit,
  onRemove,
  onTested,
}: {
  printer: Printer;
  onEdit: () => void;
  onRemove: () => void;
  onTested: (picture: string) => void;
}) {
  const t = useTexts(texts);
  const { isBusy, problem, run } = useAction();
  const { connection } = printer;
  return (
    <li className="rounded-2xl border border-line bg-white p-5">
      <div className="flex items-start justify-between gap-3">
        <div>
          <h2 className="font-display text-lg font-semibold">{printer.name}</h2>
          <p className="text-[12px] text-muted">
            {connection.kind === 'screen' ? t('kind_screen') : connection.host}
            {' · '}
            {t('paperShort', { mm: printer.paperDots === 384 ? 58 : 80 })}
          </p>
        </div>
        <StateLabel state={printer.state} />
      </div>
      {problem && (
        <p role="alert" className="mt-2 text-[13px] font-medium text-[#B42323]">
          {problem}
        </p>
      )}
      <div className="mt-3 flex flex-wrap gap-2">
        <button
          type="button"
          disabled={isBusy}
          onClick={() => void run(async () => onTested(await core.testPrint(printer.id)))}
          className={SMALL}
        >
          {t('test')}
        </button>
        <button type="button" onClick={onEdit} className={SMALL}>
          {t('edit')}
        </button>
        <button type="button" onClick={onRemove} className={`${SMALL} text-[#B42323]`}>
          {t('remove')}
        </button>
      </div>
    </li>
  );
}

function PrinterDialog({
  printer,
  onClose,
  onNew,
}: {
  printer: Printer | null;
  onClose: () => void;
  /** A new one still needs a manager. */
  onNew: (printer: PrinterSettings) => void;
}) {
  const t = useTexts(texts);
  const old = printer?.connection;
  const [name, setName] = useState(printer?.name ?? t('nameKitchen'));
  const [kind, setKind] = useState(old?.kind ?? 'network');
  const [host, setHost] = useState(old?.kind === 'network' ? old.host : '');
  const [paperDots, setPaperDots] = useState(printer?.paperDots ?? 576);
  const [found, setFound] = useState<string[] | null>(null);
  const search = useAction();
  const save = useAction();

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const settings: PrinterSettings = {
      id: printer?.id ?? crypto.randomUUID(),
      name: name.trim(),
      paperDots,
      connection:
        kind === 'screen'
          ? { kind }
          : { kind, host: host.trim(), port: old?.kind === 'network' ? old.port : RAW_PORT },
    };
    if (printer) void save.run(() => core.editPrinter(settings), onClose);
    else onNew(settings);
  }

  return (
    <StaffDialog
      icon={PrinterIcon}
      title={t(printer ? 'editTitle' : 'add')}
      hint={printer?.name ?? ''}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        <Field label={t('name')}>
          <input
            required
            maxLength={40}
            value={name}
            onChange={(e) => setName(e.target.value)}
            className={INPUT}
          />
        </Field>
        <Field label={t('kind')}>
          <select
            value={kind}
            onChange={(e) => setKind(e.target.value as 'network' | 'screen')}
            className={INPUT}
          >
            <option value="network">{t('kind_network')}</option>
            <option value="screen">{t('kind_screen')}</option>
          </select>
        </Field>
        {kind === 'network' && (
          <>
            <Field label={t('host')} hint={t('hostHint')}>
              <input
                required
                spellCheck={false}
                pattern="[A-Za-z0-9.\-]+"
                value={host}
                onChange={(e) => setHost(e.target.value)}
                className={INPUT}
              />
            </Field>
            <button
              type="button"
              disabled={search.isBusy}
              onClick={() => void search.run(async () => setFound(await core.findPrinters()))}
              className={PLAIN}
            >
              <Search className="h-4 w-4" />
              {t(search.isBusy ? 'finding' : 'find')}
            </button>
            {found?.length === 0 && <p className="text-[12px] text-muted">{t('foundNone')}</p>}
            {found && found.length > 0 && (
              <div className="flex flex-wrap gap-2">
                {found.map((address) => (
                  <button
                    key={address}
                    type="button"
                    aria-pressed={host === address}
                    onClick={() => setHost(address)}
                    className={`min-h-[36px] rounded-full px-3 text-[13px] font-semibold ${
                      host === address ? 'bg-espresso text-white' : 'border border-line bg-white'
                    }`}
                  >
                    {address}
                  </button>
                ))}
              </div>
            )}
          </>
        )}
        <Field label={t('paper')}>
          <select
            value={paperDots}
            onChange={(e) => setPaperDots(Number(e.target.value))}
            className={INPUT}
          >
            {PAPERS.map((dots) => (
              <option key={dots} value={dots}>
                {t(`paper_${dots}`)}
              </option>
            ))}
          </select>
        </Field>
        {save.problem && (
          <p role="alert" className="text-[13px] font-medium text-[#B42323]">
            {save.problem}
          </p>
        )}
        <button type="submit" disabled={save.isBusy} className={`w-full ${PRIMARY}`}>
          {t(printer ? 'save' : 'next')}
        </button>
      </form>
    </StaffDialog>
  );
}
