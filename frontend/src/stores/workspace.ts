import axios from 'axios'
import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { useRoute } from 'vue-router'
import { api } from '../api/client'
import type { Project, Row, Site, User } from '../types/workspace'

export const useWorkspaceStore = defineStore('workspace', () => {
  const user = ref<User>()
  const projects = ref<Project[]>([])
  const channels = ref<Row[]>([])
  const route = useRoute()
  const current = computed(() => String(route.params.project || ''))
  const project = computed(() => projects.value.find(item => item.id === current.value))
  const admin = computed(() => user.value?.role === 'admin')
  const notice = ref('')
  const site = ref<Site>({agreements:{},agreement_version:null,turnstile:{enabled:false,site_key:'',login:false,register:false,redeem:false},site_name:'Routir', site_url:'', logo_url:'', site_description:'', recovery_enabled:false,smtp_ready:false,registration_enabled:false, verification_enabled:false, code_minutes:10})
  const endpoint = computed(() => (site.value.site_url || location.origin) + '/v1')
  async function loadSite(input?: Site) {
    const {data} = input ? await api.put<Site>('/settings',input) : await api.get<Site>('/settings')
    site.value = {...site.value, ...data}
    document.title = site.value.site_name + ' · 模型网关'
    const icon = document.querySelector<HTMLLinkElement>('link[rel="icon"]')
    if (icon) icon.href = site.value.logo_url || '/mark.svg'
  }
  let timer: number
  function notify(message: string) {
    notice.value = message
    clearTimeout(timer)
    timer = window.setTimeout(() => notice.value = '', 3800)
  }
  function fail(error: unknown) {
    notify(axios.isAxiosError(error) ? error.response?.data?.error?.message || (error.response?.status === 422 ? '请检查表单内容和数字格式' : '请求失败，请检查服务连接') : '操作失败，请检查输入内容')
  }
  async function refresh() {
    const [account, list, routes] = await Promise.all([api.get('/me'), api.get('/projects'), api.get('/channels')])
    user.value = account.data
    projects.value = list.data
    channels.value = routes.data
  }
  async function logout() {
    try { await api.post('/auth/logout') } finally {
      localStorage.removeItem('routirToken')
      location.replace('/login')
    }
  }
  async function copy(value: string) {
    try { await navigator.clipboard.writeText(value); notify('已复制到剪贴板'); return true } catch { notify('无法访问剪贴板，请手动复制'); return false }
  }
  return {user, admin, projects, channels, current, project, site, endpoint, loadSite, refresh, logout, notice, notify, fail, copy}
})
