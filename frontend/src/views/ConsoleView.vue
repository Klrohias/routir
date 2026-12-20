<script setup lang="ts">
import PriceBreakdown from '../components/common/PriceBreakdown.vue'
import ProbeSettings from './admin/ProbeSettings.vue'
import OperationsDashboard from './admin/OperationsDashboard.vue'
import GatewayControls from './admin/GatewayControls.vue'
import OperationsReport from './admin/OperationsReport.vue'
import ResourceAdmin from './admin/ResourceAdmin.vue'
import ManualProbe from '../components/monitoring/ManualProbe.vue'
import Paged from '../components/common/Paged.vue'
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Activity, Copy, Download, Pencil, Plus, RefreshCw, Search, Wallet } from 'lucide-vue-next'
import ConsoleLayout from '../layouts/ConsoleLayout.vue'
import { useConsoleData } from '../composables/useConsoleData'
import { pages, type Page } from '../router/navigation'
import { api } from '../api/client'
import { useWorkspaceStore } from '../stores/workspace'
import { money, time } from '../utils/format'
import type { Row } from '../types/workspace'
import Ledger from './account/Ledger.vue'
import Catalog from './Catalog.vue'
import ProjectSettings from './projects/ProjectSettings.vue'
import MonthlyStatement from './projects/MonthlyStatement.vue'
import KeyManagement from './projects/KeyManagement.vue'
import Studio from './projects/Studio.vue'
import Profile from './account/Profile.vue'
import PriceForm from './admin/PriceForm.vue'
import ToolPricing from './admin/ToolPricing.vue'
import Editor from '../components/common/Editor.vue'
import ActivityReport from './projects/ActivityReport.vue'
import Projects from './projects/Projects.vue'
import SiteSettings from './admin/SiteSettings.vue'
import UpstreamForm from './admin/UpstreamForm.vue'

const store = useWorkspaceStore()
const route = useRoute()
const router = useRouter()
const dialog = ref<{type:string; item:Row}>()
const {
  page, title, upstreamId, canCreateKey, keyListPath, available,
  ready, failed, busy, refreshing, load, rows, usage, isUsage, firstUse, days, changeRange,
} = useConsoleData(() => Boolean(dialog.value))

const actions: Partial<Record<Page,string>> = {projects:'新建项目', keys:'创建密钥', channels:'新建渠道', upstreams:'添加上游', prices:'设置价格', codes:'批量生成', billing:'兑换充值',users:'新建用户'}
const headings: Partial<Record<Page,string[]>> = {
  keys:['密钥名称','创建者','前缀','最近使用','状态'], channels:['渠道名称','描述','倍率','状态'], upstreams:['上游名称','渠道','模型','优先级 / 权重','状态'], prices:['模型','输入 / 1M tokens','输出 / 1M tokens','图片输入 / 1M','生图 / 张','来源'], codes:['兑换码','额度','创建时间','兑换用户'], users:['用户名','邮箱','角色','余额','状态'],
}
const priceForm=ref<Row>()
const source=ref('models.dev')
const diff=ref<{changes:Row[];fingerprint:string;skipped:string[]}>()
const selectedModels=ref<string[]>([])
const syncSearch=ref('')
const filteredChanges=computed(()=>diff.value?.changes.filter(pair=>pair.after.model.toLowerCase().includes(syncSearch.value.trim().toLowerCase()))??[])
function togglePage(items:Row[],checked:boolean){
  const names=items.map(pair=>pair.after.model)
  selectedModels.value=checked?[...new Set([...selectedModels.value,...names])]:selectedModels.value.filter(name=>!names.includes(name))
}
const batches=ref<Row[]>()
async function showBatches(){
  try{batches.value=(await api.get('/prices/batches')).data}catch(error){store.fail(error)}
}
async function revertBatch(batch:Row){
  if(!confirm(`撤销 ${time(batch.created_at)} 同步的 ${batch.models} 项价格？首次同步的模型将恢复为未定价，暂停调用。`))return
  busy.value=true
  try{
    await api.post(`/prices/batches/${batch.id}/revert`)
    diff.value=undefined
    store.notify('已撤销该次同步')
    await showBatches()
    await load()
  }catch(error){store.fail(error)}finally{busy.value=false}
}
const selectedKey=computed(()=>rows.value.find(item=>item.id===route.params.key))
const filter = ref('')
const unpriced = ref(false)
const visibleRows = computed(() => {
  const query=filter.value.trim().toLowerCase()
  return rows.value.filter(item=>{
    if(unpriced.value && item.source)return false
    if(!query)return true
    const fields=page.value==='users'
      ? [item.username,item.email,item.id,item.role,item.role==='admin'?'管理员':'用户',item.suspended?'已停用':'正常']
      : Object.values(item)
    return fields.join(' ').toLowerCase().includes(query)
  })
})
const hasChannels = computed(() => store.channels.some(channel => channel.enabled))
const upstream = computed(() => rows.value.find(item => item.id === upstreamId.value))

watch(() => route.path, () => {
  priceForm.value = undefined
  diff.value=undefined
  batches.value=undefined
  dialog.value = undefined
  filter.value = ''
  unpriced.value = false
})

function edit(type:string, item:Row = {}) {
  if(type==='projects' && item.id) return router.push(`/projects/${item.id}/team`)
  if (type === 'upstreams') return router.push(`/upstreams/${item.id || 'new'}`)
  if(type==='prices'){priceForm.value=item;return}
  dialog.value = {type,item}
}
async function toggle(item:Row) {
  try {await api.put(`/projects/${store.current}/keys/${item.id}`,{enabled:!item.enabled}); await load()} catch(error) {store.fail(error)}
}
async function archive(item:Row){
  const kind=({prices:'price',channels:'channel',upstreams:'upstream'} as Record<string,string>)[page.value]
  if(!kind||busy.value||!confirm(`归档「${item.model||item.name}」？它将立即退出服务，历史账单保留。${kind==='upstream'?'关联的定时探测目标将移除。':''}可在资源归档中恢复或永久删除。`))return
  busy.value=true
  try{
    await api.post('/ops/resource',{kind,target:item.model||item.id,action:'archive'})
    store.notify('已移至资源归档')
    await load()
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function removeUser(item:Row){
  if(busy.value || !window.confirm(`永久删除用户 ${item.username}（${item.email}）？该用户的会话和项目成员身份也会移除，此操作无法撤销。`))return
  busy.value=true
  try{
    await api.delete(`/users/${item.id}`)
    store.notify('用户已删除')
    await load(false)
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function removeCodes(item?:Row){
  const question=item?`删除兑换码 ${item.code}？`:'删除所有已使用的兑换码（包括其他页）？'
  if(busy.value||!window.confirm(question+'此操作不可撤销，已充值的余额及流水不受影响。'))return
  busy.value=true
  try{
    const {data}=await api.delete(`/redeem-codes/${item?.id??'used'}`)
    store.notify(`已删除 ${data.count} 个兑换码`)
    await load(false)
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function sync(apply=false) {
  if(busy.value || (apply && (!diff.value || !selectedModels.value.length)))return
  const params={source:source.value}
  busy.value = true
  try {
    if(!apply){
      selectedModels.value=[]
      syncSearch.value=''
      diff.value=undefined
      diff.value=(await api.get('/prices/sync',{params})).data
      return
    }
    const {data}=await api.post('/prices/sync',{fingerprint:diff.value?.fingerprint,models:selectedModels.value},{params})
    diff.value=undefined
    store.notify(`已同步 ${data.updated} 个模型，保留手动价格`)
    await showBatches()
    await load()
  } catch(error) {diff.value=undefined;store.fail(error)} finally {busy.value = false}
}
function exportCodes() {
  const lines = visibleRows.value.map(item => [item.code,item.amount,time(item.created_at),item.username ? '已兑换' : '未兑换'].join(','))
  const link = document.createElement('a')
  link.href = URL.createObjectURL(new Blob(['\ufeff兑换码,额度,生成时间,状态\r\n' + lines.join('\r\n')],{type:'text/csv;charset=utf-8'}))
  link.download = 'redeem-codes.csv'; link.click(); URL.revokeObjectURL(link.href)
}
</script>

<template>
  <ConsoleLayout>
    <div v-if="!ready" class="empty"><button v-if="failed" @click="load()">重新加载</button><RefreshCw v-else class="spin"/></div>
    <template v-else-if="upstreamId">
      <UpstreamForm v-if="upstreamId==='new' || upstream" :item="upstream"/>
      <p v-else>上游不存在。<RouterLink to="/upstreams" class="link">返回上游管理</RouterLink></p>
    </template>
    <OperationsDashboard v-else-if="page==='dashboard'"/>
    <GatewayControls v-else-if="page==='controls'"/>
    <ResourceAdmin v-else-if="page==='costs'||page==='archive'" :page="page" :key="page"/>
    <ToolPricing v-else-if="page==='tools'"/>
    <OperationsReport v-else-if="['requests','funds','reconcile','audit','wallet','notices'].includes(page)" :key="page" :page="page"/>
    <Ledger v-else-if="page==='ledger'" :key="store.current"/>
    <ProjectSettings v-else-if="page==='team'" :key="store.current"/>
    <MonthlyStatement v-else-if="page==='statement'" :key="store.current"/>
    <ProbeSettings v-else-if="page==='monitor'"/>
    <Catalog v-else-if="page==='catalog'"/>
    <PriceForm v-else-if="priceForm" :item="priceForm" @close="priceForm=undefined" @saved="priceForm=undefined;load()"/>
    <template v-else-if="route.params.key">
      <KeyManagement v-if="selectedKey" :key="selectedKey.id" :item="selectedKey" @saved="router.replace(keyListPath)"/>
      <p v-else>密钥不存在或已删除。<RouterLink class="link" :to="keyListPath">返回密钥列表</RouterLink></p>
    </template>
    <p v-else-if="page==='studio' && !store.project?.enabled">项目已停用。请由所有者在项目设置中重新启用。</p>
    <p v-else-if="page==='studio' && store.project?.access==='viewer'">当前为只读成员。请联系项目所有者授予开发者权限后使用实验室。</p>
    <Studio v-else-if="page==='studio'" :key="store.current"/>
    <Profile v-else-if="page==='profile'"/>
    <SiteSettings v-else-if="page === 'settings'"/>
    <Projects v-else-if="page === 'projects'" :has-channels="hasChannels" @edit="edit"/>
    <template v-else>
    <div class="title row">
      <h1>{{ title }}</h1>
      <span v-if="page==='live'" class="live-indicator"><span class="dot"></span>{{ usage.active.length }} 个请求处理中</span>
      <div class="grow"></div>
      <button v-if="page==='codes'" :disabled="busy||!rows.some(entry=>entry.redeemed_at)" @click="removeCodes()">删除已使用兑换码</button>
      <button v-if="page === 'codes'" :disabled="!visibleRows.length" @click="exportCodes"><Download/>导出 CSV</button>
      <template v-if="page==='sync'">
        <select class="period" aria-label="定价源" v-model="source" :disabled="busy" @change="diff=undefined">
          <option value="models.dev">models.dev</option><option value="newapi">New API · BaseLLM</option>
        </select>
        <button :disabled="busy || !rows.length" @click="sync()"><RefreshCw/>预览差异</button>
      </template>
      <select v-if="page==='usage' && !firstUse" class="period" aria-label="时间范围" :value="days" @change="changeRange(Number(($event.target as HTMLSelectElement).value))">
        <option value="1">过去 24 小时</option><option value="7">过去 7 天</option><option value="30">过去 30 天</option><option value="0">全部时间 · 明细</option>
      </select>
      <button v-if="isUsage" class="refresh" title="刷新" :disabled="busy" @click="load()"><RefreshCw :class="{spin:busy && !refreshing}"/><span>刷新</span></button>
      <button v-if="actions[page] && (page!=='keys' || canCreateKey)" class="primary" @click="edit(page)"><Plus/>{{ actions[page] }}</button>
      <button v-if="page === 'overview' && canCreateKey && !firstUse" class="primary" @click="edit('keys')"><Plus/>创建密钥</button>
    </div>
    <ActivityReport v-if="isUsage" :page="page" :usage="usage" :first-use="firstUse" :busy="busy" @create="edit('keys')" @range="changeRange"/>
    <section class="panel details" v-else-if="page === 'billing'"><Wallet/><p>当前可用余额</p><h1>{{ money(available) }}</h1><p>冻结中 {{ money(store.user?.frozen || 0) }} · 总余额 {{ money(store.user?.balance || 0) }}</p><p>通过兑换码为账户充值。所有项目共用此余额。</p></section>
    <section v-else-if="page==='sync'" class="panel form-section">
      <div class="row"><h3>{{source==='newapi'?'New API · BaseLLM 分档表达式':'models.dev / OpenAI · Anthropic · Google'}}</h3><div class="grow"/><button @click="showBatches">最近同步</button></div>
      <template v-if="batches"><small v-if="!batches.length">尚无同步记录</small>
        <div v-for="batch in batches" :key="batch.id" class="row"><span>{{time(batch.created_at)}} · {{batch.models}} 个模型</span><span v-if="batch.rolled_back_at">已撤销</span><button v-else class="link" :disabled="busy" @click="revertBatch(batch)">撤销该批次</button></div>
      </template>
      <template v-if="diff">
        <p v-if="diff.skipped.length">以下模型的定价规则暂不支持，已跳过：{{diff.skipped.join('、')}}</p>
        <div class="row"><b>{{diff.changes.length}} 项变化 · 已选 {{selectedModels.length}} 项（含其他页）</b>
          <button class="primary" :disabled="busy||!selectedModels.length" @click="sync(true)">应用所选 ({{selectedModels.length}})</button>
          <button :disabled="busy||!selectedModels.length" @click="selectedModels=[]">清空选择</button>
          <button :disabled="busy" @click="diff=undefined">取消</button>
        </div>
        <input v-if="diff.changes.length" type="search" v-model="syncSearch" placeholder="搜索有变化的模型"/>
        <small v-if="!filteredChanges.length">{{diff.changes.length?'没有符合搜索条件的模型':'没有可应用的价格变化'}}</small>
        <Paged v-else :items="filteredChanges" :reset="syncSearch" v-slot="{items}"><div class="scroll"><table><thead><tr>
          <th><input type="checkbox" aria-label="全选本页" :disabled="busy" :checked="items.every(pair=>selectedModels.includes(pair.after.model))" :indeterminate="items.some(pair=>selectedModels.includes(pair.after.model)) && items.some(pair=>!selectedModels.includes(pair.after.model))" @change="togglePage(items,($event.target as HTMLInputElement).checked)"/> 本页</th>
          <th>模型</th><th>当前定价</th><th>拟应用定价</th></tr></thead><tbody>
          <tr v-for="pair in items" :key="pair.after.model">
            <td><input type="checkbox" :aria-label="pair.after.model" :disabled="busy" :value="pair.after.model" v-model="selectedModels"/></td>
            <td>{{pair.after.model}}<small>{{pair.before.source||'新增定价'}}</small></td>
            <td v-for="side in ['before','after']" :key="side">
              <template v-if="side==='after'||pair.before.source">
                <PriceBreakdown compact :item="pair[side]"/>
                <details v-if="pair[side].expression" class="price-rule"><summary>查看规则</summary>
                  <PriceBreakdown v-if="pair[side].price_breakdown?.length>1" :item="pair[side]"/>
                  <code>{{pair[side].expression}}</code>
                </details>
              </template><span v-else>未定价</span>
            </td>
          </tr>
        </tbody></table></div></Paged>
      </template>
      <p>按上游对外模型名精确匹配。预览只列出有变化的模型，应用时仅替换已勾选模型的计价规则，保留手动定价和工具单价。未匹配的模型可在 <RouterLink class="link" to="/prices">模型定价</RouterLink> 中补充。</p>
      <Paged v-if="!diff" :items="rows" v-slot="{items}">
      <div class="scroll"><table><thead><tr><th>模型</th><th>同步策略</th><th>上次更新</th></tr></thead>
        <tbody><tr v-for="entry in items" :key="entry.model"><td>{{ entry.model }}</td><td>{{ entry.source==='manual' ? '保留手动价格' : entry.source ? '更新参考价格' : '尝试匹配' }}</td><td>{{ time(entry.updated_at) }}</td></tr></tbody>
      </table></div>
      </Paged>
      <p v-if="!rows.length">请先在上游中添加模型。</p>
    </section>
    <template v-else>
      <div class="row panel endpoint" v-if="page === 'keys'"><span>Base URL</span><code>{{ store.endpoint }}</code><button class="icon" @click="store.copy(store.endpoint)"><Copy/></button></div>
      <section class="panel" v-if="rows.length">
        <div class="panel-title row"><div class="field search"><Search/><input v-model="filter" placeholder="搜索列表…"></div><label class="check" v-if="page === 'prices'"><input type="checkbox" v-model="unpriced">仅未定价</label><div class="grow"></div><small>共 {{ visibleRows.length }} 条</small></div>
        <Paged v-if="visibleRows.length" :items="visibleRows" :reset="filter+unpriced" v-slot="{items}">
        <div class="scroll"><table><thead><tr><th v-for="label in headings[page]" :key="label">{{ label }}</th><th></th></tr></thead>
        <tbody><tr v-for="item in items" :key="item.id || item.model">
          <template v-if="page==='keys'"><td>{{ item.name }}<small>{{money(item.spent)}} / {{item.spending_limit==null?'不限':money(item.spending_limit)}}</small></td><td>{{item.creator}}</td><td><code>{{ item.key_prefix }}…</code></td><td>{{ time(item.last_used_at) }}<small v-if="item.expires_at">{{ Date.parse(item.expires_at)<=Date.now()?'已过期':'有效至 '+time(item.expires_at) }}</small></td></template>
          <template v-if="page==='channels'"><td>{{ item.name }}</td><td>{{ item.description || '—' }}</td><td>× {{ item.multiplier }}</td></template>
          <template v-if="page==='upstreams'"><td>{{ item.name }}</td><td>{{ store.channels.find(channel => channel.id === item.channel_id)?.name }}</td><td><span :title="item.models.join(', ')">{{ item.models.length }} 个模型</span></td><td>{{ item.priority }} / {{ item.weight }}</td></template>
          <td v-if="['keys','channels','upstreams'].includes(page)"><span class="badge" :class="{good:item.enabled}">{{ item.enabled ? '启用' : '已停用' }}</span></td>
          <template v-if="page==='prices'"><td>{{ item.model }}</td><td colspan="4" v-if="item.expression"><PriceBreakdown compact :item="item"/><details class="price-rule"><summary>查看公式</summary><code>{{item.expression}}</code></details></td><template v-else><td>{{ item.source ? money(item.input_price) : '—' }}<small v-if="item.cached_price!=null">缓存 {{money(item.cached_price)}}</small><small v-if="item.tiers?.length">{{item.tiers.length}} 个阶梯</small></td><td>{{ item.source ? money(item.output_price) : '—' }}</td><td>{{item.image_input_price==null?'—':money(item.image_input_price)}}</td><td>{{item.per_image==null?'—':money(item.per_image)}}</td></template><td><span class="badge" :class="{warn:!item.source}">{{ item.source || '未定价' }}</span></td></template>
          <template v-if="page==='codes'"><td><code>{{ item.code }}</code></td><td>{{ money(item.amount) }}</td><td>{{ time(item.created_at) }}</td><td>{{ item.username || '未使用' }}</td></template>
          <template v-if="page==='users'"><td>{{ item.username }}</td><td>{{ item.email }}</td><td>{{ item.role === 'admin' ? '管理员' : '用户' }}</td><td>{{ money(item.balance) }}</td><td>{{ item.suspended ? '已停用' : '正常' }}</td></template>
          <td><div class="row">
            <template v-if="page==='keys'"><RouterLink class="link" :to="`${keyListPath}/${item.id}`">{{item.can_manage?'管理':'查看详情'}}</RouterLink><button v-if="item.can_manage" class="link" @click="toggle(item)">{{ item.enabled ? '停用' : '启用' }}</button></template>
            <template v-else-if="page==='codes'"><button class="link" @click="store.copy(item.code)">复制</button><button class="link" :disabled="busy" @click="removeCodes(item)">删除</button></template>
            <template v-else>
              <button v-if="page==='upstreams'" class="link" @click="edit('probe',item)"><Activity/>测活</button>
              <button class="link" @click="edit(page,item)"><Pencil/>编辑</button>
              <button v-if="page==='channels'||page==='upstreams'||(page==='prices'&&item.source)" class="link" :disabled="busy" @click="archive(item)">归档</button>
              <button v-if="page==='users' && item.id!==store.user?.id" class="link" :disabled="busy" @click="removeUser(item)">删除</button>
            </template>
          </div></td>
        </tr></tbody></table></div>
        </Paged>
        <p class="blank" v-else>没有匹配的记录。<button class="link" @click="filter='';unpriced=false">清除筛选</button></p>
      </section>
      <section v-else class="empty">
        <component :is="pages[page][1]"/>
        <h2>{{ ({keys:'尚未创建 API 密钥',channels:'尚未配置渠道',upstreams:'尚未添加上游',prices:'尚无模型价格',codes:'尚未生成兑换码'} as Record<string,string>)[page] || '暂无记录' }}</h2>
        <p v-if="page==='keys'">新密钥将使用「{{ store.project?.channel }}」渠道。完整密钥仅在创建时显示一次。</p>
        <p v-else-if="page==='upstreams' && !hasChannels"><RouterLink class="link" to="/channels">请先创建或启用渠道</RouterLink></p>
        <p v-else-if="page==='prices'">添加上游模型后可同步参考价格，也可以手动设置单价。</p>
      </section>
    </template>
    </template>
    <template #dialogs>
      <ManualProbe v-if="dialog?.type==='probe'" :upstream="dialog.item" @close="dialog=undefined"/>
      <Editor v-else-if="dialog" :type="dialog.type" :item="dialog.item" @close="dialog=undefined" @saved="load()"/>
    </template>
  </ConsoleLayout>
</template>
