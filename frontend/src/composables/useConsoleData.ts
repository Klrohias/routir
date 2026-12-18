import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from '../api/client'
import { platform, type Page } from '../router/navigation'
import { useWorkspaceStore } from '../stores/workspace'
import type { Row } from '../types/workspace'
import { useConsolePage } from './useConsolePage'

const listEndpoints: Partial<Record<Page, string>> = {
  upstreams: '/upstreams',
  prices: '/prices',
  sync: '/prices',
  codes: '/redeem-codes',
  users: '/users',
}

export function useConsoleData(dialogOpen: () => boolean) {
  const store = useWorkspaceStore()
  const route = useRoute()
  const router = useRouter()
  const context = useConsolePage()
  const { page, upstreamId } = context
  const ready = ref(false)
  const failed = ref(false)
  const busy = ref(false)
  const rows = ref<Row[]>([])
  const usage = ref<Row>({})
  const offset = ref(0)

  function periodFromUrl() {
    if (page.value !== 'usage') return 1
    if (route.query.period === 'all') return 0
    return ['7','30'].includes(String(route.query.period)) ? Number(route.query.period) : 1
  }
  const days = ref<number>(periodFromUrl())
  const isUsage = computed(() => ['overview','live','usage'].includes(page.value))
  const firstUse = computed(() => !usage.value.summary?.requests && !usage.value.summary?.earlier && !usage.value.history?.length)

  function changeRange(period:number, start=0) {
    days.value = period
    offset.value = start
    const query = period === 1 ? {} : {period: period ? String(period) : 'all'}
    router.replace({query})
    load(false)
  }

  let version = 0
  let poll = 0
  const refreshing = ref(false)

  function dataUrl(tab: Page) {
    if (isUsage.value) {
      const range = tab === 'usage' && days.value ? `&days=${days.value}` : ''
      return `/projects/${store.current}/usage?offset=${offset.value}${range}`
    }
    if (tab === 'keys') return `/projects/${store.current}/keys`
    if (upstreamId.value === 'new') return
    return listEndpoints[tab]
  }

  async function load(refresh = true) {
    const ticket = ++version
    busy.value = true
    try {
      if (refresh || !store.user) await store.refresh()
      if (ticket !== version) return
      const tab = page.value
      if (platform.includes(tab) && !store.admin) { await router.replace('/projects'); return }
      if (store.current && !store.project) {
        store.notify('找不到此项目或没有访问权限')
        await router.replace('/projects'); return
      }
      const url = dataUrl(tab)
      if (tab === 'channels') rows.value = store.channels
      else if (tab === 'settings') await store.loadSite()
      else if (url) {
        const {data} = await api.get(url)
        if (ticket !== version) return
        if (isUsage.value) usage.value = {...data, period: days.value, start: offset.value}
        else rows.value = tab==='sync' ? data.filter((entry:Row)=>entry.listed) : data
      }
      if (ticket === version) {ready.value = true; failed.value = false}
    } catch(error) {
      if (ticket === version) {
        offset.value = usage.value.start || 0
        days.value = usage.value.period ?? 1
        failed.value = true; store.fail(error)
      }
    } finally { if (ticket === version) busy.value = false }
  }

  watch(() => route.path, () => {
    ready.value = false
    failed.value = false
    days.value = periodFromUrl()
    offset.value = 0
    rows.value = []
    usage.value = {}
    load()
  })

  let lastPoll = 0
  onMounted(() => {
    load()
    poll = window.setInterval(async () => {
      const interval = page.value === 'live' ? 2000 : page.value === 'overview' ? 15000 : 30000
      if (!document.hidden && isUsage.value && store.project && ready.value && !busy.value && !refreshing.value && !dialogOpen() && !offset.value && Date.now() - lastPoll >= interval) {
        lastPoll = Date.now()
        refreshing.value = true
        await load(false)
        refreshing.value = false
      }
    }, 2000)
  })
  onUnmounted(() => clearInterval(poll))

  return {
    ...context, ready, failed, busy, refreshing, load, rows,
    usage, isUsage, firstUse, days, changeRange,
  }
}
