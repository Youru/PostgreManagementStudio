import { beforeEach, describe, expect, it, vi } from 'vitest';
import { loadOptions, quoteIdent, saveOptions, tableRequest, toFormat } from './exportOptions';

const stored = new Map<string, string>();

beforeEach(() => {
  stored.clear();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => void stored.set(key, value),
  });
});

it('quotes names only when needed', () => {
  expect(quoteIdent('orders_2024')).toBe('orders_2024');
  expect(quoteIdent('Orders')).toBe('"Orders"');
  expect(quoteIdent('a "b"')).toBe('"a ""b"""');
});

it('exports a whole table under its name', () => {
  expect(tableRequest('app', 'Sales', 'orders')).toEqual({
    database: 'app',
    title: 'Sales.orders',
    sql: 'SELECT * FROM "Sales".orders',
    fileName: 'orders',
    table: '"Sales".orders',
  });
});

it('sends only the options of the chosen format', () => {
  const options = { format: 'sql' as const, separator: ';', bom: true };

  expect(toFormat(options, 'public.t')).toEqual({ format: 'sql', table: 'public.t' });
  expect(toFormat({ ...options, format: 'csv' }, 't')).toEqual({ format: 'csv', separator: ';', bom: true });
});

describe('options', () => {
  it('come back as chosen', () => {
    saveOptions({ format: 'json', separator: '\t', bom: false });

    expect(loadOptions()).toEqual({ format: 'json', separator: '\t', bom: false });
  });

  it('fall back to the defaults when unusable', () => {
    stored.set('export-options', '{"format":"xml","separator":"|"}');

    expect(loadOptions()).toEqual({ format: 'csv', separator: ';', bom: true });
    stored.set('export-options', 'not json');
    expect(loadOptions().format).toBe('csv');
  });
});
