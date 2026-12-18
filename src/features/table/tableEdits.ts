import type { CellValue, FilterOperator, TableChanges, TablePage } from '@/shared/api/bindings';

/** Value of a cell: text, `null` for NULL, or `undefined` for the default of a new row. */
export type CellText = string | null | undefined;

/** Changes not saved yet. Rows and columns are positions in the page. */
export interface Edits {
  /** New values by row, then by column. */
  updated: Record<number, Record<number, string | null>>;
  deleted: number[];
  /** New rows, by column; a missing column gets its default. */
  inserted: Record<number, string | null>[];
}

export const emptyEdits = (): Edits => ({ updated: {}, deleted: [], inserted: [] });

export const countChanges = (edits: Edits) =>
  Object.keys(edits.updated).length + edits.deleted.length + edits.inserted.length;

/** Value shown in a row of the page, edited or not. */
export function cellOf(page: TablePage, edits: Edits, row: number, column: number): string | null {
  const updated = edits.updated[row];
  if (updated && column in updated) return updated[column]!;
  return page.rows[row]?.[column] ?? null;
}

export const isEdited = (edits: Edits, row: number, column: number) => column in (edits.updated[row] ?? {});

/** Changes a cell of the page; going back to the value read drops the change. */
export function setCell(page: TablePage, edits: Edits, row: number, column: number, value: string | null): Edits {
  const values = { ...edits.updated[row] };
  if (page.rows[row]?.[column] === value) delete values[column];
  else values[column] = value;
  const updated = { ...edits.updated };
  if (Object.keys(values).length > 0) updated[row] = values;
  else delete updated[row];
  return { ...edits, updated };
}

/** `undefined` gives the column its default back. */
export function setNewCell(edits: Edits, index: number, column: number, value: CellText): Edits {
  const inserted = edits.inserted.map((cells, i) => {
    if (i !== index) return cells;
    const changed = { ...cells };
    if (value === undefined) delete changed[column];
    else changed[column] = value;
    return changed;
  });
  return { ...edits, inserted };
}

export const addRow = (edits: Edits): Edits => ({ ...edits, inserted: [{}, ...edits.inserted] });

export const removeNewRow = (edits: Edits, index: number): Edits => ({
  ...edits,
  inserted: edits.inserted.filter((_, i) => i !== index),
});

/** Marks a row to delete, or keeps it again. */
export function toggleDeleted(edits: Edits, row: number): Edits {
  const deleted = edits.deleted.includes(row) ? edits.deleted.filter((r) => r !== row) : [...edits.deleted, row];
  return { ...edits, deleted };
}

/** What to send to the server. Changes to deleted rows are dropped. */
export function toChanges(page: TablePage, edits: Edits): TableChanges {
  const { columns, rows } = page;
  const key = (row: number): CellValue[] =>
    columns.flatMap((column, i) => (column.primaryKey ? [{ column: column.name, value: rows[row]?.[i] ?? null }] : []));
  const cells = (values: Record<number, string | null>): CellValue[] =>
    Object.entries(values).map(([i, value]) => ({ column: columns[Number(i)]!.name, value }));
  return {
    updates: Object.entries(edits.updated)
      .filter(([row]) => !edits.deleted.includes(Number(row)))
      .map(([row, values]) => ({ key: key(Number(row)), values: cells(values) })),
    // Shown first, the last one added at the top: saved in the order they were added.
    inserts: [...edits.inserted].reverse().map(cells),
    deletes: [...edits.deleted].sort((a, b) => a - b).map(key),
  };
}

export const OPERATORS: { value: FilterOperator; label: string }[] = [
  { value: 'contains', label: 'contient' },
  { value: 'equals', label: '=' },
  { value: 'not-equals', label: '≠' },
  { value: 'less', label: '<' },
  { value: 'less-or-equal', label: '≤' },
  { value: 'greater', label: '>' },
  { value: 'greater-or-equal', label: '≥' },
  { value: 'starts-with', label: 'commence par' },
  { value: 'is-null', label: 'est NULL' },
  { value: 'is-not-null', label: "n'est pas NULL" },
];

export const needsValue = (operator: FilterOperator) => operator !== 'is-null' && operator !== 'is-not-null';

/** Next sort when a column header is clicked: ascending, descending, then none. */
export function nextSort(current: { column: string; descending: boolean } | null, column: string) {
  if (current?.column !== column) return { column, descending: false };
  return current.descending ? null : { column, descending: true };
}
