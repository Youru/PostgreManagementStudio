import type { Catalog, CatalogRelation } from './catalog';
import { aliasFor, conditionProposals, joinProposals } from './joins';
import { tokenize, type Token } from './lexer';
import {
  isQuery,
  isSymbol,
  nameOf,
  nest,
  outputColumns,
  readCtes,
  readSources,
  splitSelects,
  wordOf,
  type Ctes,
  type Group,
  type Node,
  type Source,
  type SourceColumn,
  type SourcesReading,
} from './syntax';
import { CLAUSE_KEYWORDS, EXPRESSION_KEYWORDS, FUNCTIONS, quoteName, STATEMENT_KEYWORDS, TYPES } from './vocabulary';

export type SuggestionKind =
  | 'column'
  | 'source'
  | 'table'
  | 'view'
  | 'schema'
  | 'join'
  | 'function'
  | 'type'
  | 'keyword';

export interface Suggestion {
  kind: SuggestionKind;
  label: string;
  detail?: string;
  /** Plain text; the editor adds the parentheses of functions. */
  insertText: string;
  /** What the typed text is compared to. */
  filterText: string;
  /** Lower comes first. */
  rank: number;
}

export interface Completion {
  /** Text replaced by the chosen suggestion. */
  start: number;
  end: number;
  /** True where the list is worth opening before anything is typed. */
  eager: boolean;
  suggestions: Suggestion[];
}

/** One level of parentheses around the cursor. */
interface Frame {
  nodes: Node[];
  /** The SELECT holding the cursor, among those combined by UNION. */
  part: Node[];
  /** Nodes of `part` before the text being typed. */
  before: Node[];
}

interface Scope {
  ctes: Ctes;
  /** Sources visible from the cursor, the closest query first. */
  levels: Source[][];
}

interface Found {
  eager: boolean;
  suggestions: Suggestion[];
}

const eager = (suggestions: Suggestion[]): Found => ({ eager: true, suggestions });
const lazy = (suggestions: Suggestion[]): Found => ({ eager: false, suggestions });

/** Suggests what can be written at `offset`, or null when nothing should be. */
export function complete(sql: string, offset: number, catalog: Catalog): Completion | null {
  const tokens = tokenize(sql);
  const touched = tokens.find((token) => token.start < offset && offset <= token.end && holds(token, offset));
  if (touched && touched.kind !== 'word' && touched.kind !== 'quoted' && touched.kind !== 'symbol') return null;
  const typed = touched?.kind === 'symbol' ? undefined : touched;
  const start = typed?.start ?? offset;
  const frames = framesAt(nest(statementAt(tokens, start)), start);
  const frame = frames.at(-1)!;

  const owner = ownerBefore(frame.before);
  if (owner.length > 0) frame.before = frame.before.slice(0, -2 * owner.length);

  const found = suggest(frames, owner, typed, catalog);
  if (!found) return null;
  const suggestions = typed?.kind === 'quoted' ? found.suggestions.flatMap(asQuoted) : found.suggestions;
  return { start, end: typed?.end ?? offset, eager: found.eager, suggestions };
}

/** Whether typing at `offset` continues the token. */
function holds(token: Token, offset: number): boolean {
  if (offset < token.end || !token.closed) return true;
  if (token.kind === 'comment') return token.text.startsWith('--');
  return token.kind === 'word' || token.kind === 'quoted' || token.kind === 'number';
}

function statementAt(tokens: Token[], at: number): Token[] {
  const ends = tokens.filter((token) => token.kind === 'symbol' && token.text === ';');
  const from = ends.findLast((token) => token.end <= at)?.end ?? 0;
  const to = ends.find((token) => token.start >= at)?.start ?? Infinity;
  return tokens.filter((token) => token.kind !== 'comment' && token.start >= from && token.end <= to);
}

function framesAt(root: Node[], at: number): Frame[] {
  const frames: Frame[] = [];
  let nodes: Node[] | undefined = root;
  while (nodes) {
    const parts = splitSelects(nodes);
    const part: Node[] = parts.findLast((nodes) => nodes[0] && nodes[0].start < at) ?? parts[0]!;
    const around: Group | undefined = nodes.find((node): node is Group => node.kind === 'group' && node.start < at && at < node.end);
    frames.push({ nodes, part, before: part.filter((node) => node.start < at && node !== around) });
    nodes = around?.nodes;
  }
  return frames;
}

/** Names before the dot: `[schema]`, `[alias]` or `[schema, table]`. */
function ownerBefore(before: Node[]): string[] {
  const path: string[] = [];
  for (let at = before.length - 1; isSymbol(before[at], '.'); at -= 2) {
    const name = nameOf(before[at - 1]);
    if (name === null) break;
    path.unshift(name);
  }
  return path;
}

function suggest(frames: Frame[], owner: string[], typed: Token | undefined, catalog: Catalog): Found | null {
  const frame = frames.at(-1)!;
  const { before } = frame;
  const parent = frames.at(-2);
  const scope = readScope(frames, catalog);
  const previous = before.at(-1);
  const word = wordOf(previous);
  const outer = parent && readSources(parent.before, catalog, scope.ctes);
  const outerWord = wordOf(parent?.before.at(-1));
  const inFromGroup = outer?.next === 'relation' && !isQuery(frame.nodes);
  // Elsewhere in parentheses FROM names no table, as in extract(year FROM date).
  const readable = !parent || isQuery(frame.nodes) || inFromGroup;
  const reading = readSources(readable ? before : [], catalog, scope.ctes, inFromGroup);

  if (reading.next === 'relation' || namesRelation(before)) {
    if (owner[0] !== undefined) return eager(relationsOf(owner[0], catalog));
    return eager([...joins(frame, reading, typed, catalog), ...relations(scope.ctes, catalog)]);
  }
  if (owner.length > 0) return eager(ownedBy(owner, scope, catalog));

  const startsQuery = before.length === 0 && (!parent || ['as', 'materialized'].includes(outerWord));
  if (startsQuery || startsStatement(before)) return lazy(keywords(STATEMENT_KEYWORDS));
  if (isSymbol(previous, '::') || (word === 'as' && outerWord === 'cast')) return lazy(types());
  // A new name is being chosen.
  if (word === 'as') return null;

  if (outer && !isQuery(frame.nodes) && (!previous || isSymbol(previous, ','))) {
    const listed = listedColumns(outer, outerWord);
    if (listed) return eager(listed);
  }
  if (reading.next === 'after-relation') {
    return lazy([...aliases(reading.sources, typed), ...keywords(CLAUSE_KEYWORDS)]);
  }
  if (lastClause(before) === 'set' && (word === 'set' || isSymbol(previous, ','))) {
    return eager(plainColumns(reading.sources[0]));
  }

  const expression = [
    ...columns(scope),
    ...outputAliases(frame, scope, catalog),
    ...FUNCTIONS.map((name) => suggestion('function', name, 5)),
    ...keywords([...EXPRESSION_KEYWORDS, ...CLAUSE_KEYWORDS]),
  ];
  if (word !== 'on' || !reading.inFrom) return lazy(expression);
  const conditions = conditionProposals(reading.sources, catalog).map((text) => suggestion('join', text, 0));
  return eager([...conditions, ...expression]);
}

/** Columns for the lists of bare names: INSERT INTO t (...), ON CONFLICT (...) and USING (...). */
function listedColumns(outer: SourcesReading, outerWord: string): Suggestion[] | null {
  const last = outer.sources.at(-1);
  if (outer.next === 'after-relation' && last?.insertTarget) return plainColumns(last);
  if (outerWord === 'conflict') return plainColumns(outer.sources.find((source) => source.insertTarget));
  if (outerWord === 'using' && outer.inFrom) return sharedColumns(outer.sources);
  return null;
}

function readScope(frames: Frame[], catalog: Catalog): Scope {
  let ctes: Ctes = new Map();
  let levels: Source[][] = [];
  frames.forEach((frame, depth) => {
    if (depth > 0 && !isQuery(frame.nodes)) return;
    const parent = frames[depth - 1];
    if (parent && isIsolated(parent.before, catalog, ctes)) levels = [];
    ctes = readCtes(frame.nodes, catalog, ctes);
    levels = [readableSources(frame, catalog, ctes), ...levels];
  });
  return { ctes, levels };
}

/** CTEs and subqueries of FROM do not see the tables around them, unless LATERAL. */
function isIsolated(before: Node[], catalog: Catalog, ctes: Ctes): boolean {
  const word = wordOf(before.at(-1));
  if (['as', 'materialized'].includes(word)) return true;
  return word !== 'lateral' && readSources(before, catalog, ctes).next === 'relation';
}

/** An INSERT reads its own table only from ON CONFLICT or RETURNING on. */
function readableSources({ part, before }: Frame, catalog: Catalog, ctes: Ctes): Source[] {
  const { sources } = readSources(part, catalog, ctes);
  const target = sources.find((source) => source.insertTarget);
  if (!target) return sources;
  const has = (word: string) => before.some((node) => wordOf(node) === word);
  if (has('returning')) return [target];
  if (has('conflict')) return [target, { ...target, name: 'excluded' }];
  return sources.filter((source) => source !== target);
}

/** Statements naming a table without FROM, such as ALTER TABLE or REFERENCES. */
function namesRelation(before: Node[]): boolean {
  const word = wordOf(before.at(-1));
  const first = wordOf(before[0]);
  if (word === 'references' || word === 'truncate') return true;
  if (first === 'create') return word === 'on';
  return ['drop', 'alter', 'truncate'].includes(first) && ['table', 'view', 'exists', 'only'].includes(word);
}

const COMBINES = ['union', 'intersect', 'except'];

function startsStatement(before: Node[]): boolean {
  const word = wordOf(before.at(-1));
  if ([...COMBINES, 'explain', 'analyze'].includes(word)) return true;
  if (word === 'all') return COMBINES.includes(wordOf(before.at(-2)));
  return word === 'as' && wordOf(before[0]) === 'create';
}

const CLAUSES = ['select', 'from', 'where', 'group', 'having', 'order', 'limit', 'set', 'values', 'returning', 'on'];
const lastClause = (before: Node[]) => wordOf(before.findLast((node) => CLAUSES.includes(wordOf(node))));

function suggestion(kind: SuggestionKind, text: string, rank: number, detail?: string): Suggestion {
  return { kind, label: text, detail, insertText: text, filterText: text, rank };
}

/** A suggestion for a name, quoted when PostgreSQL needs it. */
const named = (kind: SuggestionKind, name: string, rank: number, detail?: string): Suggestion => ({
  ...suggestion(kind, name, rank, detail),
  insertText: quoteName(name),
});

const keywords = (list: string[]) => list.map((text) => suggestion('keyword', text, 6));
const types = () => TYPES.map((text) => suggestion('type', text, 0));

const relationKind = ({ relation }: CatalogRelation) =>
  relation.kind === 'view' || relation.kind === 'materialized-view' ? 'view' : 'table';

const relationsOf = (schema: string, catalog: Catalog) =>
  catalog.relations
    .filter((entry) => entry.schema === schema)
    .map((entry) => named(relationKind(entry), entry.relation.name, 0, schema));

function relations(ctes: Ctes, catalog: Catalog): Suggestion[] {
  return [
    ...[...ctes.keys()].map((name) => named('source', name, 1, 'WITH')),
    ...catalog.relations.map((entry) => ({
      ...named(relationKind(entry), entry.relation.name, catalog.inSearchPath(entry) ? 2 : 4, entry.schema),
      insertText: catalog.reference(entry),
    })),
    ...catalog.schemaNames.map((name) => named('schema', name, 3, 'schéma')),
  ];
}

function joins({ part, before }: Frame, reading: SourcesReading, typed: Token | undefined, catalog: Catalog) {
  if (wordOf(before.at(-1)) !== 'join' || ['cross', 'natural'].includes(wordOf(before.at(-2)))) return [];
  const next = part.find((node) => !before.includes(node) && node !== typed);
  // The condition is already there.
  if (['on', 'using'].includes(wordOf(next))) return [];
  return joinProposals(reading.sources, catalog).map(({ to, text }) => ({
    ...suggestion('join', text, 0, to.schema),
    filterText: to.relation.name,
  }));
}

function ownedBy(owner: string[], scope: Scope, catalog: Catalog): Suggestion[] {
  const name = owner.length === 1 ? owner[0]! : null;
  if (name !== null) {
    const source = scope.levels.flat().find((source) => source.name === name);
    if (source) return plainColumns(source);
    if (catalog.schemaNames.includes(name)) return relationsOf(name, catalog);
  }
  // Not in FROM yet: the table itself tells its columns.
  return (catalog.resolve(owner)?.relation.columns ?? []).map(plainColumn);
}

const plainColumn = (column: SourceColumn) => named('column', column.name, 1, column.dataType);
const plainColumns = (source: Source | undefined) => (source?.columns ?? []).map(plainColumn);

/** Columns of the last table that a previous one also has. */
function sharedColumns(sources: Source[]): Suggestion[] {
  const previous = new Set(sources.slice(0, -1).flatMap((source) => source.columns.map((column) => column.name)));
  return (sources.at(-1)?.columns ?? []).filter((column) => previous.has(column.name)).map(plainColumn);
}

/** Every readable column, qualified when its name alone would be ambiguous, and the sources themselves. */
function columns({ levels }: Scope): Suggestion[] {
  const uses = new Map<string, number>();
  for (const source of levels.flat()) {
    for (const { name } of source.columns) uses.set(name, (uses.get(name) ?? 0) + 1);
  }
  return levels.flatMap((sources, depth) =>
    sources.flatMap((source) => {
      const own = source.columns.map((column): Suggestion => {
        const detail = [source.name, column.dataType].filter(Boolean).join(' · ');
        const item = named('column', column.name, depth === 0 ? 1 : 3, detail);
        if (uses.get(column.name) === 1 || !source.name) return item;
        const qualified = `${quoteName(source.name)}.${item.insertText}`;
        return { ...item, label: qualified, insertText: qualified };
      });
      if (!source.name) return own;
      return [...own, named('source', source.name, depth === 0 ? 2 : 4, source.entry?.relation.name)];
    }),
  );
}

/** GROUP BY and ORDER BY also accept the names given in SELECT. */
function outputAliases({ before, part }: Frame, scope: Scope, catalog: Catalog): Suggestion[] {
  if (!['group', 'order'].includes(lastClause(before))) return [];
  const known = new Set(scope.levels[0]?.flatMap((source) => source.columns.map((column) => column.name)));
  return outputColumns(part, catalog, scope.ctes)
    .filter((column) => !known.has(column.name))
    .map((column) => named('column', column.name, 1, 'SELECT'));
}

/** Proposes an alias, so that Enter after `FROM orders o` does not pick a keyword instead. */
function aliases(sources: Source[], typed: Token | undefined): Suggestion[] {
  const last = sources.at(-1);
  if (!last || last.hasAlias || last.insertTarget) return [];
  const taken = new Set(sources.map((source) => source.name));
  const letter = typed?.text.length === 1 ? typed.text : null;
  return [suggestion('source', letter ?? aliasFor(last.name, taken), 0, 'alias')];
}

/** Once a quote is typed, only names make sense, and all of them keep their quotes. */
function asQuoted(item: Suggestion): Suggestion[] {
  if (!['column', 'source', 'table', 'view', 'schema'].includes(item.kind)) return [];
  const text = `"${item.filterText.replaceAll('"', '""')}"`;
  return [{ ...item, insertText: text, filterText: text }];
}
