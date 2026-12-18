<script setup lang="ts">
import Paged from '../../components/common/Paged.vue'
import { computed, ref } from 'vue'
import { ArrowUpRight, Box, FolderKanban, LayoutGrid, List, Network, Pencil, Plus, Search } from 'lucide-vue-next'
import { useWorkspaceStore } from '../../stores/workspace'
import { money } from '../../utils/format'
import type { Project } from '../../types/workspace'

defineProps<{hasChannels:boolean}>()
defineEmits<{edit:[type:string, item?:Project]}>()
const store = useWorkspaceStore()
const query = ref('')
const list = ref(localStorage.routirLayout !== 'grid')
function setList(value:boolean) {
  list.value = value
  localStorage.routirLayout = value ? 'list' : 'grid'
}
const result = computed(() => store.projects.filter(project =>
  [project.name, project.channel, project.description].some(value => value.toLowerCase().includes(query.value.trim().toLowerCase()))
))
const total = (field:'cost'|'requests'|'key_count') => store.projects.reduce((sum,project) => sum + project[field], 0)
</script>

<template>
  <div class="title row">
    <h1>项目列表</h1><span class="count">{{ store.projects.length }}</span><div class="grow"></div>
    <button v-if="hasChannels" class="primary" @click="$emit('edit','projects')"><Plus/>新建项目</button>
    <button v-else-if="store.admin" class="primary" @click="$emit('edit','channels')"><Plus/>新建渠道</button>
  </div>
  <div class="tools row" v-if="store.projects.length">
    <div class="field search"><Search/><input v-model="query" placeholder="搜索项目或渠道" type="search"></div>
    <div class="grow"></div>
    <div class="segment"><button class="icon" title="列表视图" :aria-pressed="list" @click="setList(true)"><List/></button><button class="icon" title="卡片视图" :aria-pressed="!list" @click="setList(false)"><LayoutGrid/></button></div>
  </div>
  <section v-if="!store.projects.length" class="panel empty">
    <FolderKanban/><h2>创建你的第一个项目</h2>
    <p>{{ hasChannels ? '选择渠道后，项目内的所有密钥将使用相同的模型路由。' : store.admin ? '请先创建一个渠道，再为项目分配模型路由。' : '暂无可用渠道，请联系管理员。' }}</p>
  </section>
  <p v-else-if="!result.length" class="blank">没有找到匹配的项目</p>
  <Paged v-else :items="result" :reset="query" v-slot="{items}">
  <div class="projects" :class="{list}">
    <div class="project-head" v-if="list"><span>项目名称</span><span>渠道</span><span>请求量 · 24h</span><span>费用 · 24h</span><span>启用密钥</span></div>
    <article class="project" v-for="project in items" :key="project.id">
      <div class="project-name row">
        <div class="cube"><Box/></div>
        <span v-if="!project.enabled" class="badge warn">已停用</span>
        <div class="grow"><h3><RouterLink :to="`/projects/${project.id}/overview`">{{ project.name }}</RouterLink></h3><small :title="project.description">{{ project.description || '创建于 ' + new Date(project.created_at).toLocaleDateString('zh-CN') }}</small></div>
      </div>
      <div class="project-channel row"><Network/><span>{{ project.channel }}</span><small v-if="!project.channel_enabled">已停用</small></div>
      <div class="project-usage row">
        <div><small>请求 · 24h</small>{{ project.requests.toLocaleString() }}</div>
        <div><small>费用 · 24h</small>{{ money(project.cost) }}</div>
        <div><small>启用密钥</small>{{ project.key_count }}</div>
      </div>
      <div class="project-foot row"><small v-if="project.access!=='owner'">{{project.access==='viewer'?'只读':'开发者'}}</small><button v-else class="icon" title="编辑项目" @click="$emit('edit','projects',project)"><Pencil/></button><ArrowUpRight/></div>
    </article>
  </div>
  </Paged>
  <div class="rollup row" v-if="store.projects.length && !query"><span>全部项目 · 过去 24 小时</span><b>{{ total('requests').toLocaleString() }} 次请求</b><b>{{ money(total('cost')) }}</b><span>启用密钥 {{ total('key_count') }} 把</span></div>
</template>
