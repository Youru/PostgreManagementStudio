import { describe, expect, it } from 'vitest';
import type { ConnectionProfile } from '@/shared/api/bindings';
import { toDraft, toFormState, validate } from './connectionForm';

const profile: ConnectionProfile = {
  id: 'a1',
  settings: { name: 'Local', host: 'db', port: 5433, database: 'app', user: 'me', sslMode: 'require', allDatabases: true },
  hasPassword: true,
};

describe('validate', () => {
  it('asks only for a name on a new connection', () => {
    expect(Object.keys(validate(toFormState(null)))).toEqual(['name']);
  });

  it('reports blank and cleared fields', () => {
    const form = { ...toFormState(profile), host: '  ', port: null, user: undefined };

    expect(Object.keys(validate(form))).toEqual(['host', 'port', 'user']);
  });
});

describe('toDraft', () => {
  it('keeps the settings and stored password of an untouched profile', () => {
    expect(toDraft(toFormState(profile), profile.id)).toEqual({
      id: 'a1',
      settings: profile.settings,
      password: { kind: 'keep' },
    });
  });

  it('replaces the password when one is typed, even if removal was requested', () => {
    const form = { ...toFormState(profile), password: ' s3cret ', forgetPassword: true };

    expect(toDraft(form, profile.id).password).toEqual({ kind: 'set', value: ' s3cret ' });
  });

  it('clears the password on request', () => {
    const form = { ...toFormState(profile), forgetPassword: true };

    expect(toDraft(form, profile.id).password).toEqual({ kind: 'clear' });
  });
});
