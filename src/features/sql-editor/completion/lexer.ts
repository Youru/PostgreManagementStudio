export interface Token {
  kind: 'word' | 'quoted' | 'string' | 'number' | 'comment' | 'symbol';
  text: string;
  start: number;
  end: number;
  /** False for a string, quoted name or comment still being typed. */
  closed: boolean;
}

const WORD_START = /[\p{L}_]/u;
const WORD = /[\p{L}\p{M}\p{N}_$]*/uy;
const NUMBER = /[\d.]+(?:e[+-]?\d+)?/iy;
const DOLLAR_TAG = /\$(?:[\p{L}_][\p{L}\p{N}_]*)?\$/uy;

const matchAt = (pattern: RegExp, text: string, at: number) => {
  pattern.lastIndex = at;
  return pattern.exec(text)?.[0] ?? '';
};

/** Splits PostgreSQL text into tokens; never fails, even on unfinished text. */
export function tokenize(sql: string): Token[] {
  const tokens: Token[] = [];
  let at = 0;
  while (at < sql.length) {
    const start = at;
    const char = sql[at]!;
    let kind: Token['kind'] = 'symbol';
    let closed = true;
    const until = (found: number, length: number) => {
      closed = found >= 0;
      at = closed ? found + length : sql.length;
    };
    const dollarTag = char === '$' ? matchAt(DOLLAR_TAG, sql, at) : '';

    if (/\s/.test(char)) {
      at++;
      continue;
    } else if (sql.startsWith('--', at)) {
      kind = 'comment';
      until(sql.indexOf('\n', at), 0);
    } else if (sql.startsWith('/*', at)) {
      kind = 'comment';
      [at, closed] = endOfBlockComment(sql, at);
    } else if (char === "'" || (/e/i.test(char) && sql[at + 1] === "'")) {
      kind = 'string';
      const escapes = char !== "'";
      [at, closed] = endOfQuotes(sql, escapes ? at + 1 : at, "'", escapes);
    } else if (dollarTag) {
      kind = 'string';
      until(sql.indexOf(dollarTag, at + dollarTag.length), dollarTag.length);
    } else if (char === '"') {
      kind = 'quoted';
      [at, closed] = endOfQuotes(sql, at, '"', false);
      // An unfinished name must not swallow the following lines.
      const lineEnd = sql.indexOf('\n', start);
      if (!closed && lineEnd >= 0) at = lineEnd;
    } else if (WORD_START.test(char)) {
      kind = 'word';
      at += matchAt(WORD, sql, at).length || 1;
    } else if (/\d/.test(char)) {
      kind = 'number';
      at += matchAt(NUMBER, sql, at).length;
    } else {
      at += sql.startsWith('::', at) ? 2 : 1;
    }
    tokens.push({ kind, text: sql.slice(start, at), start, end: at, closed });
  }
  return tokens;
}

// Block comments nest in PostgreSQL.
function endOfBlockComment(sql: string, start: number): [number, boolean] {
  let depth = 0;
  for (let at = start; at < sql.length; at++) {
    if (sql.startsWith('/*', at)) {
      depth++;
      at++;
    } else if (sql.startsWith('*/', at)) {
      depth--;
      at++;
      if (depth === 0) return [at + 1, true];
    }
  }
  return [sql.length, false];
}

// A doubled quote stands for the quote itself.
function endOfQuotes(sql: string, start: number, quote: string, escapes: boolean): [number, boolean] {
  for (let at = start + 1; at < sql.length; at++) {
    if (escapes && sql[at] === '\\') at++;
    else if (sql[at] === quote) {
      if (sql[at + 1] !== quote) return [at + 1, true];
      at++;
    }
  }
  return [sql.length, false];
}
