import { describe, expect, it } from 'vitest';
import type { ForeignKey, Relation, Schema } from '@/shared/api/bindings';
import { Catalog } from './catalog';
import { complete } from './complete';

const table = (name: string, columns: string[], foreignKeys: ForeignKey[] = []): Relation => ({
  name,
  kind: 'table',
  columns: columns.map((column) => ({ name: column, dataType: 'integer', nullable: true, primaryKey: false })),
  foreignKeys,
});
const key = (columns: string[], targetSchema: string, targetRelation: string, targetColumns: string[]) => ({
  columns,
  targetSchema,
  targetRelation,
  targetColumns,
});
const schemas: Schema[] = [
  {
    name: 'public',
    searchRank: 1,
    relations: [
      table('customers', ['id', 'email', 'parent_id'], [key(['parent_id'], 'public', 'customers', ['id'])]),
      table('orders', ['id', 'customer_id', 'total'], [key(['customer_id'], 'public', 'customers', ['id'])]),
      table('order_lines', ['order_id', 'line', 'Label'], [key(['order_id'], 'public', 'orders', ['id'])]),
    ],
  },
  {
    name: 'stock',
    searchRank: null,
    relations: [
      table('orders', ['ref']),
      table('moves', ['order_id', 'line'], [key(['order_id', 'line'], 'public', 'order_lines', ['order_id', 'line'])]),
    ],
  },
];
const catalog = new Catalog(schemas);

/** `|` marks the cursor. */
function at(marked: string) {
  const offset = marked.indexOf('|');
  return complete(marked.replace('|', ''), offset, catalog);
}
const inserts = (marked: string, ...kinds: string[]) =>
  (at(marked)?.suggestions ?? []).filter((s) => kinds.includes(s.kind)).map((s) => s.insertText);
const columns = (marked: string) => inserts(marked, 'column');

describe('tables', () => {
  it.each([
    'SELECT * FROM |',
    'SELECT * FROM orders, |',
    'UPDATE |',
    'INSERT INTO |',
    'DELETE FROM |',
    'ALTER TABLE |',
    'select 1;\nselect * from cu|',
  ])('are proposed in %s', (sql) => {
    expect(inserts(sql, 'table')).toEqual(['customers', 'orders', 'order_lines', 'stock.orders', 'stock.moves']);
  });

  it('are limited to the typed schema', () => {
    expect(inserts('SELECT * FROM stock.|', 'table')).toEqual(['orders', 'moves']);
  });

  it('include the CTEs', () => {
    expect(inserts('WITH recent AS (SELECT 1) SELECT * FROM |', 'source')).toEqual(['recent']);
  });

  it.each(['SELECT a IS DISTINCT FROM |', 'SELECT extract(year FROM |)', 'SELECT 1 FROM orders WHERE |'])(
    'are not proposed in %s',
    (sql) => {
      expect(inserts(sql, 'table')).toEqual([]);
    },
  );
});

describe('columns', () => {
  it.each([
    'SELECT o.| FROM orders o',
    'SELECT o.to| FROM orders AS o WHERE 1 = 1',
    'SELECT orders.| FROM orders',
    'SELECT * FROM customers c JOIN orders o ON o.|',
    'SELECT orders.|',
    'SELECT public.orders.|',
    'SELECT * FROM (customers c CROSS JOIN orders o) WHERE o.|',
    'SELECT (SELECT max(o.|)) FROM orders o',
    'DELETE FROM customers USING orders o WHERE o.|',
    'SELECT * FROM customers\n\nSELECT | FROM orders',
    'UPDATE orders SET |',
    'UPDATE orders SET total = 1, |',
    'INSERT INTO orders (|',
    'INSERT INTO orders (id, |) VALUES (1)',
    'INSERT INTO orders (id) VALUES (1) RETURNING |',
    'SELECT 1 FROM customers UNION SELECT | FROM orders',
    `SELECT * FROM orders WHERE note = 'it''s; "' AND |`,
    'SELECT * /* ; FROM customers /* nested */ */ FROM orders WHERE |',
    'SELECT * FROM (SELECT | FROM orders) x, customers',
    'WITH a AS (SELECT | FROM orders) SELECT * FROM customers',
  ])('come from the right table in %s', (sql) => {
    expect(columns(sql)).toEqual(['id', 'customer_id', 'total']);
  });

  it('are qualified only when ambiguous', () => {
    expect(columns('SELECT | FROM orders o JOIN customers c ON true')).toEqual([
      'o.id',
      'customer_id',
      'total',
      'c.id',
      'email',
      'parent_id',
    ]);
  });

  it('of an outer query are visible from a subquery', () => {
    expect(columns('SELECT * FROM customers WHERE EXISTS (SELECT 1 FROM orders WHERE |)')).toEqual([
      'orders.id',
      'customer_id',
      'total',
      'customers.id',
      'email',
      'parent_id',
    ]);
  });

  it('are quoted when needed', () => {
    expect(columns('SELECT l.| FROM order_lines l')).toEqual(['order_id', 'line', '"Label"']);
  });

  it('replace the quotes already typed', () => {
    const result = at('SELECT "La|" FROM order_lines');

    expect(result).toMatchObject({ start: 7, end: 11 });
    expect(result?.suggestions.find((s) => s.label === 'Label')?.insertText).toBe('"Label"');
  });

  it.each([
    ['WITH t AS (SELECT id, total AS n, count(*), a.b::text FROM orders) SELECT | FROM t', ['id', 'n', 'count', 'b']],
    ['WITH t (x, y) AS (SELECT 1, 2) SELECT t.| FROM t', ['x', 'y']],
    ['SELECT s.| FROM (SELECT o.*, 1 AS one FROM orders o) s', ['id', 'customer_id', 'total', 'one']],
    ['WITH RECURSIVE t AS (SELECT id FROM orders UNION SELECT id FROM t) SELECT | FROM t', ['id']],
    ['SELECT | FROM generate_series(1, 3) AS n', ['n']],
  ])('of derived tables are deduced in %s', (sql, expected) => {
    expect(columns(sql)).toEqual(expected);
  });

  it('include the SELECT aliases in ORDER BY', () => {
    const sql = 'SELECT total * 2 AS twice FROM orders ORDER BY |';

    expect(columns(sql)).toEqual(['id', 'customer_id', 'total', 'twice']);
  });

  it('shared by both tables are proposed in USING', () => {
    expect(columns('SELECT * FROM order_lines JOIN stock.moves USING (|)')).toEqual(['order_id', 'line']);
  });

  it('of excluded are available after ON CONFLICT', () => {
    const sql = 'INSERT INTO orders (id) VALUES (1) ON CONFLICT (id) DO UPDATE SET total = excluded.|';

    expect(columns(sql)).toEqual(['id', 'customer_id', 'total']);
  });
});

describe('joins', () => {
  it('follow foreign keys both ways', () => {
    expect(inserts('SELECT * FROM orders JOIN |', 'join')).toEqual([
      'customers ON customers.id = orders.customer_id',
      'order_lines ON order_lines.order_id = orders.id',
    ]);
  });

  it('use aliases when the query does, and composite keys in full', () => {
    expect(inserts('SELECT * FROM order_lines l LEFT JOIN mo|', 'join')).toEqual([
      'orders o ON o.id = l.order_id',
      'stock.moves m ON m.order_id = l.order_id AND m.line = l.line',
    ]);
  });

  it('go up and down when a table references itself', () => {
    const proposals = inserts('SELECT * FROM customers JOIN |', 'join');

    expect(proposals).toContain('customers c ON c.id = customers.parent_id');
    expect(proposals).toContain('customers c ON c.parent_id = customers.id');
  });

  it('complete ON with the condition', () => {
    expect(inserts('SELECT * FROM orders o JOIN customers c ON |', 'join')).toEqual(['c.id = o.customer_id']);
  });

  it.each(['SELECT * FROM orders CROSS JOIN |', 'SELECT * FROM orders JOIN | ON true'])(
    'have no condition in %s',
    (sql) => {
      expect(inserts(sql, 'join')).toEqual([]);
    },
  );
});

describe('elsewhere', () => {
  it.each(["SELECT 'abc|'", 'SELECT 1 -- note|', '/* a| */', 'SELECT 12|', 'SELECT id AS |', 'SELECT $$ a| $$'])(
    'nothing is proposed in %s',
    (sql) => {
      expect(at(sql)).toBeNull();
    },
  );

  it('a statement starts with its keywords', () => {
    expect(inserts('SELECT 1;\n|', 'keyword')).toContain('SELECT');
    expect(inserts('SELECT 1;\n|', 'column', 'function')).toEqual([]);
  });

  it('a single letter after a table stays an alias', () => {
    expect(at('SELECT * FROM orders x|')?.suggestions[0]).toMatchObject({ insertText: 'x', rank: 0 });
  });

  it('a cast proposes types', () => {
    expect(inserts('SELECT total::|', 'type')).toContain('numeric');
    expect(inserts('SELECT CAST(total AS |)', 'type')).toContain('numeric');
  });

  it('never fails while a query is being typed', () => {
    const sql =
      `WITH a (x) AS (SELECT "L" FROM order_lines) INSERT INTO orders (id) SELECT e'\\'', $1::int ` +
      'FROM (a JOIN b USING (x)), LATERAL f(1) AS g (y) WHERE 1 = ANY ($q$ ; $q$) ORDER BY 1; ) , . FROM';

    for (let end = 0; end <= sql.length; end++) {
      expect(() => complete(sql.slice(0, end), end, catalog)).not.toThrow();
      expect(() => complete(sql, end, catalog)).not.toThrow();
    }
  });
});
