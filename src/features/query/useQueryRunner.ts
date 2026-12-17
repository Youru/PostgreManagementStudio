import { ref, shallowRef } from 'vue';
import type { Statement } from '@/features/sql-editor';
import { commands, type QueryResult } from '@/shared/api/bindings';
import { call, toAppError, type AppError } from '@/shared/api/call';

export type Outcome = { statement: Statement } & (
  | { result: QueryResult; error?: undefined }
  | { error: AppError; result?: undefined }
);

/** Runs statements one after the other on a connection, stopping at the first failure. */
export function useQueryRunner(connectionId: string) {
  // Shallow: results can hold thousands of rows and are never modified.
  const outcomes = shallowRef<Outcome[]>([]);
  const running = ref(false);
  const cancelling = ref(false);
  const cancelError = ref<AppError | null>(null);
  /** True when the connection had been lost, along with any open transaction. */
  const reconnected = ref(false);

  async function execute(statement: Statement, isFirst: boolean): Promise<QueryResult> {
    try {
      return await call(commands.runQuery(connectionId, statement.text));
    } catch (e) {
      // This code means that nothing was run. Later statements may rely on the lost
      // session, so only the first one is worth trying again.
      if (toAppError(e).code !== 'connection.closed' || !isFirst) throw e;
      await call(commands.openConnection(connectionId));
      reconnected.value = true;
      return await call(commands.runQuery(connectionId, statement.text));
    }
  }

  async function run(statements: Statement[]): Promise<void> {
    if (running.value || statements.length === 0) return;
    running.value = true;
    cancelling.value = false;
    cancelError.value = null;
    reconnected.value = false;
    outcomes.value = [];
    try {
      for (const [index, statement] of statements.entries()) {
        const result = await execute(statement, index === 0);
        outcomes.value = [...outcomes.value, { statement, result }];
        // The statement may have ended just before being cancelled.
        if (cancelling.value) return;
      }
    } catch (e) {
      const statement = statements[outcomes.value.length]!;
      outcomes.value = [...outcomes.value, { statement, error: toAppError(e) }];
    } finally {
      running.value = false;
      cancelling.value = false;
    }
  }

  /** The running statement then fails by itself. */
  async function cancel(): Promise<void> {
    if (!running.value || cancelling.value) return;
    cancelling.value = true;
    cancelError.value = null;
    try {
      await call(commands.cancelQuery(connectionId));
    } catch (e) {
      cancelling.value = false;
      cancelError.value = toAppError(e);
    }
  }

  return { outcomes, running, cancelling, cancelError, reconnected, run, cancel };
}
