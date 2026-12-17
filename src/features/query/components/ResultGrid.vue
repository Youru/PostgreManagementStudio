<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue';
import Dialog from 'primevue/dialog';
import type { QueryResult } from '@/shared/api/bindings';
import { columnOffsets, initialWidths, isNumeric, moveCell, visibleColumns, visibleRowRange, type Cell } from '../grid';

// Mount a new instance for each result: the state below belongs to one of them.
const props = defineProps<{ result: QueryResult }>();

const ROW_HEIGHT = 28;
const MIN_WIDTH = 40;
// Long values are read in the dialog; laying them out in full would slow scrolling down.
const MAX_SHOWN = 300;

const viewport = useTemplateRef<HTMLElement>('viewport');
const widths = ref(initialWidths(props.result));
const scroll = ref({ top: 0, left: 0, width: 0, height: 0 });
const active = ref<Cell | null>(null);
const opened = ref(false);

const rowCount = computed(() => props.result.rows.length);
const numberWidth = computed(() => String(rowCount.value).length * 8 + 20);
const offsets = computed(() => columnOffsets(widths.value));
const totalWidth = computed(() => numberWidth.value + offsets.value.at(-1)!);
const bodyHeight = computed(() => scroll.value.height - ROW_HEIGHT);

const shownRows = computed(() => {
  const [first, end] = visibleRowRange(rowCount.value, ROW_HEIGHT, scroll.value.top, bodyHeight.value);
  return props.result.rows.slice(first, end).map((values, i) => ({ index: first + i, values }));
});
const shownColumns = computed(() => {
  const width = scroll.value.width - numberWidth.value;
  const [first, end] = visibleColumns(offsets.value, scroll.value.left, width);
  return props.result.columns.slice(first, end).map((column, i) => ({
    ...column,
    index: first + i,
    numeric: isNumeric(column.dataType),
    style: { left: `${numberWidth.value + offsets.value[first + i]!}px`, width: `${widths.value[first + i]}px` },
  }));
});

const activeValue = computed(() => (active.value ? props.result.rows[active.value.row]?.[active.value.column] : undefined));
const activeColumn = computed(() => (active.value ? props.result.columns[active.value.column] : undefined));

function measure() {
  const element = viewport.value;
  if (!element) return;
  const { scrollTop: top, scrollLeft: left, clientWidth: width, clientHeight: height } = element;
  scroll.value = { top, left, width, height };
}

const observer = new ResizeObserver(measure);
onMounted(() => {
  observer.observe(viewport.value!);
  document.addEventListener('copy', onCopy);
});
onBeforeUnmount(() => {
  observer.disconnect();
  document.removeEventListener('copy', onCopy);
});

function onKeydown(event: KeyboardEvent) {
  if (rowCount.value === 0 || event.altKey) return;
  if (event.key === 'Enter' && active.value) {
    event.preventDefault();
    opened.value = true;
    return;
  }
  const page = Math.max(1, Math.floor(bodyHeight.value / ROW_HEIGHT) - 1);
  const from = active.value ?? { row: 0, column: 0 };
  const ctrl = event.ctrlKey || event.metaKey;
  const to = moveCell(event.key, ctrl, from, rowCount.value, props.result.columns.length, page);
  if (!to) return;
  event.preventDefault();
  active.value = active.value ? to : from;
  reveal(active.value);
}

function reveal({ row, column }: Cell) {
  const element = viewport.value!;
  const top = row * ROW_HEIGHT;
  if (top < element.scrollTop) element.scrollTop = top;
  else if (top + ROW_HEIGHT > element.scrollTop + bodyHeight.value) element.scrollTop = top + ROW_HEIGHT - bodyHeight.value;
  const left = offsets.value[column]!;
  const right = offsets.value[column + 1]!;
  const width = element.clientWidth - numberWidth.value;
  if (left < element.scrollLeft || right - left > width) element.scrollLeft = left;
  else if (right > element.scrollLeft + width) element.scrollLeft = right - width;
}

function open(row: number, column: number) {
  active.value = { row, column };
  opened.value = true;
}

// Through the event rather than the clipboard API, which needs a permission on some systems.
// On the document, because without selected text the event does not target the focused element.
function onCopy(event: ClipboardEvent) {
  if (!active.value || document.activeElement !== viewport.value) return;
  event.preventDefault();
  event.clipboardData?.setData('text/plain', activeValue.value ?? '');
}

function startResize(event: PointerEvent, column: number) {
  const handle = event.currentTarget as HTMLElement;
  const origin = event.clientX - widths.value[column]!;
  handle.setPointerCapture(event.pointerId);
  const move = (e: PointerEvent) => (widths.value[column] = Math.max(MIN_WIDTH, e.clientX - origin));
  handle.addEventListener('pointermove', move);
  handle.addEventListener('lostpointercapture', () => handle.removeEventListener('pointermove', move), { once: true });
}
</script>

<template>
  <div
    ref="viewport"
    class="grid"
    role="grid"
    tabindex="0"
    aria-label="Résultats"
    :aria-rowcount="rowCount + 1"
    :aria-colcount="result.columns.length"
    :aria-activedescendant="active ? `cell-${active.row}-${active.column}` : undefined"
    @scroll.passive="measure"
    @keydown="onKeydown"
  >
    <div class="canvas" :style="{ width: `${totalWidth}px`, height: `${(rowCount + 1) * ROW_HEIGHT}px` }">
      <div class="row head" role="row" aria-rowindex="1" :style="{ height: `${ROW_HEIGHT}px` }">
        <span class="number" :style="{ width: `${numberWidth}px` }" />
        <div
          v-for="column in shownColumns"
          :key="column.index"
          class="cell"
          role="columnheader"
          :aria-colindex="column.index + 1"
          :style="column.style"
          :title="`${column.name} · ${column.dataType}`"
        >
          {{ column.name }}
          <span class="handle" aria-hidden="true" @pointerdown.prevent="startResize($event, column.index)" />
        </div>
      </div>
      <div
        v-for="row in shownRows"
        :key="row.index"
        class="row"
        role="row"
        :aria-rowindex="row.index + 2"
        :class="{ odd: row.index % 2 === 1 }"
        :style="{ height: `${ROW_HEIGHT}px`, top: `${(row.index + 1) * ROW_HEIGHT}px` }"
      >
        <span class="number" :style="{ width: `${numberWidth}px` }">{{ row.index + 1 }}</span>
        <div
          v-for="column in shownColumns"
          :id="`cell-${row.index}-${column.index}`"
          :key="column.index"
          class="cell"
          role="gridcell"
          :aria-colindex="column.index + 1"
          :aria-selected="active?.row === row.index && active.column === column.index"
          :class="{ numeric: column.numeric, null: row.values[column.index] === null }"
          :style="column.style"
          @mousedown="active = { row: row.index, column: column.index }"
          @dblclick="open(row.index, column.index)"
        >{{ row.values[column.index]?.slice(0, MAX_SHOWN) ?? 'NULL' }}</div>
      </div>
    </div>
  </div>
  <Dialog v-model:visible="opened" modal dismissable-mask :header="activeColumn?.name" :style="{ width: 'min(50rem, 90vw)' }">
    <p class="type">{{ activeColumn?.dataType }}</p>
    <pre v-if="activeValue != null" class="value">{{ activeValue }}</pre>
    <p v-else class="value null">NULL</p>
  </Dialog>
</template>

<style scoped>
.grid { height: 100%; overflow: auto; outline: none; font-family: Consolas, 'DejaVu Sans Mono', monospace; font-size: 13px; user-select: none; }
.canvas { position: relative; }
.row { position: absolute; width: 100%; background: var(--p-content-background); }
.row.odd { background: color-mix(in srgb, var(--p-content-hover-background) 45%, var(--p-content-background)); }
.row.head { position: sticky; top: 0; z-index: 2; background: var(--p-content-hover-background); font-weight: 600; }
.number { position: sticky; left: 0; z-index: 1; display: block; height: 100%; padding: 0 8px; background: var(--p-content-hover-background); color: var(--p-text-muted-color); line-height: 28px; text-align: right; }
.cell { position: absolute; top: 0; height: 100%; padding: 0 9px; overflow: hidden; border-right: 1px solid var(--p-content-border-color); line-height: 28px; text-overflow: ellipsis; white-space: nowrap; }
.numeric { text-align: right; }
.null { color: var(--p-text-muted-color); font-style: italic; opacity: 0.7; }
.cell[aria-selected='true'] { outline: 2px solid var(--p-primary-color); outline-offset: -2px; }
.handle { position: absolute; top: 0; right: 0; width: 6px; height: 100%; cursor: col-resize; touch-action: none; }
.handle:hover { background: var(--p-primary-color); }
.type { margin: 0 0 0.5rem; color: var(--p-text-muted-color); font-size: 0.85rem; }
.value { max-height: 60vh; margin: 0; overflow: auto; overflow-wrap: anywhere; white-space: pre-wrap; user-select: text; }
</style>
