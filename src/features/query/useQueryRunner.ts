import { ref, shallowRef } from 'vue';
import type { Statement } from '@/features/sql-editor';
import { commands, type QueryResult } from '@/shared/api/bindings';
import { AppError, call, toAppError } from '@/shared/api/call';

export type Outcome = { statement: Statement } & (
  | { result: QueryResult; error?: undefined }
  | { error: AppError; result?: undefined }
);

/** A statement that ended, one way or the other. */
export interface Execution {
  outcome: Outcome;
  startedAt: Date;
  elapsedMs: number;
}

/**
 * Runs statements one after the other, stopping at the first failure. They share a session
 * of their own, opened when first needed. `onEnd` is called after each of them, even when
 * disposed in the meantime.
 */
export function useQueryRunner(
  connectionId: string,
  sessionId: string,
  onEnd: (execution: Execution) => void = () => {},
  database: string | null = null,
) {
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
      await call(commands.openSession(sessionId, connectionId, database));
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
    let startedAt = new Date();
    const end = (outcome: Outcome) => {
      outcomes.value = [...outcomes.value, outcome];
      onEnd({ outcome, startedAt, elapsedMs: Date.now() - startedAt.getTime() });
    };
    try {
      for (const [index, statement] of statements.entries()) {
        startedAt = new Date();
        end({ statement, result: await execute(statement, index === 0) });
        // The statement may have ended just before being cancelled.
        if (cancelling.value) return;
      }
    } catch (e) {
      const statement = statements[outcomes.value.length]!;
      end({ statement, error: toAppError(e) });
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
