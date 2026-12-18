import type { InjectionKey } from 'vue';
import type { ExportFormat } from '@/shared/api/bindings';

/** What to export: every row of a query. */
export interface ExportRequest {
  database: string;
  /** Shown to say what is being exported. */
  title: string;
  sql: string;
  /** File name without extension. */
  fileName: string;
  /** Table named in the INSERT statements, quoted when needed. */
  table: string;
}

/** Given by the workspace to whatever offers to export. */
export const exportKey: InjectionKey<(request: ExportRequest) => void> = Symbol('export');

export type FormatName = ExportFormat['format'];

export interface ExportOptions {
  format: FormatName;
  separator: string;
  bom: boolean;
}

// Excel set to French expects semicolons, and a byte order mark to read UTF-8.
const DEFAULTS: ExportOptions = { format: 'csv', separator: ';', bom: true };
const SEPARATORS = [';', ',', '\t'];
const STORAGE_KEY = 'export-options';

export const formats: Record<FormatName, { label: string; extension: string }> = {
  csv: { label: 'CSV', extension: 'csv' },
  json: { label: 'JSON', extension: 'json' },
  sql: { label: 'SQL (INSERT)', extension: 'sql' },
};

/** Quotes a name when PostgreSQL would otherwise change or refuse it. */
export const quoteIdent = (name: string) => (/^[a-z_][a-z0-9_$]*$/.test(name) ? name : `"${name.replaceAll('"', '""')}"`);

export function tableRequest(database: string, schema: string, relation: string): ExportRequest {
  const table = `${quoteIdent(schema)}.${quoteIdent(relation)}`;
  return { database, title: `${schema}.${relation}`, sql: `SELECT * FROM ${table}`, fileName: relation, table };
}

export function queryRequest(database: string, sql: string): ExportRequest {
  return { database, title: sql.replace(/\s+/g, ' ').trim().slice(0, 200), sql, fileName: 'export', table: 'nom_de_la_table' };
}

export function toFormat(options: ExportOptions, table: string): ExportFormat {
  switch (options.format) {
    case 'csv':
      return { format: 'csv', separator: options.separator, bom: options.bom };
    case 'json':
      return { format: 'json' };
    case 'sql':
      return { format: 'sql', table };
  }
}

/** The choices made last time, or the defaults. */
export function loadOptions(): ExportOptions {
  try {
    const stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}') as Partial<ExportOptions>;
    return {
      format: stored.format && stored.format in formats ? stored.format : DEFAULTS.format,
      separator: SEPARATORS.includes(stored.separator ?? '') ? stored.separator! : DEFAULTS.separator,
      bom: typeof stored.bom === 'boolean' ? stored.bom : DEFAULTS.bom,
    };
  } catch {
    return { ...DEFAULTS };
  }
}

export function saveOptions(options: ExportOptions): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(options));
}
