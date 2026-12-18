import { ref, type InjectionKey, type Ref } from 'vue';
import { commands, type ConnectionProfile } from '@/shared/api/bindings';
import { call, toAppError, type AppError } from '@/shared/api/call';
import { useSchema, type SchemaState } from './useSchema';

export interface Databases {
  /** The database of the connection, opened first. */
  defaultName: string;
  /** True when every database of the server is shown. */
  multiple: boolean;
  names: Ref<string[]>;
  namesError: Ref<AppError | null>;
  loadNames: () => Promise<void>;
  /** Structure of a database, read the first time it is asked for. */
  schemaOf: (name: string) => SchemaState;
  /** Closes the sessions reading the structures. */
  close: () => Promise<void>;
}

/** Given by the workspace to the tabs. */
export const databasesKey: InjectionKey<Databases> = Symbol('databases');

/**
 * The databases of a connection and their structures. The session of the connection's
 * own database, opened when connecting, has the connection's identifier.
 */
export function useDatabases(profile: ConnectionProfile): Databases {
  const defaultName = profile.settings.database;
  const names = ref([defaultName]);
  const namesError = ref<AppError | null>(null);
  const states = new Map<string, { sessionId: string; state: SchemaState }>();

  async function loadNames() {
    if (!profile.settings.allDatabases) return;
    namesError.value = null;
    try {
      const listed = await call(commands.listDatabases(profile.id));
      names.value = listed.includes(defaultName) ? listed : [defaultName, ...listed];
    } catch (e) {
      namesError.value = toAppError(e);
    }
  }

  function schemaOf(name: string): SchemaState {
    let entry = states.get(name);
    if (!entry) {
      const sessionId = name === defaultName ? profile.id : crypto.randomUUID();
      entry = { sessionId, state: useSchema(profile.id, sessionId, name) };
      states.set(name, entry);
      void entry.state.load();
    }
    return entry.state;
  }

  async function close() {
    const ids = [profile.id, ...[...states.values()].map((entry) => entry.sessionId)];
    await Promise.allSettled([...new Set(ids)].map((id) => call(commands.closeSession(id))));
  }

  return { defaultName, multiple: profile.settings.allDatabases ?? false, names, namesError, loadNames, schemaOf, close };
}
