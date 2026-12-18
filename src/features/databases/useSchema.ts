import { ref, shallowRef } from 'vue';
import { commands, type Schema } from '@/shared/api/bindings';
import { call, toAppError, type AppError } from '@/shared/api/call';

/**
 * Structure of a database, read on a session of its own so that the queries of the tabs
 * never delay it. The session is opened when first needed, and again when it was lost.
 */
export function useSchema(connectionId: string, sessionId: string, database: string) {
  // Shallow: a schema can hold thousands of columns and is only ever replaced.
  const schemas = shallowRef<Schema[]>([]);
  const loading = ref(false);
  const error = ref<AppError | null>(null);

  async function read() {
    try {
      return await call(commands.loadSchema(sessionId));
    } catch (e) {
      if (toAppError(e).code !== 'connection.closed') throw e;
      await call(commands.openSession(sessionId, connectionId, database));
      return await call(commands.loadSchema(sessionId));
    }
  }

  async function load() {
    if (loading.value) return;
    loading.value = true;
    error.value = null;
    try {
      schemas.value = await read();
    } catch (e) {
      error.value = toAppError(e);
    } finally {
      loading.value = false;
    }
  }

  return { schemas, loading, error, load };
}

export type SchemaState = ReturnType<typeof useSchema>;
