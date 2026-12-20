<script setup lang="ts">
import {computed,onMounted,onUnmounted,ref} from 'vue'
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
const series=ref<Row[]>([]),step=ref(300),metric=ref('requests'),hover=ref<number>()
const metrics={requests:'请求量',tokens:'Tokens',revenue:'净消费',failures:'异常与拒绝'}
const values=computed(()=>series.value.map(row=>Number(row[metric.value])))
const peak=computed(()=>Math.max(0,...values.value))
const highest=computed(()=>values.value.indexOf(peak.value))
const format=(value:number)=>metric.value==='revenue'?money(value):value.toLocaleString()
const pos=(index:number)=>1000*index/Math.max(1,values.value.length-1)
const height=(value:number)=>170-155*value/(peak.value||1)
const points=computed(()=>values.value.map((value,index)=>`${pos(index)},${height(value)}`).join(' '))
function inspect(event:PointerEvent){
  const rect=(event.currentTarget as SVGElement).getBoundingClientRect()
  hover.value=Math.round((event.clientX-rect.left)/rect.width*(values.value.length-1))
}
let timer:number
async function load(){
  if(loading.value)return
  loading.value=true
  try{
    const {data}=await api.get('/ops/dashboard',{params:{days:days.value}})
    stats.value=data.totals
    series.value=data.series
    step.value=data.step
    hover.value=undefined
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
    <section v-if="series.length" class="panel form-section trend">
      <div class="row"><h3>用量趋势</h3><small>每 {{step/60}} 分钟</small><div class="grow"/><select aria-label="趋势指标" v-model="metric"><option v-for="(name,key) in metrics" :key="key" :value="key">{{name}}</option></select></div>
      <div class="row"><b>峰值 {{format(peak)}}</b><small v-if="peak">{{time(series[highest].stamp)}} 起</small><div class="grow"/><span v-if="hover!=null&&series[hover]">{{time(series[hover].stamp)}} · {{format(values[hover])}}</span></div>
      <svg viewBox="0 0 1000 180" preserveAspectRatio="none" @pointermove="inspect" @pointerleave="hover=undefined" role="img" :aria-label="`趋势峰值 ${format(peak)}`">
        <path v-for="line in [15,67,119,170]" :key="line" :d="`M0 ${line}h1000`" stroke="var(--line)"/>
        <polygon :points="`0,170 ${points} 1000,170`" fill="var(--accent)" opacity=".09"/>
        <polyline :points="points" fill="none" stroke="var(--accent)" stroke-width="2" vector-effect="non-scaling-stroke"/>
        <circle v-if="peak" :cx="pos(highest)" cy="15" r="5" fill="var(--accent)"/>
        <path v-if="hover!=null" :d="`M${pos(hover)} 0v170`" stroke="currentColor" stroke-dasharray="4 4"/>
      </svg>
      <div class="row"><small>{{time(series[0].stamp)}}</small><div class="grow"/><small>{{time(series.at(-1)?.stamp) }} 起</small></div>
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
.trend{margin:24px 0}.trend svg{width:100%;height:190px;cursor:crosshair}.trend select{width:auto}.trend .row{flex-wrap:wrap}
.metrics{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,215px),1fr));border-block:1px solid var(--line);gap:20px;padding:22px 0}
.metrics b{display:block;font-size:clamp(20px,2vw,28px);letter-spacing:-.035em;overflow-wrap:anywhere;margin:5px 0}
nav{gap:28px;flex-wrap:wrap;padding:16px;background:var(--wash);margin-bottom:34px;font-size:13px}nav b{margin-left:8px}
a:hover{color:var(--accent)}.incident{margin:16px 0 28px;flex-wrap:wrap}p{font-size:13px;margin:10px 0 18px}
</style>
