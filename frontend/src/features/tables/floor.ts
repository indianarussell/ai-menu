import type { Floor, FloorTable, Party } from '../../api/client';
import type { Translate } from '../../i18n';
import type { TableText } from '../../i18n/tables';

/** "2" comes before "10". */
export const byLabel = (a: { label: string }, b: { label: string }) =>
  a.label.localeCompare(b.label, undefined, { numeric: true });

export const partyAt = (floor: Floor, table: FloorTable) =>
  floor.parties.find((party) => party.tableIds.includes(table.id));

export const freeTables = (floor: Floor) =>
  floor.tables.filter((table) => !partyAt(floor, table)).sort(byLabel);

/** "Table 4 + 5", or just the name for takeaway. */
export const partyName = (party: Pick<Party, 'label' | 'tableIds'>, t: Translate<TableText>) =>
  party.tableIds.length > 0 ? t('table', { table: party.label }) : party.label;

/** "1-12", or names between commas. Null when it can't be a list of tables. */
export function parseLabels(text: string): string[] | null {
  const range = /^\s*(\d{1,3})\s*[-–]\s*(\d{1,3})\s*$/.exec(text);
  const labels = range
    ? Array.from({ length: Math.max(0, Number(range[2]) - Number(range[1]) + 1) }, (_, i) =>
        String(Number(range[1]) + i),
      )
    : text
        .split(',')
        .map((label) => label.trim())
        .filter(Boolean);
  const isFine = labels.length > 0 && labels.length <= 100;
  return isFine && labels.every((label) => label.length <= 10) ? labels : null;
}
