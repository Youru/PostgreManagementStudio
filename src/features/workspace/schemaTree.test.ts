import { describe, expect, it } from 'vitest';
import type { Schema } from '@/shared/api/bindings';
import { filterSchemas, initiallyExpanded, moveForKey, rowKey, visibleRows } from './schemaTree';

const table = (name: string) => ({
  name,
  kind: 'table' as const,
  columns: [{ name: 'id', dataType: 'integer', nullable: false, primaryKey: true }],
  foreignKeys: [],
});
const schemas: Schema[] = [
  { name: 'audit', searchRank: null, relations: [table('logs')] },
  { name: 'public', searchRank: null, relations: [table('orders'), table('order.lines'), table('users')] },
  { name: 'void', searchRank: null, relations: [] },
];

describe('visibleRows', () => {
  it('lists only the children of expanded rows', () => {
    const rows = visibleRows(schemas, new Set([rowKey('audit'), rowKey('audit', 'logs'), rowKey('public', 'users')]));

    expect(rows.map((r) => [r.level, r.label])).toEqual([
      [1, 'audit'],
      [2, 'logs'],
      [3, 'id'],
      [1, 'public'],
      [1, 'void'],
    ]);
  });

  it('gives every row a distinct key, even with dots in names', () => {
    const tricky = [
      { name: 'a.b', searchRank: null, relations: [table('c')] },
      { name: 'a', searchRank: null, relations: [table('b.c')] },
    ];

    const rows = visibleRows(tricky, new Set([rowKey('a.b'), rowKey('a')]));

    expect(new Set(rows.map((r) => r.key)).size).toBe(4);
  });
});

describe('filterSchemas', () => {
  const names = (filter: string) =>
    filterSchemas(schemas, filter).map((s) => [s.name, ...s.relations.map((r) => r.name)]);

  it('keeps everything when blank', () => {
    expect(names('  ')).toHaveLength(3);
  });

  it('matches relation names ignoring case and drops empty schemas', () => {
    expect(names('ORDER')).toEqual([['public', 'orders', 'order.lines']]);
  });

  it('matches qualified names', () => {
    expect(names('audit.l')).toEqual([['audit', 'logs']]);
    expect(names('order.l')).toEqual([['public', 'order.lines']]);
  });
});

describe('initiallyExpanded', () => {
  it('opens public, else the only schema, else nothing', () => {
    expect([...initiallyExpanded(schemas)]).toEqual([rowKey('public')]);
    expect([...initiallyExpanded(schemas.slice(0, 1))]).toEqual([rowKey('audit')]);
    expect([...initiallyExpanded([])]).toEqual([]);
  });
});

describe('moveForKey', () => {
  // 0 audit, 1 logs, 2 id, 3 public (closed), 4 void (empty)
  const rows = visibleRows(schemas, new Set([rowKey('audit'), rowKey('audit', 'logs')]));

  it.each([
    ['ArrowDown', 4, { focus: 4 }],
    ['ArrowUp', 0, { focus: 0 }],
    ['ArrowRight', 0, { focus: 1 }],
    ['ArrowRight', 3, { toggle: 3 }],
    ['ArrowRight', 4, null],
    ['ArrowLeft', 2, { focus: 1 }],
    ['ArrowLeft', 1, { toggle: 1 }],
    ['ArrowLeft', 3, null],
    ['Enter', 3, { toggle: 3 }],
    ['End', 0, { focus: 4 }],
    ['ArrowDown', -1, { focus: 0 }],
    ['x', 0, null],
  ])('%s on row %i gives %o', (key, index, expected) => {
    expect(moveForKey(key, rows, index)).toEqual(expected);
  });
});
