import { ref, shallowRef } from 'vue';
import { commands, type Schema } from '@/shared/api/bindings';
import { call, toAppError, type AppError } from '@/shared/api/call';

/**
 * Structure of a connection, reopened when it was lost. It has its own session, whose
 * identifier is the one of the connection: the queries of the tabs never delay it.
 */
export function useSchema(connectionId: string) {
  // Shallow: a schema can hold thousands of columns and is only ever replaced.
  const schemas = shallowRef<Schema[]>([]);
  const loading = ref(false);
  const error = ref<AppError | null>(null);

  async function read() {
    try {
      return await call(commands.loadSchema(connectionId));
    } catch (e) {
      if (toAppError(e).code !== 'connection.closed') throw e;
      await call(commands.openSession(connectionId, connectionId));
      return await call(commands.loadSchema(connectionId));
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
