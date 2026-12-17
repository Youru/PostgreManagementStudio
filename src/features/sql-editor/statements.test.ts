import { describe, expect, it } from 'vitest';
import { locate, splitStatements, statementsToRun } from './statements';

const texts = (sql: string) => splitStatements(sql).map((statement) => statement.text);

/** `|` marks the cursor, or both ends of the selection. */
function run(marked: string) {
  const start = marked.indexOf('|');
  const end = Math.max(start, marked.lastIndexOf('|') - 1);
  return statementsToRun(marked.replaceAll('|', ''), { start, end }).map((statement) => statement.text);
}

describe('splitStatements', () => {
  it('leaves out semicolons, comments and empty statements', () => {
    const sql = '-- first\nselect 1; ;\n/* ; */ SELECT 2 -- end';

    expect(splitStatements(sql)).toEqual([
      { text: 'select 1', start: 9, end: 17, command: 'select' },
      { text: 'SELECT 2', start: 29, end: 37, command: 'select' },
    ]);
  });

  it.each([
    "SELECT ';', $$ ; $$, \";\" FROM t",
    'CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT 1; SELECT CASE WHEN true THEN 1 END; END',
    'CREATE RULE r AS ON INSERT TO t DO (SELECT 1; SELECT 2)',
  ])('keeps %s whole', (sql) => {
    expect(texts(`${sql}; SELECT 3`)).toEqual([sql, 'SELECT 3']);
  });

  it('splits transactions', () => {
    expect(texts('BEGIN; UPDATE t SET a = 1; END; SELECT 1')).toHaveLength(4);
  });
});

describe('statementsToRun', () => {
  it.each([
    ['sel|ect 1;\nselect 2', 'select 1'],
    ['select 1;|\nselect 2', 'select 1'],
    ['select 1; |\nselect 2', 'select 1'],
    ['select 1;\n|select 2', 'select 2'],
    ['select 1;\n|\nselect 2', 'select 2'],
    ['select 1;\n\n|', 'select 1'],
    ['|  select 1', 'select 1'],
  ])('finds the statement under the cursor in %j', (marked, expected) => {
    expect(run(marked)).toEqual([expected]);
  });

  it('runs all that is selected', () => {
    expect(run('select 1; |select 2; select 3|; select 4')).toEqual(['select 2', 'select 3']);
  });

  it('finds nothing in an empty text', () => {
    expect(run('|')).toEqual([]);
    expect(run('-- note|')).toEqual([]);
  });
});

describe('locate', () => {
  it('turns a character position into the word of the editor', () => {
    const sql = "select 1; select '😀', nope from t";
    const statement = splitStatements(sql)[1]!;

    // PostgreSQL counts the emoji as one character, JavaScript as two.
    const range = locate(statement, 13);

    expect(sql.slice(range.start, range.end)).toBe('nope');
  });
});
