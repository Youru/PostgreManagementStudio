<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, useTemplateRef } from 'vue';
import type { Schema } from '@/shared/api/bindings';
import { Catalog } from '../completion/catalog';
import { provideCompletion } from '../completionProvider';
import { monaco } from '../monaco';

const props = defineProps<{ schemas: Schema[] }>();
const sql = defineModel<string>({ required: true });

const host = useTemplateRef('host');
const catalog = computed(() => new Catalog(props.schemas));
const darkTheme = window.matchMedia('(prefers-color-scheme: dark)');
const disposables: monaco.IDisposable[] = [];

const applyTheme = () => monaco.editor.setTheme(darkTheme.matches ? 'vs-dark' : 'vs');

onMounted(() => {
  applyTheme();
  darkTheme.addEventListener('change', applyTheme);
  const model = monaco.editor.createModel(sql.value, 'pgsql');
  const editor = monaco.editor.create(host.value!, {
    model,
    ariaLabel: 'Éditeur SQL',
    automaticLayout: true,
    fixedOverflowWidgets: true,
    minimap: { enabled: false },
    padding: { top: 12 },
    scrollBeyondLastLine: false,
    tabSize: 2,
    // Only names of the database are worth proposing.
    wordBasedSuggestions: 'off',
    // Enter starts a new line when the word is already complete.
    acceptSuggestionOnEnter: 'smart',
    acceptSuggestionOnCommitCharacter: false,
    suggest: { showStatusBar: false },
  });
  model.onDidChangeContent(() => (sql.value = model.getValue()));
  disposables.push(provideCompletion(model, () => catalog.value), editor, model);
  editor.focus();
});

onBeforeUnmount(() => {
  darkTheme.removeEventListener('change', applyTheme);
  for (const disposable of disposables) disposable.dispose();
});
</script>

<template>
  <div ref="host" class="sql-editor" />
</template>

<style scoped>
.sql-editor { width: 100%; height: 100%; }
</style>
