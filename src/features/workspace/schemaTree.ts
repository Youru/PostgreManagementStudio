import type { Column, Relation, Schema } from '@/shared/api/bindings';

interface BaseRow {
  key: string;
  level: number;
  label: string;
  expandable: boolean;
  expanded: boolean;
}

/** One visible line of the tree. */
export type TreeRow = BaseRow &
  (
    | { type: 'schema'; schema: Schema }
    | { type: 'relation'; relation: Relation; schemaName: string }
    | { type: 'column'; column: Column }
  );

// Names may contain any character, so keys are JSON rather than joined text.
export const rowKey = (...path: string[]) => JSON.stringify(path);

/** Lists the visible lines: those whose ancestors are all in `expanded`. */
export function visibleRows(schemas: Schema[], expanded: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  for (const schema of schemas) {
    const key = rowKey(schema.name);
    const open = expanded.has(key);
    const expandable = schema.relations.length > 0;
    rows.push({ type: 'schema', key, level: 1, label: schema.name, expandable, expanded: open, schema });
    if (open) for (const relation of schema.relations) pushRelation(rows, schema.name, relation, expanded);
  }
  return rows;
}

function pushRelation(rows: TreeRow[], schema: string, relation: Relation, expanded: ReadonlySet<string>) {
  const key = rowKey(schema, relation.name);
  const open = expanded.has(key);
  const expandable = relation.columns.length > 0;
  rows.push({ type: 'relation', key, level: 2, label: relation.name, expandable, expanded: open, relation, schemaName: schema });
  if (!open) return;
  for (const column of relation.columns) {
    rows.push({
      type: 'column',
      key: rowKey(schema, relation.name, column.name),
      level: 3,
      label: column.name,
      expandable: false,
      expanded: false,
      column,
    });
  }
}

/** Keeps the relations matching `name` or `schema.name`, and the schemas containing them. */
export function filterSchemas(schemas: Schema[], filter: string): Schema[] {
  const text = filter.trim().toLowerCase();
  if (!text) return schemas;
  return schemas.flatMap((schema) => {
    const relations = schema.relations.filter((relation) => {
      const target = text.includes('.') ? `${schema.name}.${relation.name}` : relation.name;
      return target.toLowerCase().includes(text);
    });
    return relations.length > 0 ? [{ ...schema, relations }] : [];
  });
}

/** Schemas opened after connecting: `public`, or the only one there is. */
export function initiallyExpanded(schemas: Schema[]): Set<string> {
  const first = schemas.length === 1 ? schemas[0] : schemas.find((s) => s.name === 'public');
  return new Set(first ? [rowKey(first.name)] : []);
}

export type TreeMove = { focus: number } | { toggle: number } | null;

/** What a key press does, following the ARIA tree view pattern. */
export function moveForKey(key: string, rows: TreeRow[], index: number): TreeMove {
  const row = rows[index];
  if (!row) return rows.length > 0 ? { focus: 0 } : null;
  switch (key) {
    case 'ArrowDown':
      return { focus: Math.min(index + 1, rows.length - 1) };
    case 'ArrowUp':
      return { focus: Math.max(index - 1, 0) };
    case 'Home':
      return { focus: 0 };
    case 'End':
      return { focus: rows.length - 1 };
    case 'ArrowRight':
      if (!row.expandable) return null;
      return row.expanded ? { focus: index + 1 } : { toggle: index };
    case 'ArrowLeft': {
      if (row.expandable && row.expanded) return { toggle: index };
      const parent = rows.findLastIndex((r, i) => i < index && r.level < row.level);
      return parent >= 0 ? { focus: parent } : null;
    }
    case 'Enter':
    case ' ':
      return row.expandable ? { toggle: index } : null;
    default:
      return null;
  }
}
