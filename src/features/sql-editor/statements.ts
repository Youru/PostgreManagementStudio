import { tokenize, type Token } from './completion/lexer';

export interface Statement {
  /** Without the semicolon, nor the comments around it. */
  text: string;
  /** Offset of `text` in the editor. */
  start: number;
  end: number;
  /** First word, in lower case, such as `select`. */
  command: string;
}

export interface TextRange {
  start: number;
  end: number;
}

/** Splits on the semicolons that end a statement, ignoring those in strings, comments and function bodies. */
export function splitStatements(sql: string, offset = 0): Statement[] {
  const statements: Statement[] = [];
  let tokens: Token[] = [];
  let depth = 0;
  // Inside BEGIN ATOMIC ... END, where CASE ... END may be nested.
  let blocks = 0;

  const finish = () => {
    const first = tokens[0];
    const last = tokens.at(-1);
    if (first && last) {
      statements.push({
        text: sql.slice(first.start, last.end),
        start: offset + first.start,
        end: offset + last.end,
        command: first.text.toLowerCase(),
      });
    }
    tokens = [];
    depth = blocks = 0;
  };

  for (const token of tokenize(sql)) {
    if (token.kind === 'comment') continue;
    const word = token.kind === 'word' ? token.text.toLowerCase() : '';
    if (token.text === ';' && depth === 0 && blocks === 0) {
      finish();
      continue;
    }
    if (token.text === '(') depth++;
    else if (token.text === ')') depth = Math.max(0, depth - 1);
    else if (word === 'atomic' && tokens.at(-1)?.text.toLowerCase() === 'begin') blocks = 1;
    else if (blocks > 0 && word === 'case') blocks++;
    else if (blocks > 0 && word === 'end') blocks--;
    tokens.push(token);
  }
  finish();
  return statements;
}

/** What to run: the selected statements, or else the one under the cursor. */
export function statementsToRun(sql: string, selection: TextRange): Statement[] {
  if (selection.start !== selection.end) {
    return splitStatements(sql.slice(selection.start, selection.end), selection.start);
  }
  const statements = splitStatements(sql);
  const cursor = selection.start;
  const previous = statements.findLast((statement) => statement.start <= cursor);
  const next = statements.find((statement) => statement.start > cursor);
  if (!previous || cursor <= previous.end) return [previous ?? next].filter((s) => s !== undefined);
  // Between two statements, the line decides: after "select 1;" the cursor still belongs to it.
  const sameLineAsPrevious = !sql.slice(previous.end, cursor).includes('\n');
  return [sameLineAsPrevious ? previous : (next ?? previous)];
}

/** Word at a position reported by PostgreSQL, which counts characters from 1. */
export function locate(statement: Statement, position: number): TextRange {
  const before = Array.from(statement.text).slice(0, position - 1).join('').length;
  const token = tokenize(statement.text).find((token) => token.end > before);
  const start = statement.start + before;
  return { start, end: token ? statement.start + token.end : start + 1 };
}
