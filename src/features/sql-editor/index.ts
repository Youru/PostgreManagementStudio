import { defineAsyncComponent } from 'vue';

// Monaco is heavy: it is loaded with the first editor, not with the application.
export const SqlEditor = defineAsyncComponent(() => import('./components/SqlEditor.vue'));
export { forgetDraft, useDraft } from './useDraft';
