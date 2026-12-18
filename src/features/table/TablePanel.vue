<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue';
import Button from 'primevue/button';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Select from 'primevue/select';
import { exportKey, tableRequest } from '@/features/export';
import type { Filter, TableColumn } from '@/shared/api/bindings';
import { describeError } from '@/shared/api/errorMessages';
import {
  addRow,
  cellOf,
  isEdited,
  needsValue,
  nextSort,
  OPERATORS,
  removeNewRow,
  setCell,
  setNewCell,
  toggleDeleted,
  type CellText,
} from './tableEdits';
import { PAGE_SIZE, useTableData } from './useTableData';

// Mount a new instance for each table and database: the state below belongs to one of them.
const props = defineProps<{ connectionId: string; database: string; schema: string; relation: string; active: boolean }>();
const emit = defineEmits<{ dirty: [value: boolean] }>();

const MAX_SHOWN = 300;

const data = useTableData(props.connectionId, props.database, props.schema, props.relation);
const { page, filters, sort, offset, edits, pending, loading, saving, error } = data;
const requestExport = inject(exportKey, () => {});

/** A line of the grid: a new row (by position in the new rows) or a row of the page. */
type Line = { kind: 'new'; index: number } | { kind: 'row'; index: number };
interface Cell {
  line: number;
  column: number;
}

const grid = useTemplateRef<HTMLElement>('grid');
const active = ref<Cell | null>(null);
const editing = ref<(Cell & { text: string }) | null>(null);
const draftFilters = ref<Filter[]>([]);
const notice = ref('');

const columns = computed(() => page.value?.columns ?? []);
const editable = computed(() => page.value?.editable ?? false);
const lines = computed<Line[]>(() => [
  ...edits.value.inserted.map((_, index) => ({ kind: 'new' as const, index })),
  ...(page.value?.rows ?? []).map((_, index) => ({ kind: 'row' as const, index })),
]);
const dirty = computed(() => pending.value > 0);
const range = computed(() => {
  const count = page.value?.rows.length ?? 0;
  return count === 0 ? 'Aucune ligne' : `Lignes ${offset.value + 1} à ${offset.value + count}`;
});
const filtersChanged = computed(() => JSON.stringify(draftFilters.value) !== JSON.stringify(filters.value));

watch(dirty, (value) => emit('dirty', value));
onMounted(data.load);
onBeforeUnmount(() => void data.dispose());

function valueOf(line: Line, column: number): CellText {
  if (line.kind === 'new') return edits.value.inserted[line.index]?.[column];
  return cellOf(page.value!, edits.value, line.index, column);
}

function shown(value: CellText): string {
  if (value === undefined) return 'DEFAULT';
  return value === null ? 'NULL' : value.slice(0, MAX_SHOWN);
}

const changed = (line: Line, column: number) => line.kind === 'row' && isEdited(edits.value, line.index, column);
const deleted = (line: Line) => line.kind === 'row' && edits.value.deleted.includes(line.index);

/** Why a cell cannot be changed, or null. */
function lockOf(line: Line, column: TableColumn): string | null {
  if (!editable.value) return 'Lecture seule';
  if (column.generated) return 'Colonne calculée par le serveur';
  if (deleted(line)) return 'Ligne à supprimer';
  return null;
}

function set(line: Line, column: number, value: CellText) {
  if (line.kind === 'new') edits.value = setNewCell(edits.value, line.index, column, value);
  else if (value !== undefined) edits.value = setCell(page.value!, edits.value, line.index, column, value);
}

// --- Editing

async function startEdit(cell: Cell, text?: string) {
  const line = lines.value[cell.line];
  const column = columns.value[cell.column];
  if (!line || !column || lockOf(line, column)) return;
  active.value = cell;
  editing.value = { ...cell, text: text ?? valueOf(line, cell.column) ?? '' };
  await nextTick();
  const input = grid.value?.querySelector<HTMLTextAreaElement>('textarea');
  input?.focus();
  if (text === undefined) input?.select();
}

function endEdit(save: boolean, move?: 'down' | 'right' | 'left') {
  const change = editing.value;
  if (!change) return;
  editing.value = null;
  const line = lines.value[change.line];
  const before = line && valueOf(line, change.column);
  // Opening a cell left to its default and typing nothing keeps the default.
  const kept = before === undefined && change.text === '';
  if (save && line && !kept && before !== change.text) set(line, change.column, change.text);
  if (move) moveActive(move === 'down' ? 1 : 0, move === 'right' ? 1 : move === 'left' ? -1 : 0);
  // Like a spreadsheet, Tab goes on typing in the next cell.
  if ((move === 'right' || move === 'left') && active.value && active.value.column !== change.column) void startEdit(active.value);
  else void nextTick(() => grid.value?.focus());
}

// A removed editor loses the focus too: only the one being edited may end the editing.
function onEditorBlur(line: number, column: number) {
  if (editing.value?.line === line && editing.value.column === column) endEdit(true);
}

function onEditorKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') endEdit(false);
  else if (event.key === 'Enter' && !event.shiftKey) endEdit(true, 'down');
  else if (event.key === 'Tab') endEdit(true, event.shiftKey ? 'left' : 'right');
  else return;
  event.preventDefault();
  event.stopPropagation();
}

function setActive(value: CellText) {
  const cell = active.value;
  const line = cell && lines.value[cell.line];
  const column = cell && columns.value[cell.column];
  if (!cell || !line || !column || lockOf(line, column)) return;
  if (value === null && !column.nullable) {
    notice.value = `La colonne ${column.name} n'accepte pas NULL.`;
    return;
  }
  set(line, cell.column, value);
}

// --- Rows

function add() {
  edits.value = addRow(edits.value);
  void nextTick(() => {
    grid.value?.scrollTo({ top: 0 });
    const first = columns.value.findIndex((column) => !column.generated && !column.hasDefault);
    void startEdit({ line: 0, column: Math.max(0, first) });
  });
}

function removeActiveRow() {
  const line = active.value && lines.value[active.value.line];
  if (!line || !editable.value) return;
  if (line.kind === 'new') edits.value = removeNewRow(edits.value, line.index);
  else edits.value = toggleDeleted(edits.value, line.index);
}

// --- Navigation

function moveActive(rows: number, cols: number) {
  const from = active.value ?? { line: 0, column: 0 };
  const clamp = (value: number, count: number) => Math.min(Math.max(value, 0), count - 1);
  active.value = { line: clamp(from.line + rows, lines.value.length), column: clamp(from.column + cols, columns.value.length) };
  void nextTick(() => grid.value?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' }));
}

function onGridKeydown(event: KeyboardEvent) {
  if (editing.value || lines.value.length === 0 || event.altKey) return;
  const ctrl = event.ctrlKey || event.metaKey;
  const moves: Record<string, [number, number]> = {
    ArrowUp: [-1, 0],
    ArrowDown: [1, 0],
    ArrowLeft: [0, -1],
    ArrowRight: [0, 1],
    PageUp: [-10, 0],
    PageDown: [10, 0],
  };
  const move = moves[event.key];
  if (move && !ctrl) {
    event.preventDefault();
    if (!active.value) active.value = { line: 0, column: 0 };
    else moveActive(...move);
    return;
  }
  const cell = active.value;
  if (!cell) return;
  if (event.key === 'Enter' || event.key === 'F2') void startEdit(cell);
  else if (event.key === 'Delete' && ctrl) removeActiveRow();
  else if (event.key === 'Delete') setActive(null);
  else if (event.key.length === 1 && !ctrl) void startEdit(cell, event.key);
  else return;
  event.preventDefault();
}

function onPanelKeydown(event: KeyboardEvent) {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
    event.preventDefault();
    if (editing.value) endEdit(true);
    void save();
  }
}

// --- Loading and saving

async function reload() {
  active.value = null;
  editing.value = null;
  await data.load();
}

function applyFilters() {
  filters.value = draftFilters.value.filter((filter) => filter.column && (!needsValue(filter.operator) || filter.value !== ''));
  draftFilters.value = filters.value.map((filter) => ({ ...filter }));
  offset.value = 0;
  void reload();
}

function addFilter() {
  const column = columns.value[active.value?.column ?? 0]?.name ?? '';
  draftFilters.value = [...draftFilters.value, { column, operator: 'contains', value: '' }];
  void nextTick(() => [...document.querySelectorAll<HTMLInputElement>('.filters input')].at(-1)?.focus());
}

function removeFilter(index: number) {
  draftFilters.value = draftFilters.value.filter((_, i) => i !== index);
  if (filters.value.length > draftFilters.value.length) applyFilters();
}

function sortBy(column: string) {
  if (dirty.value) return;
  sort.value = nextSort(sort.value, column);
  offset.value = 0;
  void reload();
}

function turnPage(step: 1 | -1) {
  offset.value = Math.max(0, offset.value + step * PAGE_SIZE);
  void reload();
}

async function save() {
  const count = await data.save();
  if (count === null) return;
  active.value = null;
  notice.value = `${count} ligne${count > 1 ? 's' : ''} modifiée${count > 1 ? 's' : ''}.`;
}

function discard() {
  editing.value = null;
  data.discard();
}

watch(
  () => props.active,
  (value) => value && void nextTick(() => grid.value?.focus({ preventScroll: true })),
);
const blockedTitle = 'Enregistrez ou annulez les modifications d\'abord';
</script>

<template>
  <div class="table-panel" @keydown="onPanelKeydown">
    <div class="toolbar">
      <span class="name" :title="`${database} · ${schema}.${relation}`"><i class="pi pi-table" aria-hidden="true" />{{ schema }}.{{ relation }}</span>
      <Button icon="pi pi-filter" label="Filtre" size="small" severity="secondary" variant="text" @click="addFilter" />
      <template v-if="editable">
        <Button icon="pi pi-plus" label="Ligne" size="small" severity="secondary" variant="text" title="Ajouter une ligne" @click="add" />
        <Button
          icon="pi pi-trash"
          size="small"
          severity="secondary"
          variant="text"
          aria-label="Supprimer la ligne"
          title="Supprimer la ligne, ou la garder (Ctrl+Suppr)"
          :disabled="!active"
          @click="removeActiveRow"
        />
        <Button
          label="NULL"
          size="small"
          severity="secondary"
          variant="text"
          title="Mettre la cellule à NULL (Suppr)"
          :disabled="!active"
          @click="setActive(null)"
        />
        <Button
          v-if="active && lines[active.line]?.kind === 'new'"
          label="DEFAULT"
          size="small"
          severity="secondary"
          variant="text"
          title="Laisser le serveur remplir la cellule"
          @click="setActive(undefined)"
        />
      </template>
      <span class="spacer" />
      <template v-if="dirty">
        <span class="pending">{{ pending }} modification{{ pending > 1 ? 's' : '' }}</span>
        <Button label="Annuler" size="small" severity="secondary" variant="outlined" :disabled="saving" @click="discard" />
        <Button icon="pi pi-check" label="Enregistrer" size="small" title="Enregistrer (Ctrl+S)" :loading="saving" @click="save" />
      </template>
      <Button
        v-else
        icon="pi pi-download"
        size="small"
        severity="secondary"
        variant="text"
        aria-label="Exporter la table"
        title="Exporter toutes les lignes de la table"
        @click="requestExport(tableRequest(database, schema, relation))"
      />
      <Button
        icon="pi pi-refresh"
        size="small"
        severity="secondary"
        variant="text"
        aria-label="Recharger"
        :title="dirty ? blockedTitle : 'Recharger'"
        :disabled="dirty"
        :loading="loading"
        @click="reload"
      />
    </div>
    <div v-if="draftFilters.length > 0" class="filters" @keydown.enter="!dirty && applyFilters()">
      <div v-for="(filter, index) in draftFilters" :key="index" class="filter">
        <Select v-model="filter.column" :options="columns.map((c) => c.name)" filter size="small" aria-label="Colonne" class="column" />
        <Select v-model="filter.operator" :options="OPERATORS" option-label="label" option-value="value" size="small" aria-label="Opérateur" class="operator" />
        <InputText v-if="needsValue(filter.operator)" v-model="filter.value" size="small" aria-label="Valeur" placeholder="Valeur" class="value" />
        <Button icon="pi pi-times" size="small" severity="secondary" variant="text" aria-label="Retirer le filtre" @click="removeFilter(index)" />
      </div>
      <Button
        label="Appliquer"
        size="small"
        :disabled="dirty || !filtersChanged"
        :title="dirty ? blockedTitle : 'Appliquer les filtres (Entrée)'"
        @click="applyFilters"
      />
    </div>
    <Message v-if="page && !editable" severity="secondary" size="small" class="banner">
      Lecture seule : seules les tables avec une clé primaire peuvent être modifiées.
    </Message>
    <Message v-if="error" severity="error" size="small" class="banner" closable @close="error = null">
      {{ describeError(error) }}
      <div v-if="error.sql" class="detail">{{ error.sql.message }}<template v-if="error.sql.detail"> — {{ error.sql.detail }}</template></div>
    </Message>
    <Message v-if="notice" severity="success" size="small" class="banner" closable :life="4000" @close="notice = ''">{{ notice }}</Message>
    <div
      ref="grid"
      class="grid"
      role="grid"
      tabindex="0"
      :aria-label="`Lignes de ${relation}`"
      :aria-busy="loading"
      @keydown="onGridKeydown"
    >
      <table v-if="page">
        <thead>
          <tr>
            <th class="number" />
            <th
              v-for="column in columns"
              :key="column.name"
              :aria-sort="sort?.column === column.name ? (sort.descending ? 'descending' : 'ascending') : undefined"
              :title="dirty ? blockedTitle : `${column.dataType}${column.nullable ? '' : ' · non nul'} — cliquer pour trier`"
              @click="sortBy(column.name)"
            >
              <i v-if="column.primaryKey" class="pi pi-key" aria-label="Clé primaire" />
              {{ column.name }}
              <i v-if="sort?.column === column.name" class="pi" :class="sort.descending ? 'pi-arrow-down' : 'pi-arrow-up'" aria-hidden="true" />
            </th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(line, lineIndex) in lines" :key="`${line.kind}${line.index}`" :class="{ new: line.kind === 'new', deleted: deleted(line) }">
            <td class="number">{{ line.kind === 'new' ? '+' : offset + line.index + 1 }}</td>
            <td
              v-for="(column, columnIndex) in columns"
              :key="column.name"
              role="gridcell"
              :aria-selected="active?.line === lineIndex && active.column === columnIndex"
              :class="{
                changed: changed(line, columnIndex),
                null: valueOf(line, columnIndex) == null,
                locked: !!lockOf(line, column),
              }"
              :title="lockOf(line, column) ?? undefined"
              @mousedown="active = { line: lineIndex, column: columnIndex }"
              @dblclick="startEdit({ line: lineIndex, column: columnIndex })"
            >
              <textarea
                v-if="editing?.line === lineIndex && editing.column === columnIndex"
                v-model="editing.text"
                rows="1"
                spellcheck="false"
                :aria-label="`Valeur de ${column.name}`"
                @keydown="onEditorKeydown"
                @blur="onEditorBlur(lineIndex, columnIndex)"
                @mousedown.stop
              />
              <template v-else>{{ shown(valueOf(line, columnIndex)) }}</template>
            </td>
          </tr>
        </tbody>
      </table>
      <p v-if="page && lines.length === 0" class="empty">{{ filters.length > 0 ? 'Aucune ligne ne correspond aux filtres.' : 'La table est vide.' }}</p>
    </div>
    <div class="footer">
      <span>{{ range }}</span>
      <Button
        icon="pi pi-chevron-left"
        size="small"
        severity="secondary"
        variant="text"
        aria-label="Page précédente"
        :title="dirty ? blockedTitle : 'Page précédente'"
        :disabled="dirty || offset === 0 || loading"
        @click="turnPage(-1)"
      />
      <Button
        icon="pi pi-chevron-right"
        size="small"
        severity="secondary"
        variant="text"
        aria-label="Page suivante"
        :title="dirty ? blockedTitle : 'Page suivante'"
        :disabled="dirty || !page?.hasMore || loading"
        @click="turnPage(1)"
      />
      <span class="hint">Double-clic ou Entrée pour modifier · Suppr met à NULL · Ctrl+S enregistre</span>
    </div>
  </div>
</template>

<style scoped>
.table-panel { display: flex; flex-direction: column; height: 100%; min-width: 0; }
.toolbar { display: flex; flex-shrink: 0; align-items: center; gap: 0.25rem; padding: 0.4rem 0.6rem; border-bottom: 1px solid var(--p-content-border-color); }
.name { display: flex; align-items: center; gap: 0.4rem; margin-right: 0.5rem; overflow: hidden; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
.name .pi { color: var(--p-text-muted-color); font-size: 0.8rem; }
.spacer { flex: 1; }
.pending { margin-right: 0.25rem; color: var(--p-text-muted-color); font-size: 0.85rem; }
.filters { display: flex; flex-shrink: 0; flex-wrap: wrap; align-items: center; gap: 0.5rem 1rem; padding: 0.4rem 0.6rem; border-bottom: 1px solid var(--p-content-border-color); }
.filter { display: flex; align-items: center; gap: 0.25rem; }
.filter .column { width: 11rem; }
.filter .operator { width: 9rem; }
.filter .value { width: 10rem; }
.banner { margin: 0.4rem 0.6rem 0; }
.detail { margin-top: 0.25rem; font-size: 0.85em; overflow-wrap: anywhere; }
.grid { flex: 1; min-height: 0; overflow: auto; outline: none; font-family: Consolas, 'DejaVu Sans Mono', monospace; font-size: 13px; }
table { border-collapse: separate; border-spacing: 0; }
th, td { max-width: 24rem; height: 28px; padding: 0 9px; overflow: hidden; border-right: 1px solid var(--p-content-border-color); border-bottom: 1px solid var(--p-content-border-color); text-align: left; text-overflow: ellipsis; white-space: nowrap; }
th { position: sticky; top: 0; z-index: 2; background: var(--p-content-hover-background); cursor: pointer; user-select: none; }
th .pi { font-size: 0.7rem; }
th .pi-key { color: var(--p-primary-color); }
.number { position: sticky; left: 0; z-index: 1; min-width: 3rem; background: var(--p-content-hover-background); color: var(--p-text-muted-color); text-align: right; user-select: none; }
th.number { z-index: 3; }
td { cursor: default; }
.null { color: var(--p-text-muted-color); font-style: italic; }
.locked { color: var(--p-text-muted-color); }
.changed { background: color-mix(in srgb, var(--p-yellow-400) 30%, transparent); }
tr.new td:not(.number) { background: color-mix(in srgb, var(--p-green-400) 18%, transparent); }
tr.deleted td:not(.number) { background: color-mix(in srgb, var(--p-red-400) 18%, transparent); text-decoration: line-through; }
td[aria-selected='true'] { outline: 2px solid var(--p-primary-color); outline-offset: -2px; }
td:has(textarea) { padding: 0; overflow: visible; }
textarea { display: block; width: 100%; min-width: 8rem; height: 28px; padding: 5px 8px; border: 2px solid var(--p-primary-color); outline: none; background: var(--p-content-background); color: inherit; font: inherit; resize: none; }
.empty { margin: 1rem; color: var(--p-text-muted-color); font-family: var(--p-font-family, sans-serif); }
.footer { display: flex; flex-shrink: 0; align-items: center; gap: 0.25rem; padding: 0.2rem 0.6rem; border-top: 1px solid var(--p-content-border-color); color: var(--p-text-muted-color); font-size: 0.85rem; }
.footer .hint { margin-left: auto; font-size: 0.8rem; }
</style>
