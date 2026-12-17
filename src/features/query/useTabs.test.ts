import { beforeEach, describe, expect, it, vi } from 'vitest';
import { nextTick } from 'vue';
import { addTab } from './tabs';
import { forgetTabs, useTabs } from './useTabs';

const stored = new Map<string, string>();

beforeEach(() => {
  stored.clear();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => void stored.set(key, value),
    removeItem: (key: string) => void stored.delete(key),
  });
});

describe('useTabs', () => {
  it('finds the tabs of each connection again', async () => {
    const state = useTabs('a');
    state.value = addTab(state.value);
    await nextTick();

    expect(useTabs('a').value).toEqual(state.value);
    expect(useTabs('b').value.tabs).toHaveLength(1);
  });

  it('takes over the text written before tabs existed', async () => {
    stored.set('sql-draft:a', 'select 1');

    const state = useTabs('a');
    expect(state.value.tabs).toMatchObject([{ title: 'Requête 1', sql: 'select 1' }]);

    state.value = addTab(state.value);
    await nextTick();
    expect([...stored.keys()]).toEqual(['sql-tabs:a']);
  });

  it('leaves nothing behind once forgotten', () => {
    stored.set('sql-draft:a', 'x').set('sql-tabs:a', 'y');

    forgetTabs('a');

    expect(stored.size).toBe(0);
  });
});
