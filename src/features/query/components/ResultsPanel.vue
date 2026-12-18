<script setup lang="ts">
import { computed, inject, ref, watch } from 'vue';
import Button from 'primevue/button';
import Message from 'primevue/message';
import ProgressSpinner from 'primevue/progressspinner';
import { exportKey, queryRequest } from '@/features/export';
import { describeError } from '@/shared/api/errorMessages';
import type { Outcome } from '../useQueryRunner';
import ResultGrid from './ResultGrid.vue';

const props = defineProps<{ outcomes: Outcome[]; running: boolean; reconnected: boolean; database: string }>();

const requestExport = inject(exportKey, null);
const selected = ref(0);
// The last statement is the one that matters: the final result, or the failure.
watch(
  () => props.outcomes,
  (outcomes) => (selected.value = Math.max(0, outcomes.length - 1)),
);
const outcome = computed(() => props.outcomes[selected.value]);

const count = (n: number, singular: string, plural: string) => `${n.toLocaleString('fr')} ${n > 1 ? plural : singular}`;

function summary({ statement, result, error }: Outcome): string {
  if (error) return error.code === 'query.cancelled' ? 'Annulée' : 'Erreur';
  if (result.columns.length > 0) {
    const rows = count(result.rows.length, 'ligne', 'lignes');
    return result.truncated ? `${rows} affichées, il y en a davantage` : rows;
  }
  const changes = ['insert', 'update', 'delete', 'merge', 'with', 'copy'].includes(statement.command);
  return changes ? count(result.rowCount, 'ligne modifiée', 'lignes modifiées') : 'Commande exécutée';
}

const shorten = (text: string) => text.replace(/\s+/g, ' ').slice(0, 40);
</script>

<template>
  <div class="results">
    <Message v-if="reconnected" severity="warn" size="small">
      La connexion avait été perdue et vient d'être rouverte. Une transaction en cours aurait été annulée.
    </Message>
    <nav v-if="outcomes.length > 1" aria-label="Requêtes exécutées">
      <button
        v-for="(item, index) in outcomes"
        :key="index"
        type="button"
        :class="{ failed: item.error }"
        :aria-current="index === selected"
        :title="item.statement.text.slice(0, 1000)"
        @click="selected = index"
      >
        {{ index + 1 }}. {{ shorten(item.statement.text) }}
      </button>
    </nav>
    <div v-if="running" class="center">
      <ProgressSpinner class="spinner" aria-hidden="true" />
      <p role="status">Exécution en cours…</p>
    </div>
    <template v-else-if="outcome">
      <Message
        v-if="outcome.error"
        :severity="outcome.error.code === 'query.cancelled' ? 'warn' : 'error'"
        class="error"
      >
        <template v-if="outcome.error.sql">
          <strong>{{ outcome.error.sql.message }}</strong>
          <p v-if="outcome.error.sql.detail">{{ outcome.error.sql.detail }}</p>
          <p v-if="outcome.error.sql.hint">Conseil : {{ outcome.error.sql.hint }}</p>
          <p class="state">Code PostgreSQL : {{ outcome.error.sql.sqlState }}</p>
        </template>
        <template v-else>
          <strong>{{ describeError(outcome.error) }}</strong>
          <p>{{ outcome.error.message }}</p>
        </template>
      </Message>
      <ResultGrid v-else-if="outcome.result.columns.length > 0" :key="selected" class="grid" :result="outcome.result" />
      <p v-else class="center">{{ summary(outcome) }}</p>
      <footer v-if="outcome.result" role="status">
        <span :class="{ truncated: outcome.result.truncated }">{{ summary(outcome) }}</span>
        <span>{{ outcome.result.elapsedMs.toLocaleString('fr') }} ms</span>
        <Button
          v-if="requestExport && outcome.result.columns.length > 0"
          class="export"
          icon="pi pi-download"
          label="Exporter"
          variant="text"
          size="small"
          severity="secondary"
          title="Exporter toutes les lignes en CSV, JSON ou SQL"
          @click="requestExport(queryRequest(database, outcome.statement.text))"
        />
      </footer>
    </template>
    <p v-else class="center">Ctrl+Entrée exécute la requête sous le curseur, ou la sélection.</p>
  </div>
</template>

<style scoped>
.results { display: flex; flex-direction: column; width: 100%; height: 100%; min-height: 0; }
nav { display: flex; flex-shrink: 0; overflow-x: auto; border-bottom: 1px solid var(--p-content-border-color); }
nav button { flex-shrink: 0; padding: 0.4rem 0.75rem; border: 0; border-bottom: 2px solid transparent; background: none; color: var(--p-text-muted-color); font: inherit; font-size: 0.8rem; cursor: pointer; }
nav button[aria-current='true'] { border-color: var(--p-primary-color); color: var(--p-text-color); }
nav button.failed { color: var(--p-red-500); }
nav button:focus-visible { outline: 2px solid var(--p-primary-color); outline-offset: -2px; }
.grid { flex: 1; min-height: 0; }
.center { display: flex; flex: 1; flex-direction: column; align-items: center; justify-content: center; margin: 0; color: var(--p-text-muted-color); }
.spinner { width: 2rem; height: 2rem; }
.error { margin: 0.75rem; overflow-wrap: anywhere; user-select: text; }
.error p { margin: 0.35rem 0 0; }
.state { font-size: 0.8rem; opacity: 0.8; }
footer { display: flex; flex-shrink: 0; align-items: center; gap: 1.5rem; padding: 0.3rem 0.75rem; border-top: 1px solid var(--p-content-border-color); color: var(--p-text-muted-color); font-size: 0.8rem; }
.export { margin: -0.3rem 0 -0.3rem auto; padding-block: 0.15rem; font-size: 0.8rem; }
.truncated { color: var(--p-orange-500); }
</style>
