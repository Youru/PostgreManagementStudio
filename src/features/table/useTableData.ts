import { computed, ref, shallowRef } from 'vue';
import { commands, type Filter, type Sort, type TablePage } from '@/shared/api/bindings';
import { type AppError, call, toAppError } from '@/shared/api/call';
import { countChanges, emptyEdits, toChanges, type Edits } from './tableEdits';

export const PAGE_SIZE = 200;

/**
 * Rows of a table, a page at a time, on a session of their own, and the changes made to
 * them until saved.
 */
export function useTableData(connectionId: string, database: string, schema: string, relation: string) {
  const sessionId = crypto.randomUUID();
  const table = { schema, relation };
  const page = shallowRef<TablePage | null>(null);
  const filters = ref<Filter[]>([]);
  const sort = ref<Sort | null>(null);
  const offset = ref(0);
  const edits = shallowRef<Edits>(emptyEdits());
  const loading = ref(false);
  const saving = ref(false);
  const error = ref<AppError | null>(null);

  const pending = computed(() => countChanges(edits.value));

  let opening: Promise<void> | null = null;
  let disposed = false;

  function open(): Promise<void> {
    opening ??= call(commands.openSession(sessionId, connectionId, database)).then(
      async () => {
        // Closed while connecting: nobody would close this session later.
        if (disposed) await call(commands.closeSession(sessionId));
      },
      (e: unknown) => {
        opening = null;
        throw e;
      },
    );
    return opening;
  }

  /** Runs a command on the session, opened again when it was lost before anything ran. */
  async function onSession<T>(command: () => Promise<T>): Promise<T> {
    await open();
    try {
      return await command();
    } catch (e) {
      if (toAppError(e).code !== 'connection.closed') throw e;
      opening = null;
      await open();
      return await command();
    }
  }

  async function load(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      const query = { table, filters: filters.value, sort: sort.value ? [sort.value] : [], offset: offset.value, limit: PAGE_SIZE };
      page.value = await onSession(() => call(commands.readTable(sessionId, query)));
      edits.value = emptyEdits();
    } catch (e) {
      error.value = toAppError(e);
    } finally {
      loading.value = false;
    }
  }

  /** Returns the rows changed, or null when nothing was saved. */
  async function save(): Promise<number | null> {
    if (!page.value || pending.value === 0 || saving.value) return null;
    saving.value = true;
    error.value = null;
    try {
      const changes = toChanges(page.value, edits.value);
      const count = await onSession(() => call(commands.saveTable(sessionId, table, changes)));
      await load();
      return count;
    } catch (e) {
      error.value = toAppError(e);
      return null;
    } finally {
      saving.value = false;
    }
  }

  const discard = () => (edits.value = emptyEdits());

  async function dispose(): Promise<void> {
    disposed = true;
    if (opening) await opening.then(() => call(commands.closeSession(sessionId))).catch(() => {});
  }

  return { page, filters, sort, offset, edits, pending, loading, saving, error, load, save, discard, dispose };
}
