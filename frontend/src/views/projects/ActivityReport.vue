<script setup lang="ts">
import Paged from '../../components/common/Paged.vue'
import { computed } from 'vue'
import { Activity, ArrowRight, Copy } from 'lucide-vue-next'
import { useWorkspaceStore } from '../../stores/workspace'
import { money, time } from '../../utils/format'
import type { Row } from '../../types/workspace'
import Quickstart from '../../components/projects/Quickstart.vue'
import Trend from '../../components/projects/Trend.vue'

const props = defineProps<{page:string; usage:Row; firstUse:boolean; busy:boolean}>()
defineEmits<{create:[];range:[period:number,offset?:number]}>()
const store = useWorkspaceStore()
const projectPath = computed(() => `/projects/${store.current}`)
const overview = computed(() => props.page==='overview')
const live = computed(() => props.page==='live')
const status: Record<string,string> = {expired:'超时释放',rejected:'已拒绝',waiting:'等待首字',streaming:'响应中',completed:'已完成',error:'失败',interrupted:'已中断',incomplete:'不完整'}
const history = computed<Row[]>(() => live.value ? props.usage.active : overview.value ? props.usage.history.slice(0,5) : props.usage.history)
</script>

<template>
  <div v-if="overview" class="project-info">
    <div><small>路由渠道</small>{{ store.project?.channel }} <span v-if="!store.project?.channel_enabled" class="warn">已停用</span></div>
    <div><small>启用密钥</small><RouterLink :to="`${projectPath}/keys`">{{ store.project?.key_count }} 把 <ArrowRight/></RouterLink></div>
    <div><small>API Base URL</small><button class="link" @click="store.copy(store.endpoint)"><code>{{ store.endpoint }}</code><Copy/></button></div>
  </div>
  <Quickstart v-if="firstUse && !live" :overview="overview" @create="$emit('create')"/>
  <template v-else>
    <div v-if="overview" class="overview-usage row">
      <span>过去 24 小时</span><b>{{ usage.summary.requests.toLocaleString() }} 次调用</b>
      <span>{{ usage.summary.tokens.toLocaleString() }} tokens</span><span>{{ money(usage.summary.cost) }}</span>
      <div class="grow"></div><RouterLink :to="`${projectPath}/usage`" class="link">查看统计<ArrowRight/></RouterLink>
    </div>
    <Trend v-if="page === 'usage' && usage.period && usage.summary.requests" :usage="usage"/>
    <section v-if="history.length" class="records">
      <div class="row section-heading">
        <h2>{{ live ? '实时请求' : overview ? '最近调用' : '调用明细' }}</h2>
        <div class="grow"></div>
        <RouterLink v-if="overview" class="link" :to="`${projectPath}/usage?period=all`">全部记录<ArrowRight/></RouterLink>
        <small v-else>{{ live ? '每 2 秒更新' : '按请求时间倒序排列' }}</small>
      </div>
      <Paged :items="history" :disabled="!live" v-slot="{items}">
      <div class="scroll">
        <table>
          <thead><tr><th>请求时间</th><th>模型</th><th>密钥</th><th>状态</th><th>首字 / 总耗时</th><th>输入 / 输出 tokens</th><th>费用</th></tr></thead>
          <tbody>
            <tr v-for="item in items" :key="item.id">
              <td>{{ time(item.created_at) }}</td>
              <td :title="item.model"><b>{{ item.model }}</b><small>{{ item.protocol }}{{ item.routed_model && item.model !== item.routed_model ? ` → ${item.routed_model}` : '' }}</small></td>
              <td>{{ item.key_name }}<small>{{ item.key_prefix }}</small></td>
              <td><span class="badge" :class="{good:item.status==='completed',warn:['expired','rejected','interrupted','error','incomplete'].includes(item.status)}">{{ status[item.status] }}</span></td>
              <td>{{ item.first_token_ms ?? '—' }} / {{ item.latency_ms }} ms</td>
              <td>{{ item.estimated ? '≈ ' : '' }}{{ item.input_tokens.toLocaleString() }} / {{ item.output_tokens.toLocaleString() }}<small v-if="item.cached_tokens">命中缓存 {{item.cached_tokens}} · {{(item.cached_tokens/item.input_tokens*100).toFixed(1)}}%</small><small v-if="item.image_count || item.image_tokens">图片输入 {{ item.image_tokens }} tokens · 输出 {{item.image_count}} 张</small></td>
              <td>{{ live ? '待结算' : money(item.cost) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      </Paged>
    </section>
    <section v-else class="empty">
      <Activity/>
      <h2>{{ live ? '当前没有正在处理的请求' : '这段时间没有已结束的请求' }}</h2>
      <p v-if="live">新请求会自动出现在这里，每 2 秒更新一次。</p>
      <p v-else-if="usage.active.length"><RouterLink class="link" :to="`${projectPath}/live`">查看进行中的请求<ArrowRight/></RouterLink></p>
      <button v-else-if="usage.period && !overview" @click="$emit('range',0)">查看全部时间</button>
    </section>
    <div v-if="page==='usage' && (usage.start || usage.more)" class="row pager">
      <button :disabled="!usage.start || busy" @click="$emit('range',usage.period,usage.start-50)">上一页</button>
      {{ usage.start/50 + 1 }}
      <button :disabled="!usage.more || busy" @click="$emit('range',usage.period,usage.start+50)">下一页</button>
    </div>
  </template>
</template>
