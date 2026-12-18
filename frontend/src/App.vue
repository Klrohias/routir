<script setup lang="ts">
import { useWorkspaceStore } from './stores/workspace'
const store = useWorkspaceStore()
</script>

<template>
  <RouterView />
  <Transition><div class="toast" role="status" v-if="store.notice">{{ store.notice }}</div></Transition>
</template>
