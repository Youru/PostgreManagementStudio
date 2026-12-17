import type { Catalog, CatalogRelation } from './catalog';
import type { Source } from './syntax';
import { NOT_AN_ALIAS, quoteName } from './vocabulary';

type ColumnPair = [sourceColumn: string, otherColumn: string];

/** Foreign keys between two relations, in both directions, as pairs of equal columns. */
function links(from: CatalogRelation, catalog: Catalog): { to: CatalogRelation; pairs: ColumnPair[] }[] {
  const outgoing = from.relation.foreignKeys.flatMap((key) => {
    const to = catalog.target(key);
    return to ? [{ to, pairs: key.columns.map((column, i): ColumnPair => [column, key.targetColumns[i]!]) }] : [];
  });
  const incoming = from.referencedBy.map(({ from: to, key }) => ({
    to,
    pairs: key.targetColumns.map((column, i): ColumnPair => [column, key.columns[i]!]),
  }));
  return [...outgoing, ...incoming];
}

const condition = (source: string, other: string, pairs: ColumnPair[]) =>
  pairs
    .map(([a, b]) => `${quoteName(other)}.${quoteName(b)} = ${quoteName(source)}.${quoteName(a)}`)
    .join(' AND ');

/** Initials of the name, as in `order_lines` → `ol`, numbered when already taken. */
export function aliasFor(name: string, taken: ReadonlySet<string>): string {
  const initials = name
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .map((word) => word.charAt(0))
    .join('')
    .replace(/^[^a-z]+/, '');
  const base = initials || 't';
  let alias = base;
  for (let n = 2; taken.has(alias) || NOT_AN_ALIAS.has(alias); n++) alias = `${base}${n}`;
  return alias;
}

export interface JoinProposal {
  to: CatalogRelation;
  text: string;
}

/** What can follow JOIN: each related table with its condition. */
export function joinProposals(sources: Source[], catalog: Catalog): JoinProposal[] {
  const taken = new Set(sources.map((source) => source.name));
  // Follows the habit of the query: aliases only when it already uses some.
  const withAliases = sources.some((source) => source.hasAlias);
  const proposals = new Map<string, JoinProposal>();
  for (const source of sources) {
    if (!source.entry) continue;
    for (const { to, pairs } of links(source.entry, catalog)) {
      const name = to.relation.name;
      const aliased = withAliases || taken.has(name);
      const other = aliased ? aliasFor(name, taken) : name;
      const target = aliased ? `${catalog.reference(to)} ${other}` : catalog.reference(to);
      const text = `${target} ON ${condition(source.name, other, pairs)}`;
      proposals.set(text, { to, text });
    }
  }
  return [...proposals.values()];
}

/** What can follow ON: conditions linking the last table to the previous ones. */
export function conditionProposals(sources: Source[], catalog: Catalog): string[] {
  const last = sources.at(-1);
  if (!last?.entry) return [];
  const conditions = sources.slice(0, -1).flatMap((source) =>
    source.entry
      ? links(source.entry, catalog)
          .filter((link) => link.to === last.entry)
          .map((link) => condition(source.name, last.name, link.pairs))
      : [],
  );
  return [...new Set(conditions)];
}
