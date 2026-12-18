import { describe, expect, it } from 'vitest';
import type { TableColumn, TablePage } from '@/shared/api/bindings';
import {
  addRow,
  cellOf,
  countChanges,
  emptyEdits,
  isEdited,
  nextSort,
  removeNewRow,
  setCell,
  setNewCell,
  toChanges,
  toggleDeleted,
} from './tableEdits';

const column = (name: string, primaryKey = false): TableColumn => ({
  name,
  dataType: 'text',
  nullable: true,
  primaryKey,
  hasDefault: false,
  generated: false,
});

const page: TablePage = {
  columns: [column('a', true), column('name'), column('b', true)],
  rows: [
    ['1', 'apple', 'x'],
    ['2', null, 'y'],
  ],
  hasMore: false,
  editable: true,
};

describe('edits', () => {
  it('keeps a change until the value read comes back', () => {
    let edits = setCell(page, emptyEdits(), 0, 1, 'pear');
    expect(cellOf(page, edits, 0, 1)).toBe('pear');
    expect(isEdited(edits, 0, 1)).toBe(true);
    expect(countChanges(edits)).toBe(1);

    edits = setCell(page, edits, 1, 1, null);
    expect(countChanges(edits)).toBe(1);
    edits = setCell(page, edits, 0, 1, 'apple');
    expect(edits.updated).toEqual({});
  });

  it('adds new rows at the top and gives their columns back their default', () => {
    let edits = addRow(addRow(emptyEdits()));
    edits = setNewCell(edits, 0, 1, 'fig');
    edits = setNewCell(edits, 0, 2, null);
    edits = setNewCell(edits, 0, 2, undefined);
    expect(edits.inserted).toEqual([{ 1: 'fig' }, {}]);
    expect(removeNewRow(edits, 0).inserted).toEqual([{}]);
  });

  it('marks rows to delete and keeps them again', () => {
    const edits = toggleDeleted(emptyEdits(), 1);
    expect(edits.deleted).toEqual([1]);
    expect(toggleDeleted(edits, 1).deleted).toEqual([]);
  });
});

describe('toChanges', () => {
  it('finds rows by their whole key, as read', () => {
    let edits = setCell(page, emptyEdits(), 0, 0, '10');
    edits = setCell(page, edits, 0, 1, null);
    edits = setCell(page, edits, 1, 1, 'kiwi');
    edits = toggleDeleted(edits, 1);
    edits = setNewCell(addRow(edits), 0, 1, 'first');
    edits = setNewCell(addRow(edits), 0, 1, 'second');

    expect(toChanges(page, edits)).toEqual({
      updates: [
        {
          key: [
            { column: 'a', value: '1' },
            { column: 'b', value: 'x' },
          ],
          values: [
            { column: 'a', value: '10' },
            { column: 'name', value: null },
          ],
        },
      ],
      inserts: [[{ column: 'name', value: 'first' }], [{ column: 'name', value: 'second' }]],
      deletes: [
        [
          { column: 'a', value: '2' },
          { column: 'b', value: 'y' },
        ],
      ],
    });
  });
});

it('sorts up, down, then not at all', () => {
  expect(nextSort(null, 'a')).toEqual({ column: 'a', descending: false });
  expect(nextSort({ column: 'a', descending: false }, 'a')).toEqual({ column: 'a', descending: true });
  expect(nextSort({ column: 'a', descending: true }, 'a')).toBeNull();
  expect(nextSort({ column: 'a', descending: true }, 'b')).toEqual({ column: 'b', descending: false });
});
