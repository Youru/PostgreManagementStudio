import type { QueryResult } from '@/shared/api/bindings';

export interface Cell {
  row: number;
  column: number;
}

const CHARACTER_WIDTH = 7.5;
const CELL_PADDING = 20;
const MAX_CHARACTERS = 50;
const SAMPLE_ROWS = 200;

/** Widths fitting the names and the first values, within reason. */
export function initialWidths({ columns, rows }: QueryResult): number[] {
  const sample = rows.slice(0, SAMPLE_ROWS);
  return columns.map((column, index) => {
    const lengths = sample.map((row) => row[index]?.length ?? 4);
    const longest = Math.max(4, column.name.length, ...lengths);
    return Math.ceil(Math.min(longest, MAX_CHARACTERS) * CHARACTER_WIDTH) + CELL_PADDING;
  });
}

/** Left edge of each column, then the total width. */
export function columnOffsets(widths: number[]): number[] {
  const offsets = [0];
  for (const width of widths) offsets.push(offsets.at(-1)! + width);
  return offsets;
}

/** Columns crossing the visible part, as `[first, last + 1]`. */
export function visibleColumns(offsets: number[], left: number, width: number): [number, number] {
  const count = offsets.length - 1;
  const first = offsets.findIndex((_, i) => i < count && offsets[i + 1]! > left);
  if (first < 0) return [0, 0];
  const after = offsets.findIndex((offset, i) => i > first && offset >= left + width);
  return [first, after < 0 ? count : Math.min(after, count)];
}

/** Rows crossing the visible part, as `[first, last + 1]`, with a few more to scroll smoothly. */
export function visibleRowRange(count: number, rowHeight: number, top: number, height: number): [number, number] {
  const margin = 8;
  const first = Math.max(0, Math.floor(top / rowHeight) - margin);
  return [Math.min(first, count), Math.min(count, Math.ceil((top + height) / rowHeight) + margin)];
}

/** Where a key press moves the active cell, or null when it is not a navigation key. */
export function moveCell(key: string, ctrl: boolean, from: Cell, rows: number, columns: number, page: number): Cell | null {
  const at = (row: number, column: number): Cell => ({
    row: Math.min(Math.max(row, 0), rows - 1),
    column: Math.min(Math.max(column, 0), columns - 1),
  });
  switch (key) {
    case 'ArrowUp':
      return at(ctrl ? 0 : from.row - 1, from.column);
    case 'ArrowDown':
      return at(ctrl ? rows : from.row + 1, from.column);
    case 'ArrowLeft':
      return at(from.row, ctrl ? 0 : from.column - 1);
    case 'ArrowRight':
      return at(from.row, ctrl ? columns : from.column + 1);
    case 'Home':
      return at(ctrl ? 0 : from.row, 0);
    case 'End':
      return at(ctrl ? rows : from.row, columns);
    case 'PageUp':
      return at(from.row - page, from.column);
    case 'PageDown':
      return at(from.row + page, from.column);
    default:
      return null;
  }
}

const NUMERIC = new Set(['int2', 'int4', 'int8', 'numeric', 'float4', 'float8', 'money', 'oid']);
export const isNumeric = (dataType: string) => NUMERIC.has(dataType);
