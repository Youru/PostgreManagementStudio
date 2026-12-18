export interface QueryTab {
  /** Also identifies the PostgreSQL session of the tab. */
  id: string;
  title: string;
  sql: string;
  /** Where its queries run; the database of the connection when missing. */
  database?: string;
  /** Set for a tab showing the rows of a table rather than an editor. */
  table?: TableTarget;
}

export interface TableTarget {
  schema: string;
  relation: string;
}

/** Always holds at least one tab, and `activeId` is the id of one of them. */
export interface TabsState {
  tabs: QueryTab[];
  activeId: string;
  /** Recently closed, the last one at the end. */
  closed: QueryTab[];
}

const MAX_CLOSED = 10;

function newTab(tabs: QueryTab[], sql = '', database?: string): QueryTab {
  const numbers = tabs.map((tab) => Number(/^Requête (\d+)$/.exec(tab.title)?.[1] ?? 0));
  const tab = { id: crypto.randomUUID(), title: `Requête ${Math.max(0, ...numbers) + 1}`, sql };
  return database ? { ...tab, database } : tab;
}

export function initialState(sql = ''): TabsState {
  const tab = newTab([], sql);
  return { tabs: [tab], activeId: tab.id, closed: [] };
}

export function addTab(state: TabsState, sql = '', database?: string): TabsState {
  const tab = newTab(state.tabs, sql, database);
  return { ...state, tabs: [...state.tabs, tab], activeId: tab.id };
}

/**
 * Shows a text in a new tab, or in the active one when it is empty and on the same database.
 * `same` tells whether a tab runs on the given database.
 */
export function openSql(state: TabsState, sql: string, database?: string, same = (tab: QueryTab) => tab.database === database): TabsState {
  const active = state.tabs.find((tab) => tab.id === state.activeId);
  if (active && !active.sql.trim() && same(active)) return updateTab(state, state.activeId, { sql });
  return addTab(state, sql, database);
}

/** Shows the rows of a table, in the tab already showing them if any. */
export function openTable(state: TabsState, table: TableTarget, database: string, databaseOf: (tab: QueryTab) => string): TabsState {
  const same = state.tabs.find(
    (tab) => tab.table?.schema === table.schema && tab.table.relation === table.relation && databaseOf(tab) === database,
  );
  if (same) return { ...state, activeId: same.id };
  const tab: QueryTab = { id: crypto.randomUUID(), title: table.relation, sql: '', database, table: { ...table } };
  return { ...state, tabs: [...state.tabs, tab], activeId: tab.id };
}

/** Activates the neighbour of the closed tab; closing the last one leaves an empty tab. */
export function closeTab(state: TabsState, id: string): TabsState {
  const index = state.tabs.findIndex((tab) => tab.id === id);
  const tab = state.tabs[index];
  if (!tab) return state;
  // Nothing to bring back from an empty tab.
  const closed = tab.sql.trim() || tab.table ? [...state.closed, tab].slice(-MAX_CLOSED) : state.closed;
  const tabs = state.tabs.filter((other) => other !== tab);
  const neighbour = tabs[index] ?? tabs.at(-1);
  if (!neighbour) return { ...initialState(), closed };
  return { tabs, closed, activeId: state.activeId === id ? neighbour.id : state.activeId };
}

export function reopenTab(state: TabsState): TabsState {
  const tab = state.closed.at(-1);
  if (!tab) return state;
  return { tabs: [...state.tabs, tab], closed: state.closed.slice(0, -1), activeId: tab.id };
}

/** Moves to the next or previous tab, going round at the ends. */
export function shiftActive(state: TabsState, step: 1 | -1): TabsState {
  const index = state.tabs.findIndex((tab) => tab.id === state.activeId);
  const count = state.tabs.length;
  return { ...state, activeId: state.tabs[(index + step + count) % count]!.id };
}

export function updateTab(state: TabsState, id: string, change: Partial<Omit<QueryTab, 'id'>>): TabsState {
  return { ...state, tabs: state.tabs.map((tab) => (tab.id === id ? { ...tab, ...change } : tab)) };
}

const isTab = (value: unknown): value is QueryTab =>
  typeof value === 'object' &&
  value !== null &&
  ['id', 'title', 'sql'].every((key) => typeof (value as Record<string, unknown>)[key] === 'string') &&
  ['string', 'undefined'].includes(typeof (value as Record<string, unknown>).database) &&
  isTarget((value as Record<string, unknown>).table);

const isTarget = (value: unknown) =>
  value === undefined ||
  (typeof value === 'object' &&
    value !== null &&
    ['schema', 'relation'].every((key) => typeof (value as Record<string, unknown>)[key] === 'string'));

/** Reads what was stored; null when there is nothing usable. */
export function parseState(json: string | null): TabsState | null {
  if (!json) return null;
  try {
    const stored = JSON.parse(json) as Partial<Record<keyof TabsState, unknown>> | null;
    const tabs = Array.isArray(stored?.tabs) ? stored.tabs.filter(isTab) : [];
    const closed = Array.isArray(stored?.closed) ? stored.closed.filter(isTab) : [];
    const active = tabs.find((tab) => tab.id === stored?.activeId) ?? tabs[0];
    return active ? { tabs, closed, activeId: active.id } : null;
  } catch {
    return null;
  }
}
