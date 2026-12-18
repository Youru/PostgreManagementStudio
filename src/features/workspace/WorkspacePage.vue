<script setup lang="ts">
import { computed, onMounted, provide, ref, shallowRef, useTemplateRef, watch } from 'vue';
import Button from 'primevue/button';
import Message from 'primevue/message';
import ProgressSpinner from 'primevue/progressspinner';
import Select from 'primevue/select';
import Splitter from 'primevue/splitter';
import SplitterPanel from 'primevue/splitterpanel';
import { databasesKey, useDatabases } from '@/features/databases';
import { ExportDialog, exportKey, tableRequest, type ExportRequest } from '@/features/export';
import { ImportDialog, type ImportRequest } from '@/features/import';
import { QueryTabs } from '@/features/query';
import type { ConnectionProfile } from '@/shared/api/bindings';
import { describeError } from '@/shared/api/errorMessages';
import SchemaTree from './components/SchemaTree.vue';

const props = defineProps<{ profile: ConnectionProfile }>();
const emit = defineEmits<{ disconnected: [] }>();

const databases = useDatabases(props.profile);
provide(databasesKey, databases);
const { names, namesError } = databases;

// The database shown in the tree, and the one of new tabs; kept between connections.
const storageKey = `workspace-database:${props.profile.id}`;
const selected = ref(databases.multiple ? (localStorage.getItem(storageKey) ?? databases.defaultName) : databases.defaultName);
watch(selected, (name) => localStorage.setItem(storageKey, name));
const structure = computed(() => databases.schemaOf(selected.value));
const schemas = computed(() => structure.value.schemas.value);
const loading = computed(() => structure.value.loading.value);
const error = computed(() => structure.value.error.value);

const tabs = useTemplateRef<InstanceType<typeof QueryTabs>>('tabs');
const exportRequest = shallowRef<ExportRequest | null>(null);
provide(exportKey, (request) => (exportRequest.value = request));
const importRequest = shallowRef<ImportRequest | null>(null);

async function loadNames() {
  await databases.loadNames();
  // A database removed meanwhile.
  if (!names.value.includes(selected.value)) selected.value = databases.defaultName;
}

onMounted(loadNames);

async function refresh() {
  await loadNames();
  await structure.value.load();
}

async function disconnect() {
  try {
    await databases.close();
  } finally {
    emit('disconnected');
  }
}
</script>

<template>
  <Splitter class="workspace">
    <SplitterPanel :size="25" :min-size="15" class="side">
      <header>
        <div class="title">
          <h1 :title="profile.settings.name">{{ profile.settings.name }}</h1>
          <span>{{ profile.settings.user }}@{{ profile.settings.host }}/{{ selected }}</span>
        </div>
        <Button
          icon="pi pi-refresh"
          variant="text"
          size="small"
          severity="secondary"
          aria-label="Actualiser"
          title="Actualiser"
          :loading="loading"
          @click="refresh"
        />
        <Button
          icon="pi pi-file-import"
          variant="text"
          size="small"
          severity="secondary"
          aria-label="Exécuter un script SQL"
          :title="`Exécuter un script SQL sur ${selected}`"
          @click="importRequest = { kind: 'script', database: selected }"
        />
        <Button
          icon="pi pi-sign-out"
          variant="text"
          size="small"
          severity="secondary"
          aria-label="Se déconnecter"
          title="Se déconnecter"
          @click="disconnect"
        />
      </header>
      <Select
        v-if="databases.multiple"
        v-model="selected"
        :options="names"
        filter
        filter-placeholder="Rechercher une base"
        size="small"
        aria-label="Base de données"
        class="database"
      >
        <template #value="{ value }">
          <span class="database-value"><i class="pi pi-database" aria-hidden="true" />{{ value }}</span>
        </template>
      </Select>
      <Message v-if="namesError" severity="warn" size="small">
        La liste des bases n'a pas pu être lue. {{ describeError(namesError) }}
      </Message>
      <Message v-if="error" severity="error" size="small">
        {{ describeError(error) }}
        <div class="detail">{{ error.message }}</div>
        <Button label="Réessayer" size="small" severity="secondary" @click="structure.load" />
      </Message>
      <SchemaTree
        v-if="schemas.length > 0 || (!loading && !error)"
        :key="`${selected}:${Number(schemas.length > 0)}`"
        class="tree"
        :schemas="schemas"
        @export="(schema, relation) => (exportRequest = tableRequest(selected, schema, relation))"
        @import="(schema, relation) => (importRequest = { kind: 'rows', database: selected, schema, relation })"
        @open="(schema, relation) => tabs?.showTable(schema, relation)"
      />
      <ProgressSpinner v-else-if="loading" class="spinner" aria-label="Chargement de la structure" />
    </SplitterPanel>
    <SplitterPanel :size="75" class="content">
      <QueryTabs ref="tabs" :connection-id="profile.id" :current-database="selected" />
    </SplitterPanel>
  </Splitter>
  <ExportDialog v-model:request="exportRequest" :connection-id="profile.id" />
  <ImportDialog
    v-model:request="importRequest"
    :connection-id="profile.id"
    @imported="(database) => databases.schemaOf(database).load()"
  />
</template>

<style scoped>
.workspace { height: 100vh; border: 0; border-radius: 0; }
.side { display: flex; flex-direction: column; gap: 0.5rem; min-width: 0; padding: 0.75rem; overflow: hidden; }
header { display: flex; align-items: center; }
.title { flex: 1; min-width: 0; padding-left: 0.25rem; }
.title > * { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.title span { color: var(--p-text-muted-color); font-size: 0.8rem; }
h1 { margin: 0; font-size: 1rem; }
.database { flex-shrink: 0; }
.database-value { display: flex; align-items: center; gap: 0.5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.database-value .pi { color: var(--p-text-muted-color); font-size: 0.8rem; }
.tree { flex: 1; }
.spinner { width: 2rem; height: 2rem; margin-top: 2rem; }
.detail { margin: 0.25rem 0 0.5rem; font-size: 0.85em; overflow-wrap: anywhere; }
.content { min-width: 0; overflow: hidden; }
</style>
