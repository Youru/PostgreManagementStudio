import { beforeEach, describe, expect, it, vi } from 'vitest';
import { commands } from '@/shared/api/bindings';
import { useSchema } from './useSchema';

vi.mock('@/shared/api/bindings', () => ({ commands: { loadSchema: vi.fn(), openSession: vi.fn() } }));

const loadSchema = vi.mocked(commands.loadSchema);
const openSession = vi.mocked(commands.openSession);
const schemas = [{ name: 'public', searchRank: 1, relations: [] }];
const closed = { code: 'connection.closed', message: '' };

beforeEach(() => vi.resetAllMocks());

describe('useSchema', () => {
  it('opens its session on its database when needed, then loads', async () => {
    loadSchema.mockRejectedValueOnce(closed).mockResolvedValueOnce(schemas);
    openSession.mockResolvedValueOnce(null);
    const state = useSchema('a1', 's1', 'sales');

    await state.load();

    expect(openSession).toHaveBeenCalledWith('s1', 'a1', 'sales');
    expect(loadSchema).toHaveBeenLastCalledWith('s1');
    expect(state.schemas.value).toEqual(schemas);
    expect(state.error.value).toBeNull();
  });

  it('keeps the previous schema when the server cannot be reached again', async () => {
    loadSchema.mockResolvedValueOnce(schemas).mockRejectedValueOnce(closed);
    openSession.mockRejectedValueOnce({ code: 'connection.unreachable', message: '' });
    const state = useSchema('a1', 's1', 'app');
    await state.load();

    await state.load();

    expect(state.error.value?.code).toBe('connection.unreachable');
    expect(state.schemas.value).toEqual(schemas);
    expect(state.loading.value).toBe(false);
  });
});
