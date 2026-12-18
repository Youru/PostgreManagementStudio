<script setup lang="ts">
import { inject, nextTick, onBeforeUnmount, onMounted, reactive, ref, useTemplateRef, watch } from 'vue';
import Button from 'primevue/button';
import ConfirmDialog from 'primevue/confirmdialog';
import { useConfirm } from 'primevue/useconfirm';
import { databasesKey } from '@/features/databases';
import { TablePanel } from '@/features/table';
import type { HistoryEntry } from '@/shared/api/bindings';
import HistoryPanel from './components/HistoryPanel.vue';
import QueryPanel from './components/QueryPanel.vue';
import { addTab, closeTab, openSql, openTable, reopenTab, shiftActive, updateTab, type QueryTab } from './tabs';
import { useHistory } from './useHistory';
import { useTabs } from './useTabs';

/** `currentDatabase` is the one of new tabs. */
const props = defineProps<{ connectionId: string; currentDatabase: string }>();

const confirm = useConfirm();
const state = useTabs(props.connectionId);
const { entries, error: historyError, load, record, clear } = useHistory(props.connectionId);
const historyShown = ref(false);
const databases = inject(databasesKey)!;
const databaseOf = (tab: QueryTab) => tab.database ?? databases.defaultName;
const sameDatabase = (database: string) => (tab: QueryTab) => databaseOf(tab) === database;
const bar = useTemplateRef<HTMLElement>('bar');
// Panels are created when first shown, then kept with their results and running queries.
const visited = reactive(new Set<string>());
const running = reactive(new Set<string>());
// Table tabs with changes not saved yet.
const dirty = reactive(new Set<string>());
const renaming = ref<{ id: string; title: string } | null>(null);

watch(
  () => state.value.activeId,
  async (id) => {
    visited.add(id);
    await nextTick();
    tabElement(id)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  },
  { immediate: true },
);

const tabElement = (id: string) => bar.value?.querySelector<HTMLElement>(`[data-tab="${id}"]`);
const add = () => (state.value = addTab(state.value, '', props.currentDatabase));
const openEntry = (entry: HistoryEntry) => {
  const database = entry.database ?? databases.defaultName;
  state.value = openSql(state.value, entry.sql, database, sameDatabase(database));
};
/** Shows the rows of a table of the database shown in the tree. */
function showTable(schema: string, relation: string) {
  state.value = openTable(state.value, { schema, relation }, props.currentDatabase, databaseOf);
}
defineExpose({ showTable });

const reopen = () => (state.value = reopenTab(state.value));
const activate = (id: string) => (state.value = { ...state.value, activeId: id });

function close(id: string) {
  state.value = closeTab(state.value, id);
  visited.delete(id);
  running.delete(id);
  dirty.delete(id);
}

function requestClose(tab: QueryTab) {
  if (dirty.has(tab.id)) {
    confirm.require({
      header: 'Modifications non enregistrées',
      defaultFocus: 'reject',
      message: `Fermer « ${tab.title} » et abandonner ses modifications ?`,
      acceptProps: { label: 'Fermer sans enregistrer', severity: 'danger' },
      rejectProps: { label: "Garder l'onglet", severity: 'secondary' },
      accept: () => close(tab.id),
    });
    return;
  }
  if (!running.has(tab.id)) return close(tab.id);
  confirm.require({
    header: 'Requête en cours',
    defaultFocus: 'reject',
    message: `Fermer « ${tab.title} » et annuler sa requête en cours ?`,
    acceptProps: { label: 'Fermer et annuler', severity: 'danger' },
    rejectProps: { label: "Garder l'onglet", severity: 'secondary' },
    accept: () => close(tab.id),
  });
}

function setRunning(id: string, value: boolean) {
  if (value) running.add(id);
  else running.delete(id);
}

async function startRename(tab: QueryTab) {
  renaming.value = { id: tab.id, title: tab.title };
  await nextTick();
  const input = bar.value?.querySelector('input');
  input?.focus();
  input?.select();
}

function endRename(save: boolean) {
  const change = renaming.value;
  if (!change) return;
  renaming.value = null;
  const title = change.title.trim();
  if (save && title) state.value = updateTab(state.value, change.id, { title });
  void nextTick(() => tabElement(change.id)?.focus());
}

function onTabKeydown(event: KeyboardEvent, tab: QueryTab, index: number) {
  if (event.target !== event.currentTarget || event.ctrlKey || event.altKey || event.metaKey) return;
  const { tabs } = state.value;
  const focus = (at: number) => tabElement(tabs[(at + tabs.length) % tabs.length]!.id)?.focus();
  const actions: Record<string, () => unknown> = {
    ArrowLeft: () => focus(index - 1),
    ArrowRight: () => focus(index + 1),
    Home: () => focus(0),
    End: () => focus(-1),
    Enter: () => activate(tab.id),
    ' ': () => activate(tab.id),
    F2: () => startRename(tab),
    Delete: () => requestClose(tab),
  };
  const action = actions[event.key];
  if (!action) return;
  event.preventDefault();
  action();
}

function onShortcut(event: KeyboardEvent) {
  if (!event.ctrlKey || event.altKey || event.metaKey) return;
  if (document.querySelector('[role=dialog], [role=alertdialog]')) return;
  const active = state.value.tabs.find((tab) => tab.id === state.value.activeId)!;
  const key = `${event.shiftKey ? 'shift+' : ''}${event.key.toLowerCase()}`;
  if (key === 't') add();
  else if (key === 'shift+t') reopen();
  else if (key === 'shift+h') historyShown.value = !historyShown.value;
  else if (key === 'w') requestClose(active);
  else if (key === 'tab') state.value = shiftActive(state.value, 1);
  else if (key === 'shift+tab') state.value = shiftActive(state.value, -1);
  else return;
  event.preventDefault();
  event.stopPropagation();
}

onMounted(load);
// Capturing, so that the editor does not handle these keys first.
onMounted(() => window.addEventListener('keydown', onShortcut, true));
onBeforeUnmount(() => window.removeEventListener('keydown', onShortcut, true));
</script>

<template>
  <div class="query-tabs">
    <div class="bar">
      <div ref="bar" class="tabs" role="tablist" aria-label="Onglets de requêtes">
        <div
          v-for="(tab, index) in state.tabs"
          :key="tab.id"
          class="tab"
          role="tab"
          :data-tab="tab.id"
          :aria-selected="tab.id === state.activeId"
          :aria-controls="`panel-${tab.id}`"
          :tabindex="tab.id === state.activeId ? 0 : -1"
          :title="`${tab.title}${databases.multiple ? ` · ${databaseOf(tab)}` : ''} (double-clic pour renommer)`"
          @click="activate(tab.id)"
          @dblclick="startRename(tab)"
          @mousedown.middle.prevent
          @auxclick.middle="requestClose(tab)"
          @keydown="onTabKeydown($event, tab, index)"
        >
          <i v-if="running.has(tab.id)" class="pi pi-spin pi-spinner" role="img" aria-label="Requête en cours" />
          <i v-else-if="tab.table" class="pi pi-table" role="img" aria-label="Table" />
          <input
            v-if="renaming?.id === tab.id"
            v-model="renaming.title"
            aria-label="Nom de l'onglet"
            maxlength="60"
            spellcheck="false"
            @click.stop
            @dblclick.stop
            @keydown.enter="endRename(true)"
            @keydown.esc="endRename(false)"
            @blur="endRename(true)"
          />
          <span v-else class="title">{{ tab.title }}<template v-if="dirty.has(tab.id)"> •</template></span>
          <span v-if="databases.multiple && renaming?.id !== tab.id" class="tab-database">{{ databaseOf(tab) }}</span>
          <button
            type="button"
            class="close"
            tabindex="-1"
            :aria-label="`Fermer ${tab.title}`"
            title="Fermer (Ctrl+W)"
            @click.stop="requestClose(tab)"
            @dblclick.stop
          >
            <i class="pi pi-times" aria-hidden="true" />
          </button>
        </div>
      </div>
      <Button
        icon="pi pi-plus"
        variant="text"
        size="small"
        severity="secondary"
        aria-label="Nouvel onglet"
        title="Nouvel onglet (Ctrl+T)"
        @click="add"
      />
      <Button
        v-if="state.closed.length > 0"
        icon="pi pi-undo"
        variant="text"
        size="small"
        severity="secondary"
        aria-label="Rouvrir l'onglet fermé"
        title="Rouvrir l'onglet fermé (Ctrl+Maj+T)"
        @click="reopen"
      />
      <Button
        class="history-toggle"
        icon="pi pi-history"
        label="Historique"
        variant="text"
        size="small"
        severity="secondary"
        title="Historique des requêtes (Ctrl+Maj+H)"
        :aria-expanded="historyShown"
        @click="historyShown = !historyShown"
      />
    </div>
    <div class="body">
      <template v-for="tab in state.tabs" :key="tab.id">
        <div
          v-if="visited.has(tab.id)"
          v-show="tab.id === state.activeId"
          :id="`panel-${tab.id}`"
          class="content"
          role="tabpanel"
          :aria-label="tab.title"
        >
          <TablePanel
            v-if="tab.table"
            :connection-id="connectionId"
            :database="databaseOf(tab)"
            :schema="tab.table.schema"
            :relation="tab.table.relation"
            :active="tab.id === state.activeId"
            @dirty="(value) => (value ? dirty.add(tab.id) : dirty.delete(tab.id))"
          />
          <QueryPanel
            v-else
            :key="databaseOf(tab)"
            :connection-id="connectionId"
            :database="databaseOf(tab)"
            :sql="tab.sql"
            :active="tab.id === state.activeId"
            :record="(execution) => record(execution, databaseOf(tab))"
            @update:sql="state = updateTab(state, tab.id, { sql: $event })"
            @update:database="state = updateTab(state, tab.id, { database: $event })"
            @running="setRunning(tab.id, $event)"
          />
        </div>
      </template>
      <HistoryPanel
        v-if="historyShown"
        :entries="entries"
        :error="historyError"
        :show-database="databases.multiple"
        @open="openEntry"
        @clear="clear"
        @close="historyShown = false"
      />
    </div>
    <ConfirmDialog :style="{ maxWidth: '28rem' }" />
  </div>
</template>

<style scoped>
.query-tabs { display: flex; flex-direction: column; width: 100%; height: 100%; }
.bar { display: flex; flex-shrink: 0; align-items: center; border-bottom: 1px solid var(--p-content-border-color); background: var(--p-content-hover-background); }
.bar > :deep(.p-button) { flex-shrink: 0; }
.tabs { display: flex; min-width: 0; overflow-x: auto; scrollbar-width: thin; }
.tab { display: flex; flex-shrink: 0; align-items: center; gap: 0.4rem; max-width: 14rem; padding: 0.45rem 0.4rem 0.45rem 0.8rem; border-right: 1px solid var(--p-content-border-color); border-bottom: 2px solid transparent; color: var(--p-text-muted-color); font-size: 0.85rem; cursor: pointer; user-select: none; }
.tab:hover { color: var(--p-text-color); }
.tab[aria-selected='true'] { border-bottom-color: var(--p-primary-color); background: var(--p-content-background); color: var(--p-text-color); }
.tab:focus-visible { outline: 2px solid var(--p-primary-color); outline-offset: -2px; }
.tab-database { max-width: 6rem; overflow: hidden; color: var(--p-text-muted-color); font-size: 0.75rem; text-overflow: ellipsis; white-space: nowrap; }
.title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tab input { width: 9rem; padding: 0 0.2rem; border: 1px solid var(--p-primary-color); border-radius: 2px; outline: none; background: var(--p-content-background); color: inherit; font: inherit; }
.pi-spinner, .tab .pi-table { flex-shrink: 0; font-size: 0.75rem; }
.close { display: grid; flex-shrink: 0; place-items: center; width: 1.3rem; height: 1.3rem; padding: 0; border: 0; border-radius: var(--p-border-radius-sm); background: none; color: inherit; cursor: pointer; opacity: 0.5; }
.close:hover { background: var(--p-content-border-color); opacity: 1; }
.close .pi { font-size: 0.65rem; }
.history-toggle { margin-left: auto; }
.body { display: flex; flex: 1; min-height: 0; }
.content { flex: 1; min-width: 0; }
</style>
