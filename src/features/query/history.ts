import type { HistoryEntry, HistoryStatus } from '@/shared/api/bindings';
import type { Execution } from './useQueryRunner';

const COUNTED = ['insert', 'update', 'delete', 'merge', 'with', 'copy'];

/** What to keep of an execution; null when the statement never ran, or holds a password. */
export function toEntry({ outcome, startedAt, elapsedMs }: Execution, database: string): HistoryEntry | null {
  const { statement, result, error } = outcome;
  // Other failures happen before the statement is sent, such as an unreachable server.
  if (error && !error.code.startsWith('query.')) return null;
  if (/\bpassword\s+(e?'|\$)/i.test(statement.text)) return null;

  let status: HistoryStatus = 'succeeded';
  if (error) status = error.code === 'query.cancelled' ? 'cancelled' : 'failed';
  const counted = result && !result.truncated && (result.columns.length > 0 || COUNTED.includes(statement.command));
  return {
    sql: statement.text,
    executedAt: startedAt.toISOString(),
    status,
    elapsedMs: result?.elapsedMs ?? Math.round(elapsedMs),
    rowCount: counted ? result.rowCount : null,
    error: error && status === 'failed' ? (error.sql?.message ?? error.message) : null,
    database,
  };
}

const flatten = (text: string) => text.replace(/\s+/g, ' ').trim().toLowerCase();

/** Entries holding every word of the search, in any order. */
export function searchEntries(entries: HistoryEntry[], search: string): HistoryEntry[] {
  const words = flatten(search).split(' ');
  return entries.filter((entry) => {
    const text = entry.sql.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}

export interface Day {
  label: string;
  entries: HistoryEntry[];
}

/** Groups entries, already sorted by date, under the local day they ran on. */
export function groupByDay(entries: HistoryEntry[], now: Date): Day[] {
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const days = new Map<string, Day>();
  for (const entry of entries) {
    const date = new Date(entry.executedAt);
    const key = date.toDateString();
    const day = days.get(key);
    if (day) {
      day.entries.push(entry);
      continue;
    }
    let label = date.toLocaleDateString('fr', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
    if (key === now.toDateString()) label = "Aujourd'hui";
    else if (key === yesterday.toDateString()) label = 'Hier';
    days.set(key, { label, entries: [entry] });
  }
  return [...days.values()];
}

export function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  const seconds = ms / 1000;
  if (seconds < 60) return `${seconds.toLocaleString('fr', { maximumFractionDigits: 1 })} s`;
  return `${Math.floor(seconds / 60)} min ${Math.floor(seconds % 60)} s`;
}
