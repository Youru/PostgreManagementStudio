import type { Catalog, CatalogRelation } from './catalog';
import type { Token } from './lexer';
import { NOT_AN_ALIAS, RESERVED } from './vocabulary';

export interface Group {
  kind: 'group';
  nodes: Node[];
  start: number;
  end: number;
  closed: boolean;
}
export type Node = Token | Group;

export interface SourceColumn {
  name: string;
  dataType?: string;
}

/** Something columns can be read from: a table, a CTE, a subquery or a function. */
export interface Source {
  /** How the rest of the query refers to it: its alias, or else its own name. */
  name: string;
  hasAlias: boolean;
  entry?: CatalogRelation;
  columns: SourceColumn[];
  /** True for the table of an INSERT, whose columns are not readable by its SELECT. */
  insertTarget: boolean;
}

export type Ctes = ReadonlyMap<string, SourceColumn[]>;

/** Nests the tokens by parentheses; comments must have been removed. */
export function nest(tokens: Token[]): Node[] {
  const root: Node[] = [];
  const open: Group[] = [];
  for (const token of tokens) {
    const nodes = open.at(-1)?.nodes ?? root;
    if (token.text === '(') {
      const group: Group = { kind: 'group', nodes: [], start: token.start, end: Infinity, closed: false };
      nodes.push(group);
      open.push(group);
    } else if (token.text === ')') {
      const group = open.pop();
      if (group) Object.assign(group, { end: token.end, closed: true });
    } else {
      nodes.push(token);
    }
  }
  return root;
}

/** The lower-cased word, or an empty string for anything else. */
export const wordOf = (node: Node | undefined) => (node?.kind === 'word' ? node.text.toLowerCase() : '');
export const isSymbol = (node: Node | undefined, text: string) => node?.kind === 'symbol' && node.text === text;

/** The name an identifier stands for, or null when the node is not one. */
export function nameOf(node: Node | undefined): string | null {
  if (node?.kind === 'word') return node.text.toLowerCase();
  if (node?.kind !== 'quoted') return null;
  return node.text.slice(1, node.closed ? -1 : undefined).replaceAll('""', '"');
}

const QUERY_START = new Set(['select', 'with', 'insert', 'update', 'delete', 'merge', 'values']);
export const isQuery = (nodes: Node[]) => QUERY_START.has(wordOf(nodes[0]));

/**
 * Splits where another SELECT starts: after UNION and the like, or after a missing semicolon.
 * Each part has its own sources.
 */
export function splitSelects(nodes: Node[]): Node[][] {
  const parts: Node[][] = [[]];
  let selected = false;
  for (const node of nodes) {
    const word = wordOf(node);
    const combines = ['union', 'intersect', 'except'].includes(word);
    if (combines || (word === 'select' && selected)) {
      parts.push([]);
      selected = false;
    }
    if (word === 'select') selected = true;
    parts.at(-1)!.push(node);
  }
  return parts;
}

/** Reads `WITH name AS (...)`, adding to the CTEs already visible. */
export function readCtes(nodes: Node[], catalog: Catalog, outer: Ctes): Ctes {
  if (wordOf(nodes[0]) !== 'with') return outer;
  const ctes = new Map(outer);
  let at = wordOf(nodes[1]) === 'recursive' ? 2 : 1;
  for (;;) {
    const name = nameOf(nodes[at++]);
    if (name === null) return ctes;
    const list = nodes[at];
    const listed = list?.kind === 'group' ? columnList(list) : null;
    if (listed) at++;
    while (['as', 'not', 'materialized'].includes(wordOf(nodes[at]))) at++;
    const body = nodes[at++];
    if (body?.kind !== 'group') return ctes;
    ctes.set(name, listed ?? outputColumns(body.nodes, catalog, ctes));
    if (!isSymbol(nodes[at++], ',')) return ctes;
  }
}

const columnList = (group: Group): SourceColumn[] =>
  splitByComma(group.nodes).flatMap((item) => {
    const name = nameOf(item[0]);
    return name === null ? [] : [{ name }];
  });

function splitByComma(nodes: Node[]): Node[][] {
  const items: Node[][] = [[]];
  for (const node of nodes) {
    if (isSymbol(node, ',')) items.push([]);
    else items.at(-1)!.push(node);
  }
  return items;
}

const AFTER_OUTPUT = new Set(['from', 'into', 'where', 'group', 'having', 'window', 'order', 'limit', 'offset', 'fetch', 'for']);

/** Columns produced by a query; those without a predictable name are left out. */
export function outputColumns(nodes: Node[], catalog: Catalog, outer: Ctes): SourceColumn[] {
  const ctes = readCtes(nodes, catalog, outer);
  const query = splitSelects(nodes)[0]!;
  const { sources } = readSources(query, catalog, ctes);
  // INSERT ... SELECT ... RETURNING outputs the latter.
  let start = query.findIndex((node) => wordOf(node) === 'returning');
  if (start < 0) start = query.findIndex((node) => wordOf(node) === 'select');
  if (start < 0) return [];
  const length = query.slice(start + 1).findIndex((node) => AFTER_OUTPUT.has(wordOf(node)));
  let output = query.slice(start + 1, length < 0 ? undefined : start + 1 + length);
  if (wordOf(output[0]) === 'all') output = output.slice(1);
  if (wordOf(output[0]) === 'distinct') output = output.slice(wordOf(output[1]) === 'on' ? 3 : 1);
  return splitByComma(output).flatMap((item) => outputOf(item, sources));
}

function outputOf(item: Node[], sources: Source[]): SourceColumn[] {
  if (isSymbol(item.at(-1), '*')) {
    if (item.length === 1) return sources.flatMap((source) => source.columns);
    const owner = isSymbol(item.at(-2), '.') ? nameOf(item.at(-3)) : null;
    return sources.find((source) => source.name === owner)?.columns ?? [];
  }
  if (wordOf(item.at(-2)) === 'as') return named(nameOf(item.at(-1)));
  // A cast keeps the name of what it converts.
  const cast = item.findIndex((node) => isSymbol(node, '::'));
  const value = cast > 0 ? item.slice(0, cast) : item;
  const last = value.at(-1);
  if (last?.kind === 'group') return value.length === 2 ? named(nameOf(value[0])) : [];
  if (last?.kind === 'word' && RESERVED.has(wordOf(last))) return [];
  const name = nameOf(last);
  const owner = isSymbol(value.at(-2), '.') ? nameOf(value.at(-3)) : null;
  const origin = value.length === 1 || owner !== null ? findColumn(sources, owner, name) : undefined;
  return origin ? [origin] : named(name);
}

const named = (name: string | null): SourceColumn[] => (name === null ? [] : [{ name }]);

const findColumn = (sources: Source[], owner: string | null, name: string | null) =>
  sources
    .filter((source) => owner === null || source.name === owner)
    .flatMap((source) => source.columns)
    .find((column) => column.name === name);

const ENDS_FROM = new Set(['where', 'group', 'having', 'order', 'limit', 'offset', 'fetch', 'for', 'window', 'set', 'select', 'returning', 'values', 'when']);

export interface SourcesReading {
  sources: Source[];
  /** What the next word would be: a table name, what follows a table, or neither. */
  next: 'relation' | 'after-relation' | 'other';
  inFrom: boolean;
}

/** Reads the tables of one query level. `fromGroup` is for the inside of `FROM (a JOIN b)`. */
export function readSources(nodes: Node[], catalog: Catalog, ctes: Ctes, fromGroup = false): SourcesReading {
  const sources: Source[] = [];
  let inFrom = fromGroup;
  let expecting = fromGroup;
  let at = 0;
  while (at < nodes.length) {
    if (expecting) {
      const read = readSource(nodes, at, catalog, ctes);
      sources.push(...read.sources);
      at = read.end;
      expecting = read.sources.length === 0 && at >= nodes.length;
      if (at >= nodes.length) return { sources, next: expecting ? 'relation' : 'after-relation', inFrom };
    }
    const word = wordOf(nodes[at]);
    if (startsRelation(nodes, at)) {
      expecting = true;
      if (word !== 'into' && word !== 'update') inFrom = true;
    } else if (ENDS_FROM.has(word)) inFrom = false;
    else if (inFrom && isSymbol(nodes[at], ',')) expecting = true;
    at++;
  }
  return { sources, next: expecting ? 'relation' : 'other', inFrom };
}

function startsRelation(nodes: Node[], at: number): boolean {
  const previous = wordOf(nodes[at - 1]);
  switch (wordOf(nodes[at])) {
    case 'join':
    case 'into':
      return true;
    case 'from':
      // IS [NOT] DISTINCT FROM compares values.
      return !(previous === 'distinct' && ['is', 'not'].includes(wordOf(nodes[at - 2])));
    case 'update':
      // FOR UPDATE, FOR NO KEY UPDATE, DO UPDATE, THEN UPDATE
      return !['for', 'key', 'do', 'then', 'on'].includes(previous);
    case 'using':
      return nodes[at + 1]?.kind !== 'group' && nodes.some((node) => ['delete', 'merge'].includes(wordOf(node)));
    default:
      return false;
  }
}

function readSource(nodes: Node[], start: number, catalog: Catalog, ctes: Ctes): { sources: Source[]; end: number } {
  let at = start;
  while (['only', 'lateral'].includes(wordOf(nodes[at]))) at++;
  const insertTarget = wordOf(nodes[start - 1]) === 'into' && !nodes.some((node) => wordOf(node) === 'merge');
  const first = nodes[at];
  let name = '';
  let entry: CatalogRelation | undefined;
  let columns: SourceColumn[] = [];
  let derived = false;

  if (first?.kind === 'group') {
    at++;
    if (!isQuery(first.nodes)) {
      const { sources } = readSources(first.nodes, catalog, ctes, true);
      return { sources, end: at };
    }
    derived = true;
    columns = outputColumns(first.nodes, catalog, ctes);
  } else {
    const path: string[] = [];
    if (first?.kind === 'word' && NOT_AN_ALIAS.has(wordOf(first))) return { sources: [], end: at };
    for (let part = nameOf(first); part !== null; part = isSymbol(nodes[at], '.') ? nameOf(nodes[++at]) : null) {
      path.push(part);
      at++;
    }
    if (path.length === 0) return { sources: [], end: at };
    name = path.at(-1)!;
    if (nodes[at]?.kind === 'group' && !insertTarget) {
      at++;
      derived = true;
      columns = [{ name }];
    } else {
      const cte = path.length === 1 ? ctes.get(name) : undefined;
      entry = cte ? undefined : catalog.resolve(path);
      columns = cte ?? entry?.relation.columns ?? [];
    }
    if (isSymbol(nodes[at], '*')) at++;
  }

  const explicit = wordOf(nodes[at]) === 'as';
  const aliasNode = nodes[explicit ? at + 1 : at];
  const isAlias = explicit || (!insertTarget && !(aliasNode?.kind === 'word' && NOT_AN_ALIAS.has(wordOf(aliasNode))));
  const alias = isAlias ? nameOf(aliasNode) : null;
  if (alias !== null) at += explicit ? 2 : 1;
  const list = nodes[at];
  if (alias !== null && !insertTarget && list?.kind === 'group') {
    at++;
    columns = columnList(list);
  } else if (alias !== null && derived && first?.kind !== 'group') {
    columns = [{ name: alias }];
  }
  return { sources: [{ name: alias ?? name, hasAlias: alias !== null, entry, columns, insertTarget }], end: at };
}
