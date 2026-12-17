import { createApp } from 'vue';
import { createPinia } from 'pinia';
import PrimeVue from 'primevue/config';
import ConfirmationService from 'primevue/confirmationservice';
import ToastService from 'primevue/toastservice';
import Aura from '@primeuix/themes/aura';
import 'primeicons/primeicons.css';
import './base.css';
import App from './App.vue';

createApp(App)
  .use(createPinia())
  // Follows the light or dark theme of the OS.
  .use(PrimeVue, { theme: { preset: Aura, options: { darkModeSelector: 'system' } } })
  .use(ConfirmationService)
  .use(ToastService)
  .mount('#app');
