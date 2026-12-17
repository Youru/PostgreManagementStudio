import { beforeEach, describe, expect, it, vi } from 'vitest';
import { commands } from '@/shared/api/bindings';
import { useSchema } from './useSchema';

vi.mock('@/shared/api/bindings', () => ({ commands: { loadSchema: vi.fn(), openConnection: vi.fn() } }));

const loadSchema = vi.mocked(commands.loadSchema);
const openConnection = vi.mocked(commands.openConnection);
const schemas = [{ name: 'public', searchRank: 1, relations: [] }];
const closed = { code: 'connection.closed', message: '' };

beforeEach(() => vi.resetAllMocks());

describe('useSchema', () => {
  it('reopens a lost connection then loads', async () => {
    loadSchema.mockRejectedValueOnce(closed).mockResolvedValueOnce(schemas);
    openConnection.mockResolvedValueOnce(null);
    const state = useSchema('a1');

    await state.load();

    expect(openConnection).toHaveBeenCalledWith('a1');
    expect(state.schemas.value).toEqual(schemas);
    expect(state.error.value).toBeNull();
  });

  it('keeps the previous schema when the server cannot be reached again', async () => {
    loadSchema.mockResolvedValueOnce(schemas).mockRejectedValueOnce(closed);
    openConnection.mockRejectedValueOnce({ code: 'connection.unreachable', message: '' });
    const state = useSchema('a1');
    await state.load();

    await state.load();

    expect(state.error.value?.code).toBe('connection.unreachable');
    expect(state.schemas.value).toEqual(schemas);
    expect(state.loading.value).toBe(false);
  });
});
