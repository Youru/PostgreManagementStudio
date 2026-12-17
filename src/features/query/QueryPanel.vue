<script setup lang="ts">
import { computed, ref, shallowRef } from 'vue';
import Button from 'primevue/button';
import Splitter from 'primevue/splitter';
import SplitterPanel from 'primevue/splitterpanel';
import { locate, SqlEditor, statementsToRun, useDraft, type Problem } from '@/features/sql-editor';
import type { Schema } from '@/shared/api/bindings';
import { describeError } from '@/shared/api/errorMessages';
import ResultsPanel from './components/ResultsPanel.vue';
import { useQueryRunner } from './useQueryRunner';

const props = defineProps<{ connectionId: string; schemas: Schema[] }>();
const emit = defineEmits<{ schemaChanged: [] }>();

const draft = useDraft(props.connectionId);
const selection = ref({ start: 0, end: 0 });
const problem = shallowRef<Problem | null>(null);
const { outcomes, running, cancelling, cancelError, reconnected, run, cancel } = useQueryRunner(props.connectionId);

const empty = computed(() => draft.value.trim() === '');

async function execute() {
  const statements = statementsToRun(draft.value, selection.value);
  if (running.value || statements.length === 0) return;
  problem.value = null;
  await run(statements);
  showProblem();
  // ROLLBACK may undo what a previous CREATE had added to the tree.
  const affecting = ['create', 'alter', 'drop', 'rollback'];
  if (outcomes.value.some((o) => o.result && affecting.includes(o.statement.command))) emit('schemaChanged');
}

function showProblem() {
  const { statement, error } = outcomes.value.at(-1) ?? {};
  if (!statement || !error?.sql?.position) return;
  // The text may have been edited while the query was running.
  if (draft.value.slice(statement.start, statement.end) !== statement.text) return;
  problem.value = { ...locate(statement, error.sql.position), message: error.sql.message };
}

defineExpose({ running, cancel });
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
      <span v-if="cancelError" class="failure" role="alert">Annulation impossible. {{ describeError(cancelError) }}</span>
    </div>
    <Splitter layout="vertical" class="split">
      <SplitterPanel :size="50" :min-size="10" class="part">
        <SqlEditor
          v-model="draft"
          :schemas="schemas"
          :problem="problem"
          @select="selection = $event"
          @run="execute"
        />
      </SplitterPanel>
      <SplitterPanel :size="50" :min-size="10" class="part">
        <ResultsPanel :outcomes="outcomes" :running="running" :reconnected="reconnected" />
      </SplitterPanel>
    </Splitter>
  </div>
</template>

<style scoped>
.panel { display: flex; flex-direction: column; width: 100%; height: 100%; }
.toolbar { display: flex; flex-shrink: 0; align-items: center; gap: 0.75rem; padding: 0.5rem 0.75rem; border-bottom: 1px solid var(--p-content-border-color); }
.failure { color: var(--p-red-500); font-size: 0.85rem; }
.split { flex: 1; min-height: 0; border: 0; border-radius: 0; }
.part { min-width: 0; min-height: 0; overflow: hidden; }
</style>
