<script setup lang="ts">
import {onMounted,onUnmounted,ref} from 'vue'
import {RefreshCw} from 'lucide-vue-next'
import Paged from '../../components/common/Paged.vue'
import {api} from '../../api/client'
import {useWorkspaceStore} from '../../stores/workspace'
import type {Row} from '../../types/workspace'
import {money,time} from '../../utils/format'

const store=useWorkspaceStore()
const days=ref(1),loading=ref(false),updated=ref('')
const stats=ref<Row>(),models=ref<Row[]>([]),circuits=ref<Row[]>([])
const price=(value:number|null)=>value==null?'—':money(value)
let timer:number
async function load(){
  if(loading.value)return
  loading.value=true
  try{
    const {data}=await api.get('/ops/dashboard',{params:{days:days.value}})
    stats.value=data.totals
    models.value=data.breakdown
    circuits.value=data.circuits
    updated.value=new Date().toLocaleTimeString()
  }catch(error){store.fail(error)}finally{loading.value=false}
}
onMounted(()=>{load();timer=window.setInterval(()=>{if(!document.hidden)load()},30000)})
onUnmounted(()=>clearInterval(timer))
</script>

<template>
  <div class="title row">
    <h1>运营仪表盘</h1><div class="grow"/><small v-if="updated">{{updated}} 更新</small>
    <select v-model.number="days" :disabled="loading" class="period" aria-label="统计范围" @change="load">
      <option :value="1">过去 24 小时</option><option :value="7">过去 7 天</option><option :value="30">过去 30 天</option>
    </select>
    <button class="icon" title="刷新" :disabled="loading" @click="load"><RefreshCw :class="{spin:loading}"/></button>
  </div>
  <template v-if="stats">
    <section class="metrics">
      <RouterLink to="/requests"><small>请求总量</small><b>{{stats.count.toLocaleString()}}</b><small>{{stats.success.toLocaleString()}} 次完成 · {{stats.tokens.toLocaleString()}} tokens</small></RouterLink>
      <RouterLink to="/funds"><small>净消费</small><b>{{money(stats.revenue)}}</b><small>已扣除退款 {{money(stats.refunds)}}</small></RouterLink>
      <RouterLink to="/costs"><small>已知采购成本</small><b>{{money(stats.cost)}}</b><small>{{stats.unknown}} 次请求缺少成本</small></RouterLink>
      <RouterLink to="/requests?status=abnormal"><small>已知毛利润</small><b>{{price(stats.profit)}}</b><small>未收足 {{money(stats.shortfall)}} · 核查异常 →</small></RouterLink>
    </section>
    <nav class="row">
      <RouterLink to="/users">账户 <b>{{stats.users}}</b></RouterLink>
      <RouterLink to="/requests?status=active">在途请求 <b>{{stats.active}}</b></RouterLink>
      <RouterLink to="/reconcile">冻结中 <b>{{money(stats.frozen)}}</b></RouterLink>
      <RouterLink to="/controls">熔断中 <b>{{stats.circuits}}</b></RouterLink>
    </nav>
    <template v-if="circuits.length">
      <h2>熔断与恢复</h2>
      <Paged :items="circuits" v-slot="{items}"><div v-for="item in items" :key="item.name+item.model" class="row incident">
        <span class="badge warn">{{item.trial?'试运行':'熔断'}}</span>{{item.name}} / {{item.model}}<div class="grow"/><small>连续失败 {{item.failures}} 次 · {{time(item.retry_at)}} 后可试运行</small>
      </div></Paged>
    </template>
    <div class="row"><h2>上游与模型损益</h2><div class="grow"/><RouterLink class="link" to="/costs">配置采购价 →</RouterLink></div>
    <p>按请求发起时间归属。未配置采购价的请求不计入已知毛利润；断流与估算用量可能与供应商账单不同。</p>
    <Paged v-if="models.length" :items="models" :reset="String(days)" v-slot="{items}">
      <div class="scroll"><table><thead><tr><th>上游</th><th>模型</th><th>请求</th><th>净消费</th><th>已知成本</th><th>已知毛利润</th><th>缺少成本</th></tr></thead>
        <tbody><tr v-for="item in items" :key="item.upstream+item.model"><td>{{item.upstream}}</td><td>{{item.model}}</td><td>{{item.requests}}</td><td>{{money(item.revenue)}}</td><td>{{price(item.cost)}}</td><td>{{price(item.profit)}}</td><td>{{item.missing}}</td></tr></tbody>
      </table></div>
    </Paged>
    <p v-else class="blank">当前时间范围内没有已结算的调用。</p>
  </template>
</template>

<style scoped>
.metrics{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,215px),1fr));border-block:1px solid var(--line);gap:20px;padding:22px 0}
.metrics b{display:block;font-size:clamp(20px,2vw,28px);letter-spacing:-.035em;overflow-wrap:anywhere;margin:5px 0}
nav{gap:28px;flex-wrap:wrap;padding:16px;background:var(--wash);margin-bottom:34px;font-size:13px}nav b{margin-left:8px}
a:hover{color:var(--accent)}.incident{margin:16px 0 28px;flex-wrap:wrap}p{font-size:13px;margin:10px 0 18px}
</style>
