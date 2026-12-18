<script setup lang="ts">
import { computed, ref, useTemplateRef, watch } from 'vue';
import InputText from 'primevue/inputtext';
import VirtualScroller from 'primevue/virtualscroller';
import { canImport } from '@/features/import';
import type { Relation, RelationKind, Schema } from '@/shared/api/bindings';
import { filterSchemas, initiallyExpanded, moveForKey, rowKey, visibleRows, type TreeRow } from '../schemaTree';

const props = defineProps<{ schemas: Schema[] }>();
const emit = defineEmits<{
  export: [schema: string, relation: string];
  import: [schema: string, relation: Relation];
  open: [schema: string, relation: string];
}>();

// PrimeVue's Tree renders every node, which freezes the window for seconds on schemas
// with thousands of tables. Only the lines on screen are rendered here.
const ROW_HEIGHT = 26;

const kinds: Record<RelationKind, { icon: string; label: string }> = {
  table: { icon: 'pi-table', label: 'Table' },
  'partitioned-table': { icon: 'pi-clone', label: 'Table partitionnée' },
  'foreign-table': { icon: 'pi-external-link', label: 'Table externe' },
  view: { icon: 'pi-eye', label: 'Vue' },
  'materialized-view': { icon: 'pi-bolt', label: 'Vue matérialisée' },
};

const filter = ref('');
const expanded = ref(initiallyExpanded(props.schemas));
// Separate from `expanded`, so clearing the filter brings the previous state back.
const expandedWhileFiltering = ref(new Set<string>());
const activeKey = ref<string | null>(null);
const list = useTemplateRef<HTMLElement>('list');

const filtering = computed(() => filter.value.trim() !== '');
const filtered = computed(() => filterSchemas(props.schemas, filter.value));
const rows = computed(() =>
  visibleRows(filtered.value, filtering.value ? expandedWhileFiltering.value : expanded.value),
);
const activeIndex = computed(() => rows.value.findIndex((row) => row.key === activeKey.value));

watch(filter, () => {
  expandedWhileFiltering.value = new Set(filtered.value.map((schema) => rowKey(schema.name)));
});

function activate(row: TreeRow) {
  activeKey.value = row.key;
  if (!row.expandable) return;
  const keys = filtering.value ? expandedWhileFiltering.value : expanded.value;
  if (!keys.delete(row.key)) keys.add(row.key);
}

function onKeydown(event: KeyboardEvent) {
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  const active = rows.value[activeIndex.value];
  if (event.key === 'e' && active?.type === 'relation') {
    event.preventDefault();
    emit('export', active.schemaName, active.relation.name);
    return;
  }
  if (event.key === 'o' && active?.type === 'relation') {
    event.preventDefault();
    emit('open', active.schemaName, active.relation.name);
    return;
  }
  if (event.key === 'i' && active?.type === 'relation' && canImport(active.relation)) {
    event.preventDefault();
    emit('import', active.schemaName, active.relation);
    return;
  }
  const move = moveForKey(event.key, rows.value, activeIndex.value);
  if (!move) return;
  event.preventDefault();
  const index = 'focus' in move ? move.focus : move.toggle;
  const row = rows.value[index];
  if (!row) return;
  if ('toggle' in move) activate(row);
  activeKey.value = row.key;
  scrollTo(index);
}

function scrollTo(index: number) {
  const viewport = list.value?.querySelector('.p-virtualscroller');
  if (!viewport) return;
  const top = index * ROW_HEIGHT;
  if (top < viewport.scrollTop) viewport.scrollTop = top;
  else if (top + ROW_HEIGHT > viewport.scrollTop + viewport.clientHeight) {
    viewport.scrollTop = top + ROW_HEIGHT - viewport.clientHeight;
  }
}
</script>

<template>
  <div class="schema-tree">
    <InputText
      v-model="filter"
      type="search"
      size="small"
      placeholder="Filtrer les tables"
      aria-label="Filtrer les tables"
      spellcheck="false"
      fluid
    />
    <p v-if="rows.length === 0" class="empty">
      {{ filtering ? 'Aucune table ne correspond.' : 'Cette base ne contient aucun schéma.' }}
    </p>
    <div
      v-else
      ref="list"
      class="list"
      role="tree"
      tabindex="0"
      aria-label="Structure de la base"
      :aria-activedescendant="activeKey ?? undefined"
      @keydown="onKeydown"
    >
      <VirtualScroller :items="rows" :item-size="ROW_HEIGHT" scroll-height="100%" :tabindex="-1">
        <template #item="{ item: row }: { item: TreeRow }">
          <div
            :id="row.key"
            :key="row.key"
            class="row"
            :class="{ active: row.key === activeKey }"
            :style="{ height: `${ROW_HEIGHT}px`, paddingLeft: `${(row.level - 1) * 16}px` }"
            role="treeitem"
            :aria-level="row.level"
            :aria-expanded="row.expandable ? row.expanded : undefined"
            @click="activate(row)"
            @dblclick="row.type === 'relation' && emit('open', row.schemaName, row.relation.name)"
          >
            <i
              class="pi chevron"
              :class="row.expandable && (row.expanded ? 'pi-chevron-down' : 'pi-chevron-right')"
              aria-hidden="true"
            />
            <i v-if="row.type === 'schema'" class="pi pi-folder" aria-hidden="true" />
            <i
              v-else-if="row.type === 'relation'"
              class="pi"
              :class="kinds[row.relation.kind].icon"
              role="img"
              :title="kinds[row.relation.kind].label"
              :aria-label="kinds[row.relation.kind].label"
            />
            <i
              v-else-if="row.column.primaryKey"
              class="pi pi-key"
              role="img"
              title="Clé primaire"
              aria-label="Clé primaire"
            />
            <span class="name" :title="row.label">{{ row.label }}</span>
            <span v-if="row.type === 'schema'" class="hint">{{ row.schema.relations.length }}</span>
            <span v-else-if="row.type === 'column'" class="hint" :title="row.column.dataType">
              {{ row.column.dataType }}<template v-if="!row.column.nullable"> · non nul</template>
            </span>
            <button
              v-if="row.type === 'relation'"
              type="button"
              class="action"
              tabindex="-1"
              :aria-label="`Ouvrir ${row.label}`"
              title="Ouvrir les lignes (O ou double-clic)"
              @click.stop="emit('open', row.schemaName, row.relation.name)"
            >
              <i class="pi pi-table" aria-hidden="true" />
            </button>
            <button
              v-if="row.type === 'relation' && canImport(row.relation)"
              type="button"
              class="action"
              tabindex="-1"
              :aria-label="`Importer dans ${row.label}`"
              title="Importer un fichier CSV ou JSON (I)"
              @click.stop="emit('import', row.schemaName, row.relation)"
            >
              <i class="pi pi-upload" aria-hidden="true" />
            </button>
            <button
              v-if="row.type === 'relation'"
              type="button"
              class="action export"
              tabindex="-1"
              :aria-label="`Exporter ${row.label}`"
              title="Exporter les lignes (E)"
              @click.stop="emit('export', row.schemaName, row.relation.name)"
            >
              <i class="pi pi-download" aria-hidden="true" />
            </button>
          </div>
        </template>
      </VirtualScroller>
    </div>
  </div>
</template>

<style scoped>
.schema-tree { display: flex; flex-direction: column; gap: 0.5rem; min-height: 0; }
.empty { margin: 0.5rem; color: var(--p-text-muted-color); font-size: 0.9rem; }
.list { flex: 1; min-height: 0; outline: none; font-size: 0.9rem; user-select: none; }
/* Rows fill the panel instead of growing with their text, which is cut with an ellipsis. */
.list :deep(.p-virtualscroller-content) { width: 100%; min-width: 0; }
.row { display: flex; align-items: center; gap: 0.4rem; padding-right: 0.25rem; border-radius: var(--p-border-radius-sm); cursor: pointer; }
.row:hover { background: var(--p-content-hover-background); }
.row.active { background: var(--p-highlight-background); }
.list:focus-visible .row.active { outline: 2px solid var(--p-primary-color); outline-offset: -2px; }
.row .pi { flex-shrink: 0; font-size: 0.8rem; color: var(--p-text-muted-color); }
.row .chevron { width: 1rem; font-size: 0.65rem; text-align: center; }
.row .pi-key { color: var(--p-primary-color); }
.name, .hint { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.action { display: none; flex-shrink: 0; padding: 0 0.3rem; border: 0; border-radius: var(--p-border-radius-sm); background: none; color: inherit; cursor: pointer; }
.action:first-of-type { margin-left: auto; }
.row:hover .action, .row.active .action { display: block; }
.action:hover { background: var(--p-content-border-color); }
.hint { flex: 0 1000 auto; min-width: 3rem; color: var(--p-text-muted-color); font-size: 0.8em; }
</style>
