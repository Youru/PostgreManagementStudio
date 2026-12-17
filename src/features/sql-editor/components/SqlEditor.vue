<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, useTemplateRef, watch } from 'vue';
import type { Schema } from '@/shared/api/bindings';
import type { Problem, TextRange } from '..';
import { Catalog } from '../completion/catalog';
import { provideCompletion } from '../completionProvider';
import { monaco } from '../monaco';

const props = defineProps<{ schemas: Schema[]; active: boolean; problem: Problem | null }>();
const emit = defineEmits<{ select: [selection: TextRange]; run: [] }>();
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
  const showProblem = (problem: Problem | null) => {
    const marker = (found: Problem) => ({
      ...monaco.Range.fromPositions(model.getPositionAt(found.start), model.getPositionAt(found.end)),
      message: found.message,
      severity: monaco.MarkerSeverity.Error,
    });
    monaco.editor.setModelMarkers(model, 'postgresql', problem ? [marker(problem)] : []);
  };
  model.onDidChangeContent(() => {
    sql.value = model.getValue();
    showProblem(null);
  });
  editor.onDidChangeCursorSelection(({ selection }) => {
    const start = model.getOffsetAt(selection.getStartPosition());
    emit('select', { start, end: model.getOffsetAt(selection.getEndPosition()) });
  });
  editor.addAction({
    id: 'run-query',
    label: 'Exécuter la requête',
    keybindings: [monaco.KeyMod.CtrlCmd | monaco.KeyCode.Enter],
    contextMenuGroupId: 'navigation',
    run: () => {
      editor.trigger('run-query', 'hideSuggestWidget', null);
      emit('run');
    },
  });
  watch(() => props.problem, showProblem);
  // Text put there by the application; an edit, so that it can be undone.
  watch(sql, (text) => {
    if (text === model.getValue()) return;
    editor.executeEdits('replace', [{ range: model.getFullModelRange(), text }]);
    editor.setPosition({ lineNumber: 1, column: 1 });
    editor.focus();
  });
  watch(
    () => props.active,
    async (active) => {
      if (!active) return;
      // The editor cannot take the focus until it is displayed.
      await nextTick();
      editor.focus();
    },
  );
  disposables.push(provideCompletion(model, () => catalog.value), editor, model);
  if (props.active) editor.focus();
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
