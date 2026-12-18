import { computed } from 'vue'
import { useRoute } from 'vue-router'
import { pages, type Page } from '../router/navigation'
import { useWorkspaceStore } from '../stores/workspace'

export function useConsolePage() {
  const route = useRoute()
  const store = useWorkspaceStore()
  const page = computed(() => (route.meta.page || route.params.page) as Page)
  const upstreamId = computed(() => String(route.params.upstream || ''))
  const title = computed(() => pages[page.value]?.[0])
  const canCreateKey=computed(()=>store.project?.access==='owner'||store.project?.access==='developer')
  const keyListPath=computed(()=>`/projects/${store.current}/keys`)
  const available=computed(()=>Math.max(0,(store.user?.balance||0)-(store.user?.frozen||0)))

  return { page, title, upstreamId, canCreateKey, keyListPath, available }
}
