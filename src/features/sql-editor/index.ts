import { defineAsyncComponent } from 'vue';

// Monaco is heavy: it is loaded with the first editor, not with the application.
export const SqlEditor = defineAsyncComponent(() => import('./components/SqlEditor.vue'));
export { forgetDraft, useDraft } from './useDraft';
export { locate, statementsToRun, type Statement, type TextRange } from './statements';

/** An error to underline in the editor, until the text changes. */
export interface Problem {
  start: number;
  end: number;
  message: string;
}
