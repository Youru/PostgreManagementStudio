import { ref, shallowRef } from 'vue';
import type { Statement } from '@/features/sql-editor';
import { commands, type QueryResult } from '@/shared/api/bindings';
import { AppError, call, toAppError } from '@/shared/api/call';

export type Outcome = { statement: Statement } & (
  | { result: QueryResult; error?: undefined }
  | { error: AppError; result?: undefined }
);

/**
 * Runs statements one after the other, stopping at the first failure. They share a session
 * of their own, opened when first needed.
 */
export function useQueryRunner(connectionId: string, sessionId: string) {
  // Shallow: results can hold thousands of rows and are never modified.
  const outcomes = shallowRef<Outcome[]>([]);
  const running = ref(false);
  const cancelling = ref(false);
  const cancelError = ref<AppError | null>(null);
  /** True when the connection had been lost, along with any open transaction. */
  const reconnected = ref(false);

  let opened = false;
  let connecting = false;
  let disposed = false;

  async function open(): Promise<void> {
    connecting = true;
    try {
      await call(commands.openSession(sessionId, connectionId));
    } finally {
      connecting = false;
    }
    // Closed while connecting: nobody would close this session later.
    if (disposed) await call(commands.closeSession(sessionId));
    reconnected.value = opened;
    opened = true;
  }

  async function execute(statement: Statement, isFirst: boolean): Promise<QueryResult> {
    try {
      return await call(commands.runQuery(sessionId, statement.text));
    } catch (e) {
      // This code means that nothing was run. Later statements may rely on the lost
      // session, so only the first one is worth trying again.
      if (toAppError(e).code !== 'connection.closed' || !isFirst) throw e;
      await open();
      if (cancelling.value) throw new AppError('query.cancelled', 'cancelled while connecting');
      return await call(commands.runQuery(sessionId, statement.text));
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
    // Nothing to stop on the server yet; the statement will not be sent.
    if (connecting) return;
    try {
      await call(commands.cancelQuery(sessionId));
    } catch (e) {
      cancelling.value = false;
      cancelError.value = toAppError(e);
    }
  }

  /** Ends the session; otherwise the server would go on with the running query. */
  async function dispose(): Promise<void> {
    disposed = true;
    await cancel();
    if (opened) await call(commands.closeSession(sessionId));
  }

  return { outcomes, running, cancelling, cancelError, reconnected, run, cancel, dispose };
}
