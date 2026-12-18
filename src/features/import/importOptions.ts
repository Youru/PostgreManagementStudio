import type { Column, ColumnMapping, Relation, RelationKind } from '@/shared/api/bindings';

/** Rows of a file into a table, or a SQL script. */
export type ImportRequest =
  | { kind: 'rows'; database: string; schema: string; relation: Relation }
  | { kind: 'script'; database: string };

export const SEPARATORS = [
  { value: ';', label: 'Point-virgule ( ; )' },
  { value: ',', label: 'Virgule ( , )' },
  { value: '\t', label: 'Tabulation' },
];

const IMPORTABLE: RelationKind[] = ['table', 'partitioned-table', 'foreign-table'];
export const canImport = (relation: Relation) => IMPORTABLE.includes(relation.kind);

export const formatFor = (path: string): 'csv' | 'json' => (/\.json$/i.test(path) ? 'json' : 'csv');

export const fileName = (path: string) => path.split(/[\\/]/).at(-1) ?? path;

const normalize = (name: string) => name.trim().toLowerCase();

/** Each column of the file, with the column of the table of the same name, if any. */
export function matchColumns(fileColumns: string[], tableColumns: Column[]): { source: string; target: string | null }[] {
  const used = new Set<string>();
  return fileColumns.map((source) => {
    const exact = tableColumns.find((c) => c.name === source);
    const target = exact ?? tableColumns.find((c) => normalize(c.name) === normalize(source));
    if (!target || used.has(target.name)) return { source, target: null };
    used.add(target.name);
    return { source, target: target.name };
  });
}

export const mappings = (matches: { source: string; target: string | null }[]): ColumnMapping[] =>
  matches.flatMap(({ source, target }) => (target ? [{ source, target }] : []));
