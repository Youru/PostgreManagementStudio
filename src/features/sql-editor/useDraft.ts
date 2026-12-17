import { ref, watch, type Ref } from 'vue';

const storageKey = (connectionId: string) => `sql-draft:${connectionId}`;

/** Text being written for a connection, kept when disconnecting or closing the application. */
export function useDraft(connectionId: string): Ref<string> {
  const draft = ref(localStorage.getItem(storageKey(connectionId)) ?? '');
  watch(draft, (text) => localStorage.setItem(storageKey(connectionId), text));
  return draft;
}

export const forgetDraft = (connectionId: string) => localStorage.removeItem(storageKey(connectionId));
