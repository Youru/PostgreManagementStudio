import type { CommandError, SqlError } from './bindings';

/** Failure of a Rust command. Switch on `code`; `message` is technical detail, in English. */
export class AppError extends Error {
  constructor(
    public readonly code: string,
    message: string,
    /** What the server says about a refused statement. */
    public readonly sql: SqlError | null = null,
  ) {
    super(message);
    this.name = 'AppError';
  }
}

export function toAppError(error: unknown): AppError {
  if (error instanceof AppError) return error;
  if (typeof error === 'object' && error !== null && 'code' in error && 'message' in error) {
    const { code, message, sql } = error as CommandError;
    return new AppError(code, message, sql);
  }
  return new AppError('unknown', String(error));
}

/** Awaits a generated command and normalises its failure to an AppError. */
export async function call<T>(command: Promise<T>): Promise<T> {
  try {
    return await command;
  } catch (e) {
    throw toAppError(e);
  }
}
