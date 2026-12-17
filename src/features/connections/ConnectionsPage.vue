<script setup lang="ts">
import { computed, onMounted, ref, useTemplateRef } from 'vue';
import Button from 'primevue/button';
import ConfirmDialog from 'primevue/confirmdialog';
import Message from 'primevue/message';
import Toast from 'primevue/toast';
import { useConfirm } from 'primevue/useconfirm';
import { useToast } from 'primevue/usetoast';
import { forgetTabs } from '@/features/query';
import { commands, type ConnectionProfile } from '@/shared/api/bindings';
import { call, toAppError, type AppError } from '@/shared/api/call';
import { describeError } from '@/shared/api/errorMessages';
import ConnectionForm from './components/ConnectionForm.vue';

const emit = defineEmits<{ connected: [profile: ConnectionProfile] }>();

const confirm = useConfirm();
const toast = useToast();

const profiles = ref<ConnectionProfile[]>([]);
const loading = ref(true);
const loadError = ref<AppError | null>(null);
const selectedId = ref<string | null>(null);
const dirty = ref(false);
// Changing this key remounts the form with fresh content.
const formKey = ref(0);
const form = useTemplateRef('form');

const selected = computed(() => profiles.value.find((p) => p.id === selectedId.value) ?? null);

onMounted(load);

async function load() {
  loading.value = true;
  loadError.value = null;
  try {
    profiles.value = await call(commands.listConnections());
  } catch (e) {
    loadError.value = toAppError(e);
  } finally {
    loading.value = false;
  }
}

function open(id: string | null) {
  selectedId.value = id;
  dirty.value = false;
  formKey.value++;
}

function requestOpen(id: string | null) {
  if (!dirty.value) return open(id);
  confirm.require({
    header: 'Modifications non enregistrées',
    defaultFocus: 'reject',
    message: 'Abandonner les modifications en cours ?',
    acceptProps: { label: 'Abandonner', severity: 'danger' },
    rejectProps: { label: 'Continuer la saisie', severity: 'secondary' },
    accept: () => open(id),
  });
}

function onDoubleClick(profile: ConnectionProfile) {
  // The first click selected the connection, unless unsaved changes are awaiting a decision.
  if (profile.id === selectedId.value && !dirty.value) void form.value?.connect();
}

// The form already shows what was saved, so it is not remounted.
function onSaved(profile: ConnectionProfile) {
  selectedId.value = profile.id;
  void load();
  toast.add({ severity: 'success', summary: 'Connexion enregistrée', detail: profile.settings.name, life: 3000 });
}

function requestRemove(profile: ConnectionProfile) {
  confirm.require({
    header: 'Supprimer la connexion',
    defaultFocus: 'reject',
    message: `Supprimer « ${profile.settings.name} », son mot de passe et son historique ? La base de données n'est pas modifiée.`,
    acceptProps: { label: 'Supprimer', severity: 'danger' },
    rejectProps: { label: 'Annuler', severity: 'secondary' },
    accept: () => remove(profile),
  });
}

async function remove(profile: ConnectionProfile) {
  try {
    await call(commands.deleteConnection(profile.id));
    forgetTabs(profile.id);
    open(null);
  } catch (e) {
    toast.add({ severity: 'error', summary: 'Suppression impossible', detail: describeError(toAppError(e)), life: 6000 });
  }
  await load();
}
</script>

<template>
  <div class="page">
    <aside>
      <header>
        <h2>Connexions</h2>
        <Button
          icon="pi pi-plus"
          variant="text"
          aria-label="Nouvelle connexion"
          title="Nouvelle connexion"
          @click="requestOpen(null)"
        />
      </header>
      <Message v-if="loadError" severity="error">
        {{ describeError(loadError) }}
        <div class="detail">{{ loadError.message }}</div>
        <Button label="Réessayer" size="small" severity="secondary" @click="load" />
      </Message>
      <p v-else-if="!loading && profiles.length === 0" class="empty">Aucune connexion enregistrée.</p>
      <nav v-else aria-label="Connexions enregistrées">
        <button
          v-for="profile in profiles"
          :key="profile.id"
          type="button"
          class="item"
          :aria-current="profile.id === selectedId"
          @click="requestOpen(profile.id)"
          @dblclick="onDoubleClick(profile)"
        >
          <span class="name">{{ profile.settings.name }}</span>
          <span class="target">{{ profile.settings.host }}:{{ profile.settings.port }}/{{ profile.settings.database }}</span>
        </button>
      </nav>
    </aside>
    <main>
      <h1>{{ selected ? selected.settings.name : 'Nouvelle connexion' }}</h1>
      <ConnectionForm
        :key="formKey"
        ref="form"
        v-model:dirty="dirty"
        :profile="selected"
        @saved="onSaved"
        @connected="emit('connected', $event)"
        @remove="requestRemove"
      />
    </main>
    <ConfirmDialog :style="{ maxWidth: '28rem' }" />
    <Toast position="bottom-right" />
  </div>
</template>

<style scoped>
.page { display: grid; grid-template-columns: 17rem minmax(0, 1fr); height: 100vh; }
aside { display: flex; flex-direction: column; min-height: 0; padding: 0.75rem; border-right: 1px solid var(--p-content-border-color); }
header { display: flex; align-items: center; justify-content: space-between; padding-left: 0.5rem; }
h2 { margin: 0; font-size: 1rem; }
h1 { margin: 0 0 1.5rem; font-size: 1.4rem; overflow-wrap: anywhere; }
nav { display: flex; flex-direction: column; gap: 2px; margin-top: 0.5rem; overflow-y: auto; }
.item { display: flex; flex-direction: column; flex-shrink: 0; gap: 0.15rem; padding: 0.5rem; border: 0; border-radius: var(--p-border-radius-md); background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
.item:hover { background: var(--p-content-hover-background); }
.item[aria-current='true'] { background: var(--p-highlight-background); color: var(--p-highlight-color); }
.item:focus-visible { outline: 2px solid var(--p-primary-color); outline-offset: -2px; }
.name, .target { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.target { font-size: 0.8rem; opacity: 0.75; }
.empty { padding: 0 0.5rem; color: var(--p-text-muted-color); font-size: 0.9rem; }
.detail { margin: 0.25rem 0 0.5rem; font-size: 0.85em; overflow-wrap: anywhere; }
main { padding: 2rem; overflow-y: auto; }
</style>
