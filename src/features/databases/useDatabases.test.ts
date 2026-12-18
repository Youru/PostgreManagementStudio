import { beforeEach, expect, it, vi } from 'vitest';
import { commands, type ConnectionProfile } from '@/shared/api/bindings';
import { useDatabases } from './useDatabases';

vi.mock('@/shared/api/bindings', () => ({
  commands: { listDatabases: vi.fn(), loadSchema: vi.fn(), openSession: vi.fn(), closeSession: vi.fn() },
}));

const listDatabases = vi.mocked(commands.listDatabases);
const loadSchema = vi.mocked(commands.loadSchema);
const closeSession = vi.mocked(commands.closeSession);

const profile = (allDatabases: boolean): ConnectionProfile => ({
  id: 'c1',
  hasPassword: false,
  settings: { name: 'n', host: 'h', port: 5432, database: 'app', user: 'u', sslMode: 'prefer', allDatabases },
});

beforeEach(() => {
  vi.resetAllMocks();
  loadSchema.mockResolvedValue([]);
});

it('lists the databases only when asked to, keeping the one of the connection', async () => {
  listDatabases.mockResolvedValueOnce(['other', 'sales']);
  const single = useDatabases(profile(false));
  const all = useDatabases(profile(true));

  await single.loadNames();
  await all.loadNames();

  expect(single.names.value).toEqual(['app']);
  expect(all.names.value).toEqual(['app', 'other', 'sales']);
  expect(listDatabases).toHaveBeenCalledOnce();
});

it('reads each structure once, on a session of its own, and closes them all', async () => {
  const databases = useDatabases(profile(true));

  const first = databases.schemaOf('sales');
  expect(databases.schemaOf('sales')).toBe(first);
  databases.schemaOf('app');
  await vi.waitFor(() => expect(loadSchema).toHaveBeenCalledTimes(2));
  await databases.close();

  const sessions = loadSchema.mock.calls.map(([id]) => id);
  expect(sessions).toContain('c1');
  expect(new Set(sessions).size).toBe(2);
  expect(closeSession.mock.calls.map(([id]) => id).sort()).toEqual([...sessions].sort());
});
