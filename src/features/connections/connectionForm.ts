import type {
  ConnectionDraft_Deserialize as ConnectionDraft,
  ConnectionProfile,
  ConnectionSettings,
  PasswordChange,
} from '@/shared/api/bindings';

/** Form state. PrimeVue inputs may clear a value to null or undefined. */
export interface ConnectionFormState {
  name: string | undefined;
  host: string | undefined;
  port: number | null;
  database: string | undefined;
  user: string | undefined;
  sslMode: ConnectionSettings['sslMode'];
  allDatabases: boolean;
  password: string | undefined;
  forgetPassword: boolean;
}

export type FormErrors = Partial<Record<'name' | 'host' | 'port' | 'database' | 'user', string>>;

export function toFormState(profile: ConnectionProfile | null): ConnectionFormState {
  const settings: ConnectionSettings = profile?.settings ?? {
    name: '',
    host: 'localhost',
    port: 5432,
    database: 'postgres',
    user: 'postgres',
    sslMode: 'prefer',
    allDatabases: false,
  };
  return { ...settings, allDatabases: settings.allDatabases ?? false, password: '', forgetPassword: false };
}

export function validate(form: ConnectionFormState): FormErrors {
  const errors: FormErrors = {};
  if (!form.name?.trim()) errors.name = 'Donnez un nom à la connexion.';
  if (!form.host?.trim()) errors.host = "Indiquez l'hôte.";
  if (!form.port) errors.port = 'Indiquez le port.';
  if (!form.database?.trim()) errors.database = 'Indiquez la base de données.';
  if (!form.user?.trim()) errors.user = "Indiquez l'utilisateur.";
  return errors;
}

/** Builds the payload sent to Rust. An empty password field leaves the stored one unchanged. */
export function toDraft(form: ConnectionFormState, id: string | null): ConnectionDraft {
  return {
    id,
    settings: {
      name: form.name ?? '',
      host: form.host ?? '',
      port: form.port ?? 0,
      database: form.database ?? '',
      user: form.user ?? '',
      sslMode: form.sslMode,
      allDatabases: form.allDatabases,
    },
    password: passwordChange(form),
  };
}

function passwordChange(form: ConnectionFormState): PasswordChange {
  if (form.password) return { kind: 'set', value: form.password };
  return { kind: form.forgetPassword ? 'clear' : 'keep' };
}
