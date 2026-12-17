import { describe, expect, it } from 'vitest';
import { call } from './call';

describe('call', () => {
  it('returns the command result', async () => {
    await expect(call(Promise.resolve(42))).resolves.toBe(42);
  });

  it('keeps the code of a command error', async () => {
    const failure = Promise.reject({ code: 'connection.tls', message: 'no TLS' });

    await expect(call(failure)).rejects.toMatchObject({ code: 'connection.tls', message: 'no TLS' });
  });

  it('wraps anything else as an unknown error', async () => {
    await expect(call(Promise.reject('boom'))).rejects.toMatchObject({ code: 'unknown', message: 'boom' });
  });
});
