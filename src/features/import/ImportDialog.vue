<script setup lang="ts">
import { computed, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import { open } from '@tauri-apps/plugin-dialog';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import Message from 'primevue/message';
import Select from 'primevue/select';
import { commands, type ImportPreview, type RowFormat } from '@/shared/api/bindings';
import { AppError, call, toAppError } from '@/shared/api/call';
import { describeError } from '@/shared/api/errorMessages';
import { fileName, formatFor, mappings, matchColumns, SEPARATORS, type ImportRequest } from './importOptions';

const props = defineProps<{ connectionId: string }>();
const request = defineModel<ImportRequest | null>('request', { required: true });
const emit = defineEmits<{ imported: [database: string] }>();

const path = ref<string | null>(null);
const separator = ref(';');
const preview = shallowRef<ImportPreview | null>(null);
const running = ref(false);
const cancelling = ref(false);
const rows = ref(0);
const error = ref<AppError | null>(null);
const done = ref<string | null>(null);
let sessionId: string | null = null;

watch(request, () => {
  path.value = null;
  preview.value = null;
  error.value = null;
  done.value = null;
});

const visible = computed({
  get: () => request.value !== null,
  set: (value) => {
    if (!value && !running.value) request.value = null;
  },
});
const target = computed(() => (request.value?.kind === 'rows' ? request.value : null));
const format = computed<RowFormat>(() =>
  path.value && formatFor(path.value) === 'json' ? { format: 'json' } : { format: 'csv', separator: separator.value },
);
const matches = computed(() => (preview.value && target.value ? matchColumns(preview.value.columns, target.value.relation.columns) : []));
const defaulted = computed(() => {
  const filled = new Set(matches.value.map((m) => m.target));
  return target.value?.relation.columns.filter((c) => !filled.has(c.name)).map((c) => c.name) ?? [];
});
const ready = computed(() => (target.value ? mappings(matches.value).length > 0 : path.value !== null));
const count = (n: number) => `${n.toLocaleString('fr')} ${n > 1 ? 'lignes' : 'ligne'}`;

async function choose() {
  const script = request.value?.kind === 'script';
  const filters = script
    ? [{ name: 'Script SQL', extensions: ['sql'] }]
    : [{ name: 'CSV ou JSON', extensions: ['csv', 'tsv', 'txt', 'json'] }];
  error.value = null;
  done.value = null;
  try {
    const chosen = await open({ title: 'Importer', multiple: false, directory: false, filters });
    if (!chosen) return;
    path.value = chosen;
    preview.value = null;
    if (!script) await detect();
  } catch (e) {
    error.value = toAppError(e);
  }
}

/** Picks the first separator that splits the header, for CSV files. */
async function detect() {
  if (!path.value) return;
  if (formatFor(path.value) === 'json') return load();
  for (const { value } of SEPARATORS) {
    const found = await call(commands.previewImport(path.value, { format: 'csv', separator: value }));
    if (found.columns.length > 1) {
      separator.value = value;
      preview.value = found;
      return;
    }
  }
  await load();
}

async function load() {
  if (!path.value) return;
  error.value = null;
  try {
    preview.value = await call(commands.previewImport(path.value, format.value));
  } catch (e) {
    preview.value = null;
    error.value = toAppError(e);
  }
}

async function run() {
  const current = request.value;
  if (!current || !path.value || running.value || !ready.value) return;
  const id = crypto.randomUUID();
  const file = path.value;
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
    // A connection of its own: the tabs stay usable.
    await call(commands.openSession(id, props.connectionId, current.database));
    if (cancelling.value) throw new AppError('query.cancelled', 'cancelled while connecting');
    if (current.kind === 'rows') {
      const columns = mappings(matches.value);
      const { schema, relation } = current;
      const summary = await call(commands.importRows(id, file, format.value, schema, relation.name, columns));
      done.value = `${count(summary.rows ?? 0)} importées dans ${schema}.${relation.name}.`;
    } else {
      const summary = await call(commands.runScript(id, file));
      done.value = `Script exécuté en ${(summary.elapsedMs / 1000).toLocaleString('fr')} s.`;
    }
    emit('imported', current.database);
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
    :header="target ? 'Importer des lignes' : 'Exécuter un script SQL'"
    :closable="!running"
    :close-on-escape="!running"
    :style="{ width: preview ? 'min(52rem, 94vw)' : 'min(34rem, 92vw)' }"
  >
    <div v-if="request" class="import">
      <p v-if="target" class="source">Dans {{ target.database }} · {{ target.schema }}.{{ target.relation.name }}</p>
      <p v-else class="source">Sur la base {{ request.database }}</p>
      <div class="file">
        <Button
          :label="path ? 'Changer de fichier' : 'Choisir un fichier'"
          icon="pi pi-folder-open"
          severity="secondary"
          :disabled="running"
          @click="choose"
        />
        <span v-if="path" class="name" :title="path">{{ fileName(path) }}</span>
      </div>

      <template v-if="target && path">
        <div v-if="format.format === 'csv'" class="field">
          <label for="import-separator">Séparateur</label>
          <Select
            v-model="separator"
            input-id="import-separator"
            :options="SEPARATORS"
            option-label="label"
            option-value="value"
            :disabled="running"
            @change="load"
          />
        </div>
        <div v-if="preview" class="preview">
          <table>
            <thead>
              <tr>
                <th v-for="match in matches" :key="match.source" :class="{ ignored: !match.target }">
                  <span>{{ match.source }}</span>
                  <small>{{ match.target ? `→ ${match.target}` : 'ignorée' }}</small>
                </th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="(row, index) in preview.rows.slice(0, 5)" :key="index">
                <td v-for="(value, column) in row" :key="column" :class="{ null: value === null, ignored: !matches[column]?.target }">
                  {{ value ?? 'NULL' }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <p v-if="preview" class="note">
          Les colonnes sont associées par leur nom ; un champ vide donne NULL.
          <template v-if="defaulted.length > 0">Valeur par défaut pour : {{ defaulted.join(', ') }}.</template>
        </p>
        <Message v-if="preview && !ready" severity="warn">
          Aucune colonne du fichier ne porte le nom d'une colonne de la table.
        </Message>
      </template>
      <p class="note">
        <template v-if="target">Tout est importé dans une seule transaction : à la moindre erreur, aucune ligne n'est ajoutée.</template>
        <template v-else>
          Le script est exécuté dans une seule transaction : à la moindre erreur, rien n'est appliqué. Les commandes propres
          à psql (COPY … FROM stdin, \connect) ne sont pas prises en charge.
        </template>
      </p>

      <Message v-if="running" severity="secondary" role="status">
        <i class="pi pi-spin pi-spinner" aria-hidden="true" />
        <template v-if="cancelling">Annulation…</template>
        <template v-else-if="target">Import en cours : {{ count(rows) }} envoyées</template>
        <template v-else>Exécution du script…</template>
      </Message>
      <Message v-else-if="done" severity="success" role="status">{{ done }}</Message>
      <Message v-else-if="error" :severity="error.code === 'query.cancelled' ? 'warn' : 'error'" role="alert">
        <template v-if="error.code === 'query.cancelled'">Import annulé. Rien n'a été modifié.</template>
        <template v-else-if="error.sql">
          <strong>{{ error.sql.message }}</strong>
          <div v-if="error.sql.detail" class="detail">{{ error.sql.detail }}</div>
          <div class="detail">Rien n'a été modifié.</div>
        </template>
        <template v-else>
          {{ describeError(error) }}
          <div class="detail">{{ error.message }}</div>
        </template>
      </Message>
    </div>
    <template #footer>
      <Button v-if="running" label="Annuler" severity="danger" :loading="cancelling" @click="cancel" />
      <template v-else>
        <Button label="Fermer" severity="secondary" @click="visible = false" />
        <Button
          :label="target ? 'Importer' : 'Exécuter le script'"
          icon="pi pi-upload"
          :disabled="!ready || done !== null"
          @click="run"
        />
      </template>
    </template>
  </Dialog>
</template>

<style scoped>
.import { display: flex; flex-direction: column; gap: 1rem; }
.source { margin: 0; color: var(--p-text-muted-color); font-family: Consolas, 'DejaVu Sans Mono', monospace; font-size: 0.85rem; }
.file { display: flex; align-items: center; gap: 0.75rem; min-width: 0; }
.name { overflow: hidden; font-size: 0.9rem; text-overflow: ellipsis; white-space: nowrap; }
.field { display: flex; flex-direction: column; gap: 0.35rem; }
.preview { max-height: 16rem; overflow: auto; border: 1px solid var(--p-content-border-color); border-radius: var(--p-border-radius-sm); }
table { border-collapse: collapse; font-family: Consolas, 'DejaVu Sans Mono', monospace; font-size: 0.8rem; }
th, td { max-width: 14rem; padding: 0.3rem 0.6rem; overflow: hidden; border-right: 1px solid var(--p-content-border-color); text-align: left; text-overflow: ellipsis; white-space: nowrap; }
th { position: sticky; top: 0; background: var(--p-content-hover-background); font-weight: 600; }
th small { display: block; color: var(--p-primary-color); font-weight: normal; }
th.ignored small { color: var(--p-text-muted-color); }
td { border-top: 1px solid var(--p-content-border-color); }
.ignored { opacity: 0.45; }
.null { color: var(--p-text-muted-color); font-style: italic; }
.note { margin: 0; color: var(--p-text-muted-color); font-size: 0.8rem; }
.detail { margin-top: 0.25rem; font-size: 0.85em; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
.pi-spinner { margin-right: 0.4rem; }
</style>
