<script setup lang="ts">
import { ref } from 'vue';
import { ConnectionsPage } from '@/features/connections';
import { WorkspacePage } from '@/features/workspace';
import type { ConnectionProfile } from '@/shared/api/bindings';

const active = ref<ConnectionProfile | null>(null);
</script>

<template>
  <WorkspacePage v-if="active" :profile="active" @disconnected="active = null" />
  <ConnectionsPage v-else @connected="active = $event" />
</template>
