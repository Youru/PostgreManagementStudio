import { expect, it } from 'vitest';
import type { Column } from '@/shared/api/bindings';
import { fileName, formatFor, mappings, matchColumns } from './importOptions';

const column = (name: string): Column => ({ name, dataType: 'text', nullable: true, primaryKey: false });

it('matches columns by name, exactly first, then whatever the case', () => {
  const table = [column('id'), column('Label'), column('label'), column('price')];

  const matches = matchColumns(['ID', 'label', ' PRICE ', 'other', 'Id'], table);

  expect(matches).toEqual([
    { source: 'ID', target: 'id' },
    { source: 'label', target: 'label' },
    { source: ' PRICE ', target: 'price' },
    { source: 'other', target: null },
    { source: 'Id', target: null },
  ]);
  expect(mappings(matches).map((m) => m.target)).toEqual(['id', 'label', 'price']);
});

it('guesses the format and the name from the path', () => {
  expect(formatFor('C:\\data\\Ventes.JSON')).toBe('json');
  expect(formatFor('/home/me/ventes.txt')).toBe('csv');
  expect(fileName('C:\\data\\ventes.csv')).toBe('ventes.csv');
  expect(fileName('/home/me/ventes.csv')).toBe('ventes.csv');
});
