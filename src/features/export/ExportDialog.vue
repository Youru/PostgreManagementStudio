<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { save } from '@tauri-apps/plugin-dialog';
import Button from 'primevue/button';
import Checkbox from 'primevue/checkbox';
import Dialog from 'primevue/dialog';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Select from 'primevue/select';
import SelectButton from 'primevue/selectbutton';
import { commands, type ExportSummary } from '@/shared/api/bindings';
import { AppError, call, toAppError } from '@/shared/api/call';
import { describeError } from '@/shared/api/errorMessages';
import { formats, loadOptions, saveOptions, toFormat, type ExportRequest, type FormatName } from './exportOptions';

const props = defineProps<{ connectionId: string }>();
const request = defineModel<ExportRequest | null>('request', { required: true });

const options = ref(loadOptions());
const table = ref('');
const running = ref(false);
const cancelling = ref(false);
const rows = ref(0);
const error = ref<AppError | null>(null);
const done = ref<{ summary: ExportSummary; path: string } | null>(null);
let sessionId: string | null = null;

const formatOptions = (Object.keys(formats) as FormatName[]).map((value) => ({ value, label: formats[value].label }));
const separators = [
  { value: ';', label: 'Point-virgule ( ; )' },
  { value: ',', label: 'Virgule ( , )' },
  { value: '\t', label: 'Tabulation' },
];

watch(request, (value) => {
  if (!value) return;
  table.value = value.table;
  error.value = null;
  done.value = null;
});
watch(options, saveOptions, { deep: true });

const visible = computed({
  get: () => request.value !== null,
  set: (value) => {
    if (!value && !running.value) request.value = null;
  },
});
const count = (n: number) => `${n.toLocaleString('fr')} ${n > 1 ? 'lignes' : 'ligne'}`;

async function run() {
  const current = request.value;
  if (!current || running.value) return;
  const { extension, label } = formats[options.value.format];
  let path: string | null;
  try {
    path = await save({
      title: 'Exporter',
      defaultPath: `${current.fileName}.${extension}`,
      filters: [{ name: label, extensions: [extension] }],
    });
  } catch (e) {
    error.value = toAppError(e);
    return;
  }
  if (!path) return;

  const id = crypto.randomUUID();
  sessionId = id;
  running.value = true;
  cancelling.value = false;
  error.value = null;
  done.value = null;
  rows.value = 0;
  const timer = setInterval(async () => {
    rows.value = (await commands.transferProgress(id).catch(() => null)) ?? rows.value;
  }, 300);
  try {
    // A connection of its own: the tabs stay usable, and their transactions do not apply.
    await call(commands.openSession(id, props.connectionId, current.database));
    if (cancelling.value) throw new AppError('query.cancelled', 'cancelled while connecting');
    const format = toFormat(options.value, table.value.trim() || current.table);
    done.value = { summary: await call(commands.exportQuery(id, current.sql, format, path)), path };
  } catch (e) {
    error.value = toAppError(e);
  } finally {
    clearInterval(timer);
    running.value = false;
    sessionId = null;
    await call(commands.closeSession(id)).catch(() => {});
  }
}

async function cancel() {
  if (!running.value || cancelling.value) return;
  cancelling.value = true;
  if (sessionId) await call(commands.cancelTransfer(sessionId)).catch(() => {});
}

onBeforeUnmount(cancel);
</script>

<template>
  <Dialog
    v-model:visible="visible"
    modal
    header="Exporter"
    :closable="!running"
    :close-on-escape="!running"
    :style="{ width: 'min(34rem, 92vw)' }"
  >
    <div v-if="request" class="export">
      <p class="source" :title="request.sql.slice(0, 1000)">{{ request.database }} · {{ request.title }}</p>
      <SelectButton
        v-model="options.format"
        :options="formatOptions"
        option-label="label"
        option-value="value"
        :allow-empty="false"
        :disabled="running"
        aria-label="Format"
      />
      <template v-if="options.format === 'csv'">
        <div class="field">
          <label for="export-separator">Séparateur</label>
          <Select
            v-model="options.separator"
            input-id="export-separator"
            :options="separators"
            option-label="label"
            option-value="value"
            :disabled="running"
          />
        </div>
        <div class="check">
          <Checkbox v-model="options.bom" input-id="export-bom" binary :disabled="running" />
          <label for="export-bom">Ajouter un BOM UTF-8, pour qu'Excel lise bien les accents</label>
        </div>
      </template>
      <div v-else-if="options.format === 'sql'" class="field">
        <label for="export-table">Table des INSERT</label>
        <InputText id="export-table" v-model="table" spellcheck="false" :disabled="running" />
      </div>
      <p class="note">
        Toutes les lignes sont exportées, sans la limite de la grille. La requête est relancée en lecture seule sur une
        connexion séparée : les modifications non validées d'un onglet n'y figurent pas.
      </p>

      <Message v-if="running" severity="secondary" role="status">
        <i class="pi pi-spin pi-spinner" aria-hidden="true" />
        {{ cancelling ? 'Annulation…' : `Export en cours : ${count(rows)} écrites` }}
      </Message>
      <Message v-else-if="done" severity="success" role="status">
        {{ count(done.summary.rows) }} exportées en {{ (done.summary.elapsedMs / 1000).toLocaleString('fr') }} s
        <div class="path">{{ done.path }}</div>
      </Message>
      <Message v-else-if="error" :severity="error.code === 'query.cancelled' ? 'warn' : 'error'" role="alert">
        <template v-if="error.code === 'query.cancelled'">Export annulé. Aucun fichier n'a été écrit.</template>
        <template v-else-if="error.sql">{{ error.sql.message }}</template>
        <template v-else>
          {{ describeError(error) }}
          <div class="path">{{ error.message }}</div>
        </template>
      </Message>
    </div>
    <template #footer>
      <Button v-if="running" label="Annuler l'export" severity="danger" :loading="cancelling" @click="cancel" />
      <template v-else>
        <Button label="Fermer" severity="secondary" @click="visible = false" />
        <Button label="Choisir le fichier et exporter" icon="pi pi-download" @click="run" />
      </template>
    </template>
  </Dialog>
</template>

<style scoped>
.export { display: flex; flex-direction: column; gap: 1rem; }
.source { margin: 0; overflow: hidden; color: var(--p-text-muted-color); font-family: Consolas, 'DejaVu Sans Mono', monospace; font-size: 0.85rem; text-overflow: ellipsis; white-space: nowrap; }
.field { display: flex; flex-direction: column; gap: 0.35rem; }
.check { display: flex; align-items: center; gap: 0.5rem; }
.note { margin: 0; color: var(--p-text-muted-color); font-size: 0.8rem; }
.path { margin-top: 0.25rem; font-size: 0.8rem; overflow-wrap: anywhere; user-select: text; }
.pi-spinner { margin-right: 0.4rem; }
</style>
