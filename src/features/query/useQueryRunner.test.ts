import { beforeEach, describe, expect, it, vi } from 'vitest';
import { commands, type QueryResult } from '@/shared/api/bindings';
import { useQueryRunner } from './useQueryRunner';

vi.mock('@/shared/api/bindings', () => ({
  commands: { runQuery: vi.fn(), openSession: vi.fn(), closeSession: vi.fn(), cancelQuery: vi.fn() },
}));

const runQuery = vi.mocked(commands.runQuery);
const openSession = vi.mocked(commands.openSession);
const closeSession = vi.mocked(commands.closeSession);
const cancelQuery = vi.mocked(commands.cancelQuery);

const result: QueryResult = { columns: [], rows: [], truncated: false, rowCount: 0, elapsedMs: 1 };
const statement = (text: string) => ({ text, start: 0, end: text.length, command: 'select' });
const failure = (code: string) => ({ code, message: '', sql: null });

beforeEach(() => vi.resetAllMocks());

describe('useQueryRunner', () => {
  it('stops at the first failure and keeps what came before', async () => {
    runQuery.mockResolvedValueOnce(result).mockRejectedValueOnce(failure('query.failed'));
    const runner = useQueryRunner('a1', 's1');

    await runner.run([statement('a'), statement('b'), statement('c')]);

    expect(runQuery).toHaveBeenCalledTimes(2);
    expect(runner.outcomes.value.map((o) => o.error?.code ?? 'ok')).toEqual(['ok', 'query.failed']);
    expect(runner.running.value).toBe(false);
  });

  it('opens its session when first needed, then says when it had to do it again', async () => {
    const closed = failure('connection.closed');
    runQuery.mockRejectedValueOnce(closed).mockResolvedValueOnce(result);
    runQuery.mockRejectedValueOnce(closed).mockResolvedValueOnce(result);
    const runner = useQueryRunner('a1', 's1');

    await runner.run([statement('a')]);
    expect(openSession).toHaveBeenCalledWith('s1', 'a1', null);
    expect(runner.reconnected.value).toBe(false);

    await runner.run([statement('b')]);
    expect(runner.reconnected.value).toBe(true);
    expect(runner.outcomes.value).toHaveLength(1);
  });

  it('cancels and closes its session when disposed, even while connecting', async () => {
    let connect = (_: null) => {};
    runQuery.mockRejectedValue(failure('connection.closed'));
    openSession.mockReturnValueOnce(new Promise((resolve) => (connect = resolve)));
    const onEnd = vi.fn();
    const runner = useQueryRunner('a1', 's1', onEnd);
    const run = runner.run([statement('a')]);
    await vi.waitFor(() => expect(openSession).toHaveBeenCalled());

    await runner.dispose();
    connect(null);
    await run;

    expect(closeSession).toHaveBeenCalledWith('s1');
    expect(runQuery).toHaveBeenCalledTimes(1);
    expect(runner.outcomes.value[0]?.error?.code).toBe('query.cancelled');
    expect(onEnd).toHaveBeenCalledOnce();
  });

  it('never runs again a statement that may have run', async () => {
    runQuery.mockRejectedValueOnce(failure('query.interrupted'));
    const runner = useQueryRunner('a1', 's1');

    await runner.run([statement('a')]);

    expect(runQuery).toHaveBeenCalledTimes(1);
  });

  it('does not continue a batch on a new connection', async () => {
    runQuery.mockResolvedValueOnce(result).mockRejectedValueOnce(failure('connection.closed'));
    const runner = useQueryRunner('a1', 's1');

    await runner.run([statement('begin'), statement('delete')]);

    expect(openSession).not.toHaveBeenCalled();
    expect(runner.outcomes.value[1]?.error?.code).toBe('connection.closed');
  });

  it('skips the following statements once cancelled', async () => {
    let finish = (_: QueryResult) => {};
    runQuery.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    cancelQuery.mockResolvedValueOnce(null);
    const runner = useQueryRunner('a1', 's1');
    const run = runner.run([statement('a'), statement('b')]);

    await runner.cancel();
    finish(result);
    await run;

    expect(runQuery).toHaveBeenCalledTimes(1);
    expect(runner.running.value).toBe(false);
  });
});
