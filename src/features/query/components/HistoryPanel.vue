<script setup lang="ts">
import { computed, onMounted, ref, useTemplateRef } from 'vue';
import Button from 'primevue/button';
import Message from 'primevue/message';
import { useConfirm } from 'primevue/useconfirm';
import type { HistoryEntry } from '@/shared/api/bindings';
import type { AppError } from '@/shared/api/call';
import { describeError } from '@/shared/api/errorMessages';
import { formatDuration, groupByDay, searchEntries } from '../history';

const props = defineProps<{ entries: HistoryEntry[]; error: AppError | null; showDatabase: boolean }>();
const emit = defineEmits<{ open: [entry: HistoryEntry]; clear: []; close: [] }>();

const confirm = useConfirm();
const search = ref('');
const input = useTemplateRef<HTMLInputElement>('input');
onMounted(() => input.value?.focus());

const days = computed(() => groupByDay(searchEntries(props.entries, search.value), new Date()));

const icons = {
  succeeded: { icon: 'pi-check', label: 'Réussie' },
  failed: { icon: 'pi-times', label: 'En erreur' },
  cancelled: { icon: 'pi-ban', label: 'Annulée' },
};

const time = (entry: HistoryEntry) =>
  new Date(entry.executedAt).toLocaleTimeString('fr', { hour: '2-digit', minute: '2-digit' });

function details({ status, elapsedMs, rowCount }: HistoryEntry): string {
  const parts = [formatDuration(elapsedMs)];
  if (status === 'cancelled') parts.push('annulée');
  if (rowCount != null) parts.push(`${rowCount.toLocaleString('fr')} ${rowCount > 1 ? 'lignes' : 'ligne'}`);
  return parts.join(' · ');
}

function requestClear() {
  confirm.require({
    header: "Effacer l'historique",
    defaultFocus: 'reject',
    message: "Effacer toutes les requêtes de l'historique de cette connexion ? Les onglets ouverts ne changent pas.",
    acceptProps: { label: 'Effacer', severity: 'danger' },
    rejectProps: { label: 'Annuler', severity: 'secondary' },
    accept: () => emit('clear'),
  });
}
</script>

<template>
  <aside class="history" aria-label="Historique des requêtes">
    <header>
      <h2>Historique</h2>
      <Button
        icon="pi pi-trash"
        variant="text"
        size="small"
        severity="secondary"
        aria-label="Effacer l'historique"
        title="Effacer l'historique"
        :disabled="entries.length === 0"
        @click="requestClear"
      />
      <Button
        icon="pi pi-times"
        variant="text"
        size="small"
        severity="secondary"
        aria-label="Fermer l'historique"
        title="Fermer (Ctrl+Maj+H)"
        @click="emit('close')"
      />
    </header>
    <input
      ref="input"
      v-model="search"
      type="search"
      placeholder="Rechercher une requête"
      aria-label="Rechercher dans l'historique"
      spellcheck="false"
    />
    <Message v-if="error" severity="error" size="small">{{ describeError(error) }}</Message>
    <div class="list">
      <section v-for="day in days" :key="day.label">
        <h3>{{ day.label }}</h3>
        <button
          v-for="entry in day.entries"
          :key="entry.executedAt + entry.sql.slice(0, 50)"
          type="button"
          class="entry"
          :title="`Ouvrir dans un onglet\n\n${entry.sql.slice(0, 1000)}`"
          @click="emit('open', entry)"
        >
          <span class="sql">{{ entry.sql.slice(0, 300) }}</span>
          <span v-if="entry.error" class="error">{{ entry.error }}</span>
          <span class="meta">
            <i :class="['pi', icons[entry.status].icon, entry.status]" role="img" :aria-label="icons[entry.status].label" />
            <time :datetime="entry.executedAt">{{ time(entry) }}</time>
            <span>{{ details(entry) }}</span>
            <span v-if="showDatabase && entry.database" class="database"><i class="pi pi-database" aria-hidden="true" />{{ entry.database }}</span>
          </span>
        </button>
      </section>
      <p v-if="days.length === 0" class="empty">
        {{ entries.length > 0 ? 'Aucune requête ne correspond.' : 'Les requêtes exécutées apparaîtront ici.' }}
      </p>
    </div>
  </aside>
</template>

<style scoped>
.history { display: flex; flex-shrink: 0; flex-direction: column; gap: 0.5rem; width: min(21rem, 45%); padding: 0.5rem 0 0; border-left: 1px solid var(--p-content-border-color); }
header { display: flex; align-items: center; padding: 0 0.5rem 0 0.75rem; }
h2 { flex: 1; margin: 0; font-size: 0.95rem; }
input { margin: 0 0.75rem; padding: 0.4rem 0.6rem; border: 1px solid var(--p-content-border-color); border-radius: var(--p-border-radius-sm); background: var(--p-content-background); color: inherit; font: inherit; font-size: 0.85rem; }
input:focus-visible { outline: 2px solid var(--p-primary-color); outline-offset: -1px; }
.history > :deep(.p-message) { margin: 0 0.75rem; }
.list { flex: 1; min-height: 0; overflow-y: auto; }
h3 { position: sticky; top: 0; z-index: 1; margin: 0; padding: 0.35rem 0.75rem; background: var(--p-content-background); color: var(--p-text-muted-color); font-size: 0.75rem; font-weight: 600; }
h3::first-letter { text-transform: uppercase; }
.entry { display: flex; flex-direction: column; gap: 0.25rem; width: 100%; padding: 0.5rem 0.75rem; border: 0; border-bottom: 1px solid var(--p-content-border-color); background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; content-visibility: auto; contain-intrinsic-size: auto 4rem; }
.entry:hover { background: var(--p-content-hover-background); }
.entry:focus-visible { outline: 2px solid var(--p-primary-color); outline-offset: -2px; }
.sql { display: -webkit-box; overflow: hidden; font-family: Consolas, 'DejaVu Sans Mono', monospace; font-size: 0.8rem; overflow-wrap: anywhere; -webkit-box-orient: vertical; -webkit-line-clamp: 3; }
.error { overflow: hidden; color: var(--p-red-500); font-size: 0.75rem; text-overflow: ellipsis; white-space: nowrap; }
.meta { display: flex; align-items: center; gap: 0.5rem; color: var(--p-text-muted-color); font-size: 0.75rem; }
.meta .pi { font-size: 0.7rem; }
.database { display: flex; align-items: center; gap: 0.25rem; min-width: 0; margin-left: auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.succeeded { color: var(--p-green-500); }
.failed { color: var(--p-red-500); }
.cancelled { color: var(--p-orange-500); }
.empty { margin: 1.5rem 0.75rem; color: var(--p-text-muted-color); font-size: 0.85rem; text-align: center; }
</style>
