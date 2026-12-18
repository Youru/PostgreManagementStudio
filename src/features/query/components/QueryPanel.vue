<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import Button from 'primevue/button';
import Select from 'primevue/select';
import Splitter from 'primevue/splitter';
import SplitterPanel from 'primevue/splitterpanel';
import { databasesKey } from '@/features/databases';
import { locate, SqlEditor, statementsToRun, type Problem } from '@/features/sql-editor';
import { describeError } from '@/shared/api/errorMessages';
import { useQueryRunner, type Execution } from '../useQueryRunner';
import ResultsPanel from './ResultsPanel.vue';

const props = defineProps<{
  connectionId: string;
  /** Fixed for the life of the panel, which is recreated on another database. */
  database: string;
  active: boolean;
  /** Not an event: a query cancelled by closing the panel ends once it is gone. */
  record: (execution: Execution) => void;
}>();
const emit = defineEmits<{ running: [value: boolean]; 'update:database': [database: string] }>();
const sql = defineModel<string>('sql', { required: true });

const selection = ref({ start: 0, end: 0 });
const problem = shallowRef<Problem | null>(null);
const { outcomes, running, cancelling, cancelError, reconnected, run, cancel, dispose } = useQueryRunner(
  props.connectionId,
  crypto.randomUUID(),
  props.record,
  props.database,
);
const databases = inject(databasesKey)!;
const structure = computed(() => databases.schemaOf(props.database));
const schemas = computed(() => structure.value.schemas.value);

watch(running, (value) => emit('running', value));
// Nothing is left to show an error in; a session that could not be closed is already lost.
onBeforeUnmount(() => void dispose().catch(() => {}));

const empty = computed(() => sql.value.trim() === '');

async function execute() {
  const statements = statementsToRun(sql.value, selection.value);
  if (running.value || statements.length === 0) return;
  problem.value = null;
  await run(statements);
  showProblem();
  // The tree has its own session: it sees the changes of a transaction once committed.
  const affecting = ['create', 'alter', 'drop', 'commit', 'end'];
  if (outcomes.value.some((o) => o.result && affecting.includes(o.statement.command))) void structure.value.load();
}

function showProblem() {
  const { statement, error } = outcomes.value.at(-1) ?? {};
  if (!statement || !error?.sql?.position) return;
  // The text may have been edited while the query was running.
  if (sql.value.slice(statement.start, statement.end) !== statement.text) return;
  problem.value = { ...locate(statement, error.sql.position), message: error.sql.message };
}
</script>

<template>
  <div class="panel">
    <div class="toolbar">
      <Button
        v-if="!running"
        icon="pi pi-play"
        label="Exécuter"
        size="small"
        title="Exécuter la requête sous le curseur, ou la sélection (Ctrl+Entrée)"
        :disabled="empty"
        @click="execute"
      />
      <Button
        v-else
        icon="pi pi-stop"
        label="Annuler"
        size="small"
        severity="danger"
        :loading="cancelling"
        @click="cancel"
      />
      <Select
        v-if="databases.multiple"
        :model-value="database"
        :options="databases.names.value"
        filter
        size="small"
        class="database"
        aria-label="Base de données de l'onglet"
        :title="running ? 'Disponible une fois la requête terminée' : 'Base de données de l\'onglet. En changer ferme sa session : une transaction en cours est annulée.'"
        :disabled="running"
        @update:model-value="emit('update:database', $event)"
      >
        <template #value="{ value }">
          <span class="database-value"><i class="pi pi-database" aria-hidden="true" />{{ value }}</span>
        </template>
      </Select>
      <span v-if="cancelError" class="failure" role="alert">Annulation impossible. {{ describeError(cancelError) }}</span>
    </div>
    <Splitter layout="vertical" class="split">
      <SplitterPanel :size="50" :min-size="10" class="part">
        <SqlEditor
          v-model="sql"
          :active="active"
          :schemas="schemas"
          :problem="problem"
          @select="selection = $event"
          @run="execute"
        />
      </SplitterPanel>
      <SplitterPanel :size="50" :min-size="10" class="part">
        <ResultsPanel :outcomes="outcomes" :running="running" :reconnected="reconnected" :database="database" />
      </SplitterPanel>
    </Splitter>
  </div>
</template>

<style scoped>
.panel { display: flex; flex-direction: column; width: 100%; height: 100%; }
.toolbar { display: flex; flex-shrink: 0; align-items: center; gap: 0.75rem; padding: 0.5rem 0.75rem; border-bottom: 1px solid var(--p-content-border-color); }
.database { max-width: 16rem; margin-left: auto; }
.database-value { display: flex; align-items: center; gap: 0.4rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.database-value .pi { color: var(--p-text-muted-color); font-size: 0.75rem; }
.failure { color: var(--p-red-500); font-size: 0.85rem; }
.split { flex: 1; min-height: 0; border: 0; border-radius: 0; }
.part { min-width: 0; min-height: 0; overflow: hidden; }
</style>
