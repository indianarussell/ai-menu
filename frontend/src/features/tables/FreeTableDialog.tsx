import { useState, type FormEvent } from 'react';
import { ShoppingBag, Armchair } from 'lucide-react';
import type { FloorTable, FreeState } from '../../api/client';
import { problemText } from '../../api/staff';
import { useTableChange } from '../../api/tables';
import { useTexts } from '../../i18n';
import { tableTexts } from '../../i18n/tables';
import { Field, INPUT, PLAIN, PRIMARY, StaffDialog } from '../staff/StaffCard';

type Props = {
  /** Without a table this starts a takeaway. */
  table: FloorTable | null;
  onOpened: (partyId: string) => void;
  onNotify: (message: string) => void;
  onClose: () => void;
};

export default function FreeTableDialog({ table, onOpened, onNotify, onClose }: Props) {
  const t = useTexts(tableTexts);
  const [name, setName] = useState('');
  const open = useTableChange<{ id: string; label: string }>();
  const mark = useTableChange();
  const busy = open.isPending || mark.isPending;
  const onError = (error: Error) => {
    onNotify(problemText(error));
    onClose();
  };

  function handleOpen(e: FormEvent) {
    e.preventDefault();
    open.mutate(
      { path: '/sessions', body: { tableId: table?.id ?? null, name } },
      {
        onSuccess: ({ id }) => {
          onClose();
          onOpened(id);
        },
        onError,
      },
    );
  }

  const handleMark = (table: FloorTable, state: FreeState) =>
    mark.mutate(
      { path: `/tables/${table.id}/state`, method: 'PUT', body: { state } },
      { onSuccess: onClose, onError },
    );

  return (
    <StaffDialog
      icon={table ? Armchair : ShoppingBag}
      title={table ? t('table', { table: table.label }) : t('newTakeaway')}
      hint={table ? `${t(table.state)} · ${t('freeHint')}` : t('takeaway')}
      closeLabel={t('close')}
      onClose={onClose}
    >
      <form onSubmit={handleOpen} className="space-y-3">
        {!table && (
          <Field label={t('takeawayName')}>
            <input
              type="text"
              maxLength={20}
              value={name}
              onChange={(e) => setName(e.target.value)}
              className={INPUT}
            />
          </Field>
        )}
        <button type="submit" disabled={busy} className={`w-full ${PRIMARY}`}>
          {t(table ? 'openTable' : 'newTakeaway')}
        </button>
        {table?.state === 'vacant' && (
          <button
            type="button"
            disabled={busy}
            onClick={() => handleMark(table, 'reserved')}
            className={`w-full ${PLAIN}`}
          >
            {t('reserve')}
          </button>
        )}
        {table && table.state !== 'vacant' && (
          <button
            type="button"
            disabled={busy}
            onClick={() => handleMark(table, 'vacant')}
            className={`w-full ${PLAIN}`}
          >
            {t('markReady')}
          </button>
        )}
      </form>
    </StaffDialog>
  );
}
