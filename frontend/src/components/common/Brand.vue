<script setup lang="ts">
import { useWorkspaceStore } from '../../stores/workspace'
import type { Site } from '../../types/workspace'
defineProps<{preview?:Site}>()
const store = useWorkspaceStore()
function fallback(event: Event) {
  const image = event.target as HTMLImageElement
  if (image.getAttribute('src') !== '/mark.svg') image.src = '/mark.svg'
}
</script>

<template>
  <div class="brand">
    <img :src="(preview || store.site).logo_url || '/mark.svg'" alt="" referrerpolicy="no-referrer" @error="fallback">
    <span>{{ (preview || store.site).site_name }}</span>
  </div>
</template>
