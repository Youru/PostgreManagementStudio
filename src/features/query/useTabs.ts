import { shallowRef, watch, type ShallowRef } from 'vue';
import { initialState, parseState, type TabsState } from './tabs';

const storageKey = (connectionId: string) => `sql-tabs:${connectionId}`;
// Holds the single text kept before tabs existed.
const draftKey = (connectionId: string) => `sql-draft:${connectionId}`;

/** Tabs of a connection, kept when disconnecting or closing the application. */
export function useTabs(connectionId: string): ShallowRef<TabsState> {
  const stored = parseState(localStorage.getItem(storageKey(connectionId)));
  const state = shallowRef(stored ?? initialState(localStorage.getItem(draftKey(connectionId)) ?? ''));
  watch(state, (value) => {
    localStorage.setItem(storageKey(connectionId), JSON.stringify(value));
    localStorage.removeItem(draftKey(connectionId));
  });
  return state;
}

export function forgetTabs(connectionId: string): void {
  localStorage.removeItem(storageKey(connectionId));
  localStorage.removeItem(draftKey(connectionId));
  // The database last shown in the tree.
  localStorage.removeItem(`workspace-database:${connectionId}`);
}
