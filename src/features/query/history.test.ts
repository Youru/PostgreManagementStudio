import { describe, expect, it } from 'vitest';
import type { HistoryEntry, QueryResult } from '@/shared/api/bindings';
import { AppError } from '@/shared/api/call';
import { formatDuration, groupByDay, searchEntries, toEntry } from './history';

const startedAt = new Date('2026-03-04T10:00:00Z');
const statement = (text: string, command = 'select') => ({ text, start: 0, end: text.length, command });
const entry = (sql: string, executedAt = ''): HistoryEntry => ({
  sql,
  executedAt,
  status: 'succeeded',
  elapsedMs: 1,
  rowCount: null,
  error: null,
  database: 'app',
});

describe('toEntry', () => {
  const ran = (text: string, command: string, change: Partial<QueryResult> = {}) => {
    const result = { columns: [], rows: [], truncated: false, rowCount: 2, elapsedMs: 7, ...change };
    return toEntry({ outcome: { statement: statement(text, command), result }, startedAt, elapsedMs: 99 }, 'app');
  };
  const failed = (code: string) =>
    toEntry({ outcome: { statement: statement('x'), error: new AppError(code, 'oops') }, startedAt, elapsedMs: 12.6 }, 'app');

  it('keeps the count only when it means something', () => {
    const columns = [{ name: 'a', dataType: 'int4' }];
    expect(ran('select 1', 'select', { columns })).toMatchObject({ status: 'succeeded', elapsedMs: 7, rowCount: 2 });
    expect(ran('select 1', 'select', { columns, truncated: true })?.rowCount).toBeNull();
    expect(ran('delete', 'delete')?.rowCount).toBe(2);
    expect(ran('create', 'create')?.rowCount).toBeNull();
  });

  it('tells failures from cancellations', () => {
    expect(failed('query.failed')).toMatchObject({ status: 'failed', error: 'oops', elapsedMs: 13 });
    expect(failed('query.cancelled')).toMatchObject({ status: 'cancelled', error: null });
  });

  it('leaves out what never ran', () => {
    expect(failed('connection.unreachable')).toBeNull();
  });

  it('leaves out passwords', () => {
    expect(ran("create role a login PASSWORD 'x'", 'create')).toBeNull();
    expect(ran("alter user a with password\n E'x'", 'alter')).toBeNull();
    expect(ran("select password from users where name = 'x'", 'select')).not.toBeNull();
  });
});

it('searches every word, whatever the case and the line breaks', () => {
  const entries = [entry('SELECT *\nFROM orders'), entry('select * from users')];

  expect(searchEntries(entries, ' Orders  select ')).toEqual([entries[0]]);
  expect(searchEntries(entries, '')).toEqual(entries);
});

it('groups by local day', () => {
  const at = (day: number, hour: number) => new Date(2026, 2, day, hour).toISOString();
  const entries = [entry('a', at(1, 9)), entry('b', at(1, 0)), entry('c', at(0, 23)), entry('d', at(-5, 8))];

  const days = groupByDay(entries, new Date(2026, 2, 1, 12));

  expect(days.map((d) => [d.label, d.entries.map((e) => e.sql).join()])).toEqual([
    ["Aujourd'hui", 'a,b'],
    ['Hier', 'c'],
    ['lundi 23 février 2026', 'd'],
  ]);
});

it.each([
  [999, '999 ms'],
  [1540, '1,5 s'],
  [125_000, '2 min 5 s'],
])('formats %i ms as %s', (ms, expected) => expect(formatDuration(ms)).toBe(expected));
