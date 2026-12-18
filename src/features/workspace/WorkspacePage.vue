<script setup lang="ts">
import { onMounted, provide, shallowRef } from 'vue';
import Button from 'primevue/button';
import Message from 'primevue/message';
import ProgressSpinner from 'primevue/progressspinner';
import Splitter from 'primevue/splitter';
import SplitterPanel from 'primevue/splitterpanel';
import { ExportDialog, exportKey, tableRequest, type ExportRequest } from '@/features/export';
import { ImportDialog, type ImportRequest } from '@/features/import';
import { QueryTabs } from '@/features/query';
import { commands, type ConnectionProfile } from '@/shared/api/bindings';
import { call } from '@/shared/api/call';
import { describeError } from '@/shared/api/errorMessages';
import SchemaTree from './components/SchemaTree.vue';
import { useSchema } from './useSchema';

const props = defineProps<{ profile: ConnectionProfile }>();
const emit = defineEmits<{ disconnected: [] }>();

const { schemas, loading, error, load } = useSchema(props.profile.id);

const exportRequest = shallowRef<ExportRequest | null>(null);
provide(exportKey, (request) => (exportRequest.value = request));
const importRequest = shallowRef<ImportRequest | null>(null);

onMounted(load);

async function disconnect() {
  try {
    await call(commands.closeSession(props.profile.id));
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
          <span>{{ profile.settings.user }}@{{ profile.settings.host }}/{{ profile.settings.database }}</span>
        </div>
        <Button
          icon="pi pi-refresh"
          variant="text"
          size="small"
          severity="secondary"
          aria-label="Actualiser"
          title="Actualiser"
          :loading="loading"
          @click="load"
        />
        <Button
          icon="pi pi-file-import"
          variant="text"
          size="small"
          severity="secondary"
          aria-label="Exécuter un script SQL"
          title="Exécuter un script SQL"
          @click="importRequest = { kind: 'script' }"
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
      <Message v-if="error" severity="error" size="small">
        {{ describeError(error) }}
        <div class="detail">{{ error.message }}</div>
        <Button label="Réessayer" size="small" severity="secondary" @click="load" />
      </Message>
      <SchemaTree v-if="schemas.length > 0 || (!loading && !error)" :key="Number(schemas.length > 0)" class="tree" :schemas="schemas"
        @export="(schema, relation) => (exportRequest = tableRequest(schema, relation))"
        @import="(schema, relation) => (importRequest = { kind: 'rows', schema, relation })"
      />
      <ProgressSpinner v-else-if="loading" class="spinner" aria-label="Chargement de la structure" />
    </SplitterPanel>
    <SplitterPanel :size="75" class="content">
      <QueryTabs :connection-id="profile.id" :schemas="schemas" @schema-changed="load" />
    </SplitterPanel>
  </Splitter>
  <ExportDialog v-model:request="exportRequest" :connection-id="profile.id" />
  <ImportDialog v-model:request="importRequest" :connection-id="profile.id" @imported="load" />
</template>

<style scoped>
.workspace { height: 100vh; border: 0; border-radius: 0; }
.side { display: flex; flex-direction: column; gap: 0.5rem; min-width: 0; padding: 0.75rem; overflow: hidden; }
header { display: flex; align-items: center; }
.title { flex: 1; min-width: 0; padding-left: 0.25rem; }
.title > * { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.title span { color: var(--p-text-muted-color); font-size: 0.8rem; }
h1 { margin: 0; font-size: 1rem; }
.tree { flex: 1; }
.spinner { width: 2rem; height: 2rem; margin-top: 2rem; }
.detail { margin: 0.25rem 0 0.5rem; font-size: 0.85em; overflow-wrap: anywhere; }
.content { min-width: 0; overflow: hidden; }
</style>
