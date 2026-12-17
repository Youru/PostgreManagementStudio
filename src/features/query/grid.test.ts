import { describe, expect, it } from 'vitest';
import { columnOffsets, initialWidths, moveCell, visibleColumns, visibleRowRange } from './grid';

describe('initialWidths', () => {
  it('follows the content up to a limit', () => {
    const columns = ['id', 'a_long_column_name', 'text'].map((name) => ({ name, dataType: 'text' }));
    const rows = [['1', null, 'x'.repeat(5000)]];

    const [id, name, text] = initialWidths({ columns, rows, truncated: false, rowCount: 1, elapsedMs: 0 });

    expect(id).toBeLessThan(name!);
    expect(name).toBeLessThan(text!);
    expect(text).toBeLessThan(500);
  });
});

describe('visible part', () => {
  const offsets = columnOffsets([100, 50, 200]);

  it.each([
    [0, 100, [0, 1]],
    [99, 2, [0, 2]],
    [120, 1000, [1, 3]],
    [400, 100, [0, 0]],
  ])('from %i over %i pixels covers columns %j', (left, width, expected) => {
    expect(visibleColumns(offsets, left, width)).toEqual(expected);
  });

  it('stays within the rows', () => {
    expect(visibleRowRange(3, 28, 0, 500)).toEqual([0, 3]);
    expect(visibleRowRange(10_000, 28, 2800, 280)).toEqual([92, 118]);
    expect(visibleRowRange(0, 28, 0, 500)).toEqual([0, 0]);
  });
});

describe('moveCell', () => {
  const from = { row: 5, column: 1 };

  it.each([
    ['ArrowUp', false, 4, 1],
    ['ArrowDown', true, 9, 1],
    ['ArrowRight', false, 5, 2],
    ['End', true, 9, 2],
    ['Home', false, 5, 0],
    ['PageDown', false, 9, 1],
    ['PageUp', false, 0, 1],
  ])('%s with ctrl=%s goes to %i, %i', (key, ctrl, row, column) => {
    expect(moveCell(key, ctrl, from, 10, 3, 8)).toEqual({ row, column });
  });

  it('ignores the other keys', () => {
    expect(moveCell('a', false, from, 10, 3, 8)).toBeNull();
  });
});
