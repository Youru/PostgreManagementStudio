import { beforeEach, expect, it, vi } from 'vitest';
import { commands } from '@/shared/api/bindings';
import { useHistory } from './useHistory';

vi.mock('@/shared/api/bindings', () => ({
  commands: { listHistory: vi.fn(), recordHistory: vi.fn(), clearHistory: vi.fn() },
}));

const listHistory = vi.mocked(commands.listHistory);
const recordHistory = vi.mocked(commands.recordHistory);

const execution = (text: string, at: number) => ({
  outcome: {
    statement: { text, start: 0, end: text.length, command: 'select' },
    result: { columns: [], rows: [], truncated: false, rowCount: 0, elapsedMs: 1 },
  },
  startedAt: new Date(at),
  elapsedMs: 1,
});

beforeEach(() => vi.resetAllMocks());

it('keeps once what ran while the history was being read', async () => {
  let finish = (_: Awaited<ReturnType<typeof commands.listHistory>>) => {};
  listHistory.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
  const history = useHistory('a');
  const loading = history.load();
  await history.record(execution('one', 1), 'app');
  await history.record(execution('two', 2), 'app');

  finish([{ rowCount: null, error: null, ...recordHistory.mock.calls[0]![1] } as never]);
  await loading;

  expect(history.entries.value.map((e) => e.sql)).toEqual(['two', 'one']);
});

it('still shows an entry that could not be saved, with the error', async () => {
  recordHistory.mockRejectedValueOnce({ code: 'storage.error', message: '', sql: null });
  const history = useHistory('a');

  await history.record(execution('one', 1), 'app');

  expect(history.entries.value).toHaveLength(1);
  expect(history.error.value?.code).toBe('storage.error');
});
