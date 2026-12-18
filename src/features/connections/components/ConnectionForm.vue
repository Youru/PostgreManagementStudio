<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import Button from 'primevue/button';
import Checkbox from 'primevue/checkbox';
import InputNumber from 'primevue/inputnumber';
import InputText from 'primevue/inputtext';
import Message from 'primevue/message';
import Password from 'primevue/password';
import Select from 'primevue/select';
import { commands, type ConnectionProfile, type ServerInfo, type SslMode } from '@/shared/api/bindings';
import { call, toAppError, type AppError } from '@/shared/api/call';
import { describeError } from '@/shared/api/errorMessages';
import { toDraft, toFormState, validate } from '../connectionForm';

// The parent gives each profile its own key, so the form never has to switch profile.
const props = defineProps<{ profile: ConnectionProfile | null }>();
const emit = defineEmits<{
  saved: [profile: ConnectionProfile];
  connected: [profile: ConnectionProfile];
  remove: [profile: ConnectionProfile];
}>();
const dirty = defineModel<boolean>('dirty', { required: true });

const sslModes: { value: SslMode; label: string }[] = [
  { value: 'disable', label: 'Désactivé' },
  { value: 'prefer', label: 'Si disponible' },
  { value: 'require', label: 'Obligatoire, certificat non vérifié' },
  { value: 'verify-full', label: 'Obligatoire, certificat vérifié' },
];

type Action = 'test' | 'save' | 'connect';

// Follows the last save, so that saving again never creates a duplicate.
const stored = ref(props.profile);
const form = ref(toFormState(stored.value));
const submitted = ref(false);
const busy = ref<Action | null>(null);
const success = ref<ServerInfo | null>(null);
const failure = ref<AppError | null>(null);

const errors = computed(() => (submitted.value ? validate(form.value) : {}));
const hasStoredPassword = computed(() => stored.value?.hasPassword === true && !form.value.forgetPassword);

watch(
  form,
  () => {
    dirty.value = JSON.stringify(form.value) !== JSON.stringify(toFormState(stored.value));
    success.value = null;
    failure.value = null;
  },
  { deep: true },
);

async function save(): Promise<ConnectionProfile> {
  const saved = await call(commands.saveConnection(toDraft(form.value, stored.value?.id ?? null)));
  stored.value = saved;
  form.value = toFormState(saved);
  // Lets the form watcher run before the caller shows its outcome.
  await nextTick();
  emit('saved', saved);
  return saved;
}

async function run(action: Action) {
  submitted.value = true;
  if (busy.value || Object.keys(validate(form.value)).length > 0) return;
  busy.value = action;
  success.value = null;
  failure.value = null;
  try {
    if (action === 'test') {
      success.value = await call(commands.testConnection(toDraft(form.value, stored.value?.id ?? null)));
    } else if (action === 'save') {
      await save();
    } else {
      const profile = stored.value && !dirty.value ? stored.value : await save();
      await call(commands.openSession(profile.id, profile.id, null));
      emit('connected', profile);
    }
  } catch (e) {
    failure.value = toAppError(e);
  } finally {
    busy.value = null;
  }
}

defineExpose({ connect: () => run('connect') });
</script>

<template>
  <form novalidate @submit.prevent="run('connect')">
    <!-- Disabled while a command runs, so its result always matches what is displayed. -->
    <fieldset :disabled="busy !== null">
      <div class="field wide">
        <label for="name">Nom</label>
        <InputText id="name" v-model="form.name" :invalid="!!errors.name" placeholder="Ex. : base locale" autofocus />
        <small v-if="errors.name" class="error">{{ errors.name }}</small>
      </div>
      <div class="field">
        <label for="host">Hôte</label>
        <InputText id="host" v-model="form.host" :invalid="!!errors.host" spellcheck="false" />
        <small v-if="errors.host" class="error">{{ errors.host }}</small>
      </div>
      <div class="field">
        <label for="port">Port</label>
        <InputNumber
          v-model="form.port"
          input-id="port"
          :min="1"
          :max="65535"
          :use-grouping="false"
          :invalid="!!errors.port"
          :disabled="busy !== null"
          fluid
        />
        <small v-if="errors.port" class="error">{{ errors.port }}</small>
      </div>
      <div class="field wide">
        <label for="database">Base de données</label>
        <InputText id="database" v-model="form.database" :invalid="!!errors.database" spellcheck="false" />
        <small v-if="errors.database" class="error">{{ errors.database }}</small>
        <div class="check">
          <Checkbox v-model="form.allDatabases" input-id="all-databases" binary :disabled="busy !== null" />
          <label for="all-databases">Afficher toutes les bases du serveur</label>
        </div>
      </div>
      <div class="field wide">
        <label for="user">Utilisateur</label>
        <InputText id="user" v-model="form.user" :invalid="!!errors.user" spellcheck="false" autocomplete="off" />
        <small v-if="errors.user" class="error">{{ errors.user }}</small>
      </div>
      <div class="field wide">
        <label for="password">Mot de passe</label>
        <Password
          v-model="form.password"
          input-id="password"
          :feedback="false"
          toggle-mask
          fluid
          :disabled="busy !== null"
          :placeholder="hasStoredPassword ? 'Enregistré, laissez vide pour le conserver' : ''"
          :input-props="{ autocomplete: 'off' }"
        />
        <Button
          v-if="hasStoredPassword"
          label="Supprimer le mot de passe enregistré"
          variant="link"
          size="small"
          class="forget"
          @click="form.forgetPassword = true"
        />
        <small v-else>Conservé dans le trousseau du système, jamais dans un fichier.</small>
      </div>
      <div class="field wide">
        <label for="ssl">Chiffrement SSL</label>
        <Select
          v-model="form.sslMode"
          label-id="ssl"
          :options="sslModes"
          option-label="label"
          option-value="value"
          :disabled="busy !== null"
          aria-label="Chiffrement SSL"
        />
      </div>
    </fieldset>

    <div aria-live="polite">
      <Message v-if="success" severity="success">
        Connexion réussie : PostgreSQL {{ success.version }}, {{ success.elapsedMs }} ms.
      </Message>
      <Message v-if="failure" severity="error">
        {{ describeError(failure) }}
        <div class="detail">{{ failure.message }}</div>
      </Message>
    </div>

    <div class="actions">
      <Button
        type="submit"
        :label="stored && !dirty ? 'Se connecter' : 'Enregistrer et se connecter'"
        icon="pi pi-link"
        :loading="busy === 'connect'"
        :disabled="busy !== null"
      />
      <Button
        label="Enregistrer"
        icon="pi pi-save"
        severity="secondary"
        :loading="busy === 'save'"
        :disabled="busy !== null"
        @click="run('save')"
      />
      <Button
        label="Tester"
        icon="pi pi-bolt"
        severity="secondary"
        :loading="busy === 'test'"
        :disabled="busy !== null"
        @click="run('test')"
      />
      <Button
        v-if="stored"
        label="Supprimer"
        icon="pi pi-trash"
        severity="danger"
        variant="text"
        class="remove"
        :disabled="busy !== null"
        @click="emit('remove', stored)"
      />
    </div>
  </form>
</template>

<style scoped>
form { display: grid; gap: 1.25rem; max-width: 34rem; }
fieldset { display: grid; grid-template-columns: 1fr 8rem; gap: 1rem; margin: 0; padding: 0; border: 0; min-width: 0; }
.check { display: flex; align-items: center; gap: 0.5rem; margin-top: 0.25rem; font-size: 0.9rem; }
.field { display: flex; flex-direction: column; gap: 0.35rem; min-width: 0; }
.wide { grid-column: 1 / -1; }
label { font-weight: 600; font-size: 0.9rem; }
small { color: var(--p-text-muted-color); }
small.error { color: var(--p-message-error-color); }
.forget { align-self: flex-start; padding-inline: 0; }
.detail { margin-top: 0.25rem; font-size: 0.85em; overflow-wrap: anywhere; }
.actions { display: flex; gap: 0.5rem; }
.remove { margin-left: auto; }
</style>
