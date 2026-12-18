import { describe, expect, it } from 'vitest';
import { addTab, closeTab, initialState, openSql, parseState, reopenTab, shiftActive, updateTab, type TabsState, openTable } from './tabs';

const tab = (id: string, sql = `select '${id}'`) => ({ id, title: id, sql });
const state = (activeId: string): TabsState => ({ tabs: [tab('a'), tab('b'), tab('c')], activeId, closed: [] });
const ids = (s: TabsState) => s.tabs.map((t) => t.id);

describe('tabs', () => {
  it('numbers new tabs after the existing ones and activates them', () => {
    const renamed = updateTab(initialState(), initialState().activeId, {});
    const result = addTab(addTab(renamed));

    expect(result.tabs.map((t) => t.title)).toEqual(['Requête 1', 'Requête 2', 'Requête 3']);
    expect(result.activeId).toBe(result.tabs[2]?.id);
  });

  it.each([
    ['b', 'b', 'c'],
    ['c', 'c', 'b'],
    ['a', 'c', 'c'],
  ])('closing %s while %s is active activates %s', (closed, active, expected) => {
    expect(closeTab(state(active), closed).activeId).toBe(expected);
  });

  it('opens a text without replacing another one', () => {
    const first = openSql(initialState(), 'select 1');
    const second = openSql(first, 'select 2');

    expect(first.tabs.map((t) => t.sql)).toEqual(['select 1']);
    expect(second.tabs.map((t) => t.sql)).toEqual(['select 1', 'select 2']);
    expect(second.activeId).toBe(second.tabs[1]?.id);
  });

  it('opens a text on another database in a new tab', () => {
    const state = openSql(initialState(), 'select 1', 'sales', (tab) => (tab.database ?? 'app') === 'sales');

    expect(state.tabs.map((t) => [t.sql, t.database])).toEqual([['', undefined], ['select 1', 'sales']]);
    expect(parseState(JSON.stringify(state))?.tabs[1]?.database).toBe('sales');
  });

  it('opens a table once per database, and brings it back when closed', () => {
    const databaseOf = (tab: { database?: string }) => tab.database ?? 'app';
    let state = openTable(initialState(), { schema: 's', relation: 't' }, 'app', databaseOf);
    const id = state.activeId;
    state = openTable({ ...state, activeId: state.tabs[0]!.id }, { schema: 's', relation: 't' }, 'app', databaseOf);
    expect(state.activeId).toBe(id);
    state = openTable(state, { schema: 's', relation: 't' }, 'other', databaseOf);
    expect(state.tabs.map((t) => [t.title, t.table?.relation, t.database])).toEqual([
      ['Requête 1', undefined, undefined],
      ['t', 't', 'app'],
      ['t', 't', 'other'],
    ]);
    state = closeTab(state, id);
    expect(reopenTab(state).tabs.at(-1)?.table).toEqual({ schema: 's', relation: 't' });
    expect(parseState(JSON.stringify(state))?.closed[0]?.table?.relation).toBe('t');
    expect(parseState(JSON.stringify({ ...state, tabs: [{ id: 'x', title: 't', sql: '', table: 3 }] }))).toBeNull();
  });

  it('closing the last tab leaves an empty one', () => {
    const single: TabsState = { tabs: [tab('a')], activeId: 'a', closed: [] };

    const result = closeTab(single, 'a');

    expect(result.tabs).toMatchObject([{ title: 'Requête 1', sql: '' }]);
    expect(result.activeId).toBe(result.tabs[0]?.id);
  });

  it('brings closed tabs back, the last one first', () => {
    const result = reopenTab(closeTab(closeTab(state('a'), 'a'), 'b'));

    expect(ids(result)).toEqual(['c', 'b']);
    expect(result.activeId).toBe('b');
    expect(ids(reopenTab(reopenTab(result)))).toEqual(['c', 'b', 'a']);
  });

  it('forgets closed tabs that were empty', () => {
    const result = closeTab(updateTab(state('a'), 'a', { sql: ' ' }), 'a');

    expect(result.closed).toEqual([]);
  });

  it('goes round when shifting', () => {
    expect(shiftActive(state('c'), 1).activeId).toBe('a');
    expect(shiftActive(state('a'), -1).activeId).toBe('c');
  });
});

describe('parseState', () => {
  it('reads back what was stored', () => {
    expect(parseState(JSON.stringify(state('b')))).toEqual(state('b'));
  });

  it('repairs an unknown active tab and drops invalid ones', () => {
    const stored = { tabs: [{ id: 1 }, tab('a')], activeId: 'gone', closed: 'x' };

    expect(parseState(JSON.stringify(stored))).toEqual({ tabs: [tab('a')], activeId: 'a', closed: [] });
  });

  it.each([null, '', '{', 'null', '{"tabs":[]}'])('gives up on %j', (json) => {
    expect(parseState(json)).toBeNull();
  });
});
