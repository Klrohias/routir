<script setup lang="ts">
import Paged from '../components/common/Paged.vue'
import {computed,onMounted,onUnmounted,ref,watch,reactive} from 'vue'
import {useRoute,useRouter} from 'vue-router'
import {Search,Copy,ArrowLeft,RefreshCw} from 'lucide-vue-next'
import { api } from '../api/client'
import { useWorkspaceStore } from '../stores/workspace'
import { money } from '../utils/format'
import type { Row } from '../types/workspace'
import {summarize,protocols,ms} from '../utils/monitor'
import Availability from '../components/monitoring/Availability.vue'
const store=useWorkspaceStore(),route=useRoute(),router=useRouter()
const catalog=ref<Row[]>([]),samples=ref<Row[]>([]),upstreams=ref<Row[]>([])
const search=ref(''),protocol=ref(''),source=ref('')
const channels=computed(()=>{
  const counts=new Map<string,number>()
  for(const entry of catalog.value) counts.set(entry.channel_id,(counts.get(entry.channel_id)??0)+1)
  return store.channels.filter(entry=>entry.enabled).map(entry=>({id:entry.id,name:entry.name,count:counts.get(entry.id)??0}))
})
const channel=computed(()=>channels.value.find(entry=>entry.id===route.query.channel)?.id
  ?? channels.value.find(entry=>entry.count)?.id ?? channels.value[0]?.id)
function switchChannel(id:string){
  protocol.value=''
  router.replace({path:'/catalog',query:{channel:id}})
}
const model=computed(()=>String(route.query.model||''))
const selected=computed(()=>catalog.value.find(m=>model.value===m.model&&m.channel_id===route.query.channel))
const updated=ref(0),loading=ref(false),error=ref(false)
const tokens=reactive({p:1000,c:250,cr:0,img:0,image_count:1})
const cost=ref<Row>()
const calcProtocol=ref('')
const matching=(r:Row)=>!protocol.value||r.protocol===protocol.value
const visible=computed(()=>catalog.value.filter(m=>model.value?m.model===model.value:
  channel.value===m.channel_id&&m.model.toLowerCase().includes(search.value.toLowerCase())))
const modes=computed(()=>Array.from(new Set(visible.value.flatMap(protocols))))
const rows=computed(()=>{
  const groups=new Map<string,Row[]>()
  for(const r of samples.value.filter(matching)){
    const k=r.channel_id+r.model
    if(!groups.has(k))groups.set(k,[])
    groups.get(k)!.push(r)
  }
  return visible.value.filter(m=>!protocol.value||protocols(m).includes(protocol.value))
    .map((item:Row)=>({item,...summarize(groups.get(item.channel_id+item.model)||[])}))
})
const current=computed(()=>samples.value.filter(r=>r.channel_id===selected.value?.channel_id&&matching(r)))
const providers=computed<Row[]>(()=>{
  const groups=new Map<string,Row[]>()
  for(const r of upstreams.value.filter(r=>r.channel_id===selected.value?.channel_id&&matching(r))){
    const k=r.upstream_id+r.protocol
    if(!groups.has(k))groups.set(k,[])
    groups.get(k)!.push(r)
  }
  return Array.from(groups.values(),a=>({...a[0],...summarize(a)}))
})
let version=0,timer:number,trial=0
async function load(){
  const ticket=++version
  loading.value=true
  const params={source:source.value||undefined,model:model.value||undefined}
  try{
    const [models,data,details]=await Promise.all([
      api.get('/catalog'),api.get('/monitor',{params}),
      store.admin&&model.value?api.get('/monitor',{params:{...params,upstreams:true}}):null
    ])
    if(ticket!==version)return
    catalog.value=models.data;samples.value=data.data;upstreams.value=details?.data||[]
    updated.value=Date.now();error.value=false
  }catch(e){if(ticket===version){error.value=true;store.fail(e)}}
  finally{if(ticket===version)loading.value=false}
}
function open(item:Row){
  if(protocol.value&&!protocols(item).includes(protocol.value))protocol.value=''
  router.push({path:'/catalog',query:{model:item.model,channel:item.channel_id}})
}
watch([model,source],()=>{samples.value=[];upstreams.value=[];load()})
watch([()=>selected.value?.channel_id,model,protocol,()=>selected.value?.protocols.join(',')],()=>{
  if(selected.value)calcProtocol.value=protocol.value||selected.value.protocols[0]
})
watch([tokens,calcProtocol,()=>selected.value?.channel_id,model,()=>selected.value?.expression],()=>{trial++;cost.value=undefined})
async function calculate(){
  const ticket=++trial
  try{
    const res=await api.post('/catalog/estimate',{channel_id:selected.value?.channel_id,model:model.value,protocol:calcProtocol.value,tokens})
    if(ticket===trial)cost.value=res.data
  }catch(e){store.fail(e)}
}
onMounted(()=>{load();timer=window.setInterval(()=>{if(!loading.value&&!document.hidden)load()},30000)})
onUnmounted(()=>{version++;clearInterval(timer)})
</script>
<template>
  <div class="row title">
    <button v-if="model" class="icon" aria-label="返回模型目录" @click="router.push({path:'/catalog',query:{channel}})"><ArrowLeft/></button>
    <h1>{{model||'模型目录'}}</h1><button v-if="model" class="icon" title="复制模型名称" @click="store.copy(model)"><Copy/></button><span v-else class="count">{{rows.length}}</span>
    <div class="grow"/><small v-if="updated">{{new Date(updated).toLocaleTimeString()}} 更新</small>
    <button class="icon" :disabled="loading" title="刷新监控" @click="load"><RefreshCw :class="{spin:loading}"/></button>
    <RouterLink v-if="store.admin" to="/monitor" class="button">监控设置</RouterLink>
  </div>
  <nav v-if="!model" class="channels" aria-label="模型渠道">
    <button v-for="entry in channels" :key="entry.id" :aria-pressed="channel===entry.id" @click="switchChannel(entry.id)">
      {{entry.name}}<span>{{entry.count}}</span>
    </button>
  </nav>
  <div class="row tools">
    <template v-if="!model">
      <div class="field search"><Search/><input type="search" v-model.trim="search" placeholder="搜索模型名称"></div>
    </template>
    <select v-else-if="selected" aria-label="切换渠道" :value="selected.channel_id" @change="open(visible.find(m=>m.channel_id===($event.target as HTMLSelectElement).value)!)"><option v-for="m in visible" :key="m.channel_id" :value="m.channel_id">{{m.channel}}</option></select>
    <select v-model="protocol" aria-label="筛选协议"><option value="">全部协议</option><option v-for="p in new Set([...modes,...(protocol?[protocol]:[])])" :key="p">{{p}}</option></select>
    <select v-model="source" aria-label="监控来源"><option value="">全部来源</option><option value="passive">真实请求</option><option value="active">主动探测</option></select>
  </div>
  <p v-if="error" role="alert">监控更新失败，数据可能已过期。<button class="link" @click="load">重试</button></p>
  <p v-else-if="loading&&!updated" class="blank">正在加载模型目录…</p>
  <p v-else-if="model&&!selected" class="blank">该模型在此渠道暂不可用</p>
  <template v-if="selected">
    <Availability :samples="current" :updated="updated"/>
    <div class="form-grid info">
      <div>
        <h3>模型能力</h3>
        <p>{{selected.capabilities.join(' · ')||'未标注扩展能力'}}</p>
        <small>扩展能力仅展示该渠道所有可用上游共同标注的项目。</small>
        <h3>计价规则 · 渠道倍率 × {{selected.multiplier}}</h3>
        <pre v-if="selected.expression">{{selected.expression}}</pre>
        <template v-else>
          <p>基础单价 / 百万 tokens</p>
          <p>输入 {{money(selected.input_price)}}　缓存 {{money(selected.cached_price??selected.input_price)}}　输出 {{money(selected.output_price)}}　图片输入 {{money(selected.image_input_price??selected.input_price)}}</p>
          <p v-if="selected.per_image!=null">生图按张 {{money(selected.per_image)}}</p>
          <p v-for="tier in selected.tiers" :key="tier.threshold">输入 ≥ {{tier.threshold}} tokens　× {{tier.factor}}</p>
        </template>
      </div>
      <form class="estimate" @submit.prevent="calculate">
        <h3>费用试算</h3>
        <select aria-label="试算协议" v-model="calcProtocol"><option v-for="mode in protocols(selected)" :key="mode">{{mode}}</option></select>
        <div class="row"><label>总输入<input type="number" required min="0" v-model.number="tokens.p"></label><label>总输出<input type="number" required min="0" v-model.number="tokens.c"></label></div>
        <div class="row"><label>缓存命中<input type="number" required min="0" :max="tokens.p" v-model.number="tokens.cr"></label><label>图片输入<input type="number" required min="0" :max="tokens.p" v-model.number="tokens.img"></label></div>
        <label v-if="calcProtocol.startsWith('images/')">图片张数<input type="number" min="1" required v-model.number="tokens.image_count"></label>
        <div class="row"><button>试算费用</button><b v-if="cost">{{money(cost.usd)}} {{cost.tier}}</b></div>
        <small>已含渠道倍率。按当前时刻和空请求参数估算，未填细项按 0 计算。</small>
      </form>
    </div>
    <h3>渠道对比</h3>
  </template>
  <Paged v-if="rows.length" :items="rows" :reset="JSON.stringify([model,channel,protocol,source,search])" v-slot="{items}">
  <div class="scroll"><table>
    <thead><tr><th>{{model?'渠道':'模型'}}</th><th>24h 状态</th><th>可用率</th><th>平均首字</th><th>平均耗时</th><th>输出速度</th><th>输入 / 缓存 / 输出</th><th>生图 / 张</th></tr></thead>
    <tbody><tr v-for="r in items" :key="r.item.channel_id+r.item.model" :class="{active:selected===r.item}">
      <td><button class="link" @click="open(r.item)">{{model?r.item.channel:r.item.model}}</button>
        <button v-if="!model" class="icon" title="复制模型名称" @click="store.copy(r.item.model)"><Copy/></button>
        <small v-if="model">× {{r.item.multiplier}}</small>
      </td>
      <td><span class="health" :class="r.state">{{r.status}}</span><small>{{r.n}} 个样本</small></td>
      <td>{{r.percent}}</td><td>{{ms(r.first)}}</td><td>{{ms(r.latency)}}</td><td>{{r.speed==null?'—':r.speed+' t/s'}}</td>
      <td v-if="r.item.expression" colspan="2"><details class="price-rule"><summary>计价表达式 × {{r.item.multiplier}}</summary><code>{{r.item.expression}}</code></details></td>
      <template v-else><td>{{[r.item.input_price,r.item.cached_price??r.item.input_price,r.item.output_price].map(v=>money(v*r.item.multiplier)).join(' / ')}}<small>图片输入 {{money((r.item.image_input_price??r.item.input_price)*r.item.multiplier)}}</small></td>
      <td>{{r.item.per_image==null?'—':money(r.item.per_image*r.item.multiplier)}}</td></template>
    </tr></tbody>
  </table></div>
  </Paged>
  <p v-else-if="!loading&&!error&&!model" class="blank">没有匹配的可用模型</p>
  <template v-if="store.admin&&selected">
    <h3>上游明细 · 仅管理员可见</h3>
    <Paged v-if="providers.length" :items="providers" :reset="route.fullPath" v-slot="{items}">
    <div class="scroll"><table><thead><tr><th>上游</th><th>协议</th><th>可用率</th><th>样本</th><th>平均首字</th><th>平均耗时</th></tr></thead>
      <tbody><tr v-for="u in items" :key="u.upstream_id+u.protocol"><td>{{u.upstream}}</td><td>{{u.protocol}}</td><td>{{u.percent}}</td><td>{{u.n}}</td><td>{{ms(u.first)}}</td><td>{{ms(u.latency)}}</td></tr></tbody>
    </table></div>
    </Paged>
    <p v-else>暂无上游样本</p>
  </template>
  <p class="notes">每 30 秒更新最近 24 小时的样本。成功率 ≥ 99% 为正常，90% 至 99% 为波动，低于 90% 为异常。首字仅统计流式响应，速度按实报输出 tokens / 成功请求总耗时计算。表中单价已含渠道倍率，按每百万 tokens 计。</p>
</template>
<style scoped>
.channels{display:flex;gap:18px;overflow-x:auto;border-bottom:1px solid var(--line);margin-bottom:20px}
.channels button{background:none;border:0;border-radius:0;box-shadow:none;border-bottom:2px solid transparent;color:var(--sub);padding:10px 4px;flex:none}
.channels button[aria-pressed=true]{color:var(--accent);border-color:currentColor}
.channels span{font-size:12px;background:var(--wash);padding:2px 7px;border-radius:9px}
.tools{flex-wrap:wrap}.tools select{width:auto}
h1{overflow-wrap:anywhere}h3{margin:24px 0 12px}
.info{margin:24px 0}.info p,.info small{overflow-wrap:anywhere}
.estimate{display:grid;gap:14px;background:var(--wash);padding:20px;border-radius:8px}
.estimate h3,.info h3:first-child{margin:0 0 8px}
pre{white-space:pre-wrap;overflow-wrap:anywhere;background:var(--wash);padding:14px}
.notes{font-size:12px;margin-top:20px}
.active{background:var(--wash)}
td .icon{padding:3px;margin-left:6px}
</style>
