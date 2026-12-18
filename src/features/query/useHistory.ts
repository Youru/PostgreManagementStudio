import { ref, shallowRef } from 'vue';
import { commands, type HistoryEntry } from '@/shared/api/bindings';
import { call, toAppError, type AppError } from '@/shared/api/call';
import { toEntry } from './history';
import type { Execution } from './useQueryRunner';

const MAX_ENTRIES = 1000;

/** Statements run on a connection, the latest first, kept by the Rust side. */
export function useHistory(connectionId: string) {
  const entries = shallowRef<HistoryEntry[]>([]);
  const error = ref<AppError | null>(null);

  async function attempt(action: () => Promise<void>): Promise<void> {
    error.value = null;
    try {
      await action();
    } catch (e) {
      error.value = toAppError(e);
    }
  }

  const load = () =>
    attempt(async () => {
      const stored = await call(commands.listHistory(connectionId));
      // Statements may have run while the history was being read.
      const known = new Set(stored.map((entry) => entry.executedAt));
      entries.value = [...entries.value.filter((entry) => !known.has(entry.executedAt)), ...stored];
    });

  async function record(execution: Execution, database: string): Promise<void> {
    const entry = toEntry(execution, database);
    if (!entry) return;
    entries.value = [entry, ...entries.value].slice(0, MAX_ENTRIES);
    await attempt(async () => {
      await call(commands.recordHistory(connectionId, entry));
    });
  }

  const clear = () =>
    attempt(async () => {
      await call(commands.clearHistory(connectionId));
      entries.value = [];
    });

  return { entries, error, load, record, clear };
}
