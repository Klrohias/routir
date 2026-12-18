<script setup lang="ts">
import {computed, onMounted, onUnmounted, reactive, ref} from 'vue'
import {Plus,Trash2,RefreshCw} from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import { time } from '../../utils/format'
import type { Row } from '../../types/workspace'
import {presets,probeProtocols} from '../../utils/monitor'
import Paged from '../../components/common/Paged.vue'

const store=useWorkspaceStore()
const providers=ref<Row[]>([])
const settings=reactive({enabled:false,interval_seconds:300,timeout_seconds:20})
const targets=ref<Row[]>([])
const busy=ref(false)
const loaded=ref(false)
const running=ref(false)
const recent=ref<Row[]>([])
const key=(t:Row)=>JSON.stringify([t.channel_id,t.upstream_id,t.model,t.protocol])
const latest=(t:Row)=>recent.value.find(r=>key(r)===key(t))
const enabled=computed(()=>providers.value.filter(u=>u.enabled&&store.channels.some(c=>c.enabled&&c.id===u.channel_id)))
const provider=(t:Row)=>enabled.value.find(u=>u.id===t.upstream_id && t.channel_id===u.channel_id)
const channelName=(id:string)=>store.channels.find(c=>c.id===id)?.name
function protocols(t:Row):string[]{
  return probeProtocols(provider(t),t.model)
}
function preset(t:Row){t.text=JSON.stringify(presets[t.protocol]||{},null,2)}
function selectModel(t:Row){t.protocol=protocols(t)[0];preset(t)}
function selectProvider(t:Row){
  const u=enabled.value.find(u=>u.id===t.upstream_id)
  t.channel_id=u?.channel_id;t.model=u?.models[0];selectModel(t)
}
function add(){
  const t:Row={upstream_id:enabled.value[0].id}
  selectProvider(t);targets.value.unshift(t)
}
let timer:number
async function refresh(full=false){
  try{
    const {data}=await api.get('/monitor/config')
    running.value=data.enabled
    recent.value=data.targets
    if(full){
      providers.value=(await api.get('/upstreams')).data
      for(const k of Object.keys(settings) as (keyof typeof settings)[]) Object.assign(settings,{[k]:data[k]})
      targets.value=data.targets.map((t:Row)=>({...t,text:JSON.stringify(t.body,null,2)}))
      loaded.value=true
    }
  }catch(err){store.fail(err)}
}
async function save(){
  const invalid=targets.value.findIndex(target=>!target.text.trim()||!protocols(target).includes(target.protocol)||!provider(target)?.models.includes(target.model))
  if(invalid>=0)return store.notify(`请检查目标 ${invalid+1} 的上游、模型、协议和请求内容`)
  busy.value=true
  try{
    const rows=targets.value.map(({channel_id,upstream_id,model,protocol,text})=>({channel_id,upstream_id,model,protocol,body:JSON.parse(text)}))
    if(rows.some(t=>t.protocol==='images/edits' && t.body.images?.[0]?.image_url===''))return store.notify('请填写图片编辑的参考图地址')
    await api.put('/monitor/config',{...settings,targets:rows})
    store.notify('监控设置已保存')
    await refresh(true)
  }catch(e){if(e instanceof SyntaxError)store.notify('请检查探测请求的 JSON 格式');else store.fail(e)}
  finally{busy.value=false}
}
async function stop(){
  busy.value=true
  try{await api.post('/monitor/stop');settings.enabled=false;await refresh();store.notify('已停止后续探测')}
  catch(e){store.fail(e)}finally{busy.value=false}
}
onMounted(()=>{refresh(true);timer=window.setInterval(()=>{if(!document.hidden&&!busy.value&&loaded.value)refresh()},15000)})
onUnmounted(()=>clearInterval(timer))
</script>
<template>
  <div class="title row"><h1>模型监控</h1><span class="grow"/><RouterLink class="link" to="/catalog">查看模型目录 →</RouterLink></div>
  <div v-if="!loaded" class="blank"><button @click="refresh(true)">重新加载</button></div>
  <form v-else class="form-grid" @submit.prevent="save">
    <div>
      <section class="form-section">
        <div class="row"><h3>主动探测</h3><span class="badge" :class="{good:running}">{{running?'运行中':'已关闭'}}</span><div class="grow"/><button type="button" v-if="running" :disabled="busy" @click="stop">立即停止调度</button></div>
        <label class="check"><input type="checkbox" v-model="settings.enabled">启用定时探测</label>
        <div class="row">
          <label>探测间隔（秒）<input type="number" min="30" max="86400" required v-model.number="settings.interval_seconds"></label>
          <label>请求超时（秒）<input type="number" min="1" :max="Math.min(300,settings.interval_seconds)" required v-model.number="settings.timeout_seconds"></label>
        </div>
      </section>
      <section class="form-section">
        <div class="row"><h3>探测目标 · {{targets.length}}</h3><div class="grow"/><button type="button" class="icon" title="刷新结果" @click="refresh()"><RefreshCw/></button><button type="button" :disabled="!enabled.length" @click="add"><Plus/>添加目标</button></div>
        <p v-if="!targets.length">{{enabled.length?'选择要探测的上游、模型和协议。':'请先创建并启用渠道和上游。'}}</p>
        <Paged :items="targets" v-slot="{items,start}" follow-add>
        <article v-for="(t,i) in items" :key="start+i">
          <div class="row"><b>目标 {{start+i+1}}</b><div class="grow"/><button type="button" class="icon" title="移除目标" @click="targets.splice(start+i,1)"><Trash2/></button></div>
          <small v-if="!provider(t)?.models.includes(t.model)||!protocols(t).includes(t.protocol)" class="invalid">路由已变更，已暂停此目标。请重新选择或移除。</small>
          <label>渠道 / 上游<select required v-model="t.upstream_id" @change="selectProvider(t)"><option v-for="u in enabled" :key="u.id" :value="u.id">{{channelName(u.channel_id)}} / {{u.name}}</option></select></label>
          <div class="row"><label>对外模型<select required v-model="t.model" @change="selectModel(t)"><option v-for="m in provider(t)?.models" :key="m">{{m}}</option></select></label>
          <label>协议<select required v-model="t.protocol" @change="preset(t)"><option v-for="p in protocols(t)" :key="p">{{p}}</option></select></label></div>
          <label>请求 JSON<textarea required v-model="t.text" rows="6" spellcheck="false"/></label>
          <small>自动填入映射后的模型和上游凭证。更改协议、模型或上游会重置请求范例。</small>
          <div v-if="latest(t)?.last" class="row report"><span class="badge" :class="latest(t)?.last.success?'good':'warn'">{{latest(t)?.last.result}}</span><small>{{latest(t)?.last.elapsed}} ms · {{time(latest(t)?.last.at)}}</small></div>
          <small v-else>暂无探测记录</small>
          <small v-if="running && latest(t)?.valid">下次计划 {{time(latest(t)?.next_run)}}</small>
        </article>
        </Paged>
        <div class="row"><button class="primary" :disabled="busy||settings.enabled&&!targets.length">保存监控设置</button></div>
      </section>
    </div>
    <div class="side-info">
      <section class="form-section"><h3>被动监控</h3><p>自动汇总真实请求。用户可在模型目录查看各渠道最近 24 小时的可用率和性能，管理员还可查看上游明细。</p></section>
      <section class="form-section"><h3>探测开销</h3><b>约 {{settings.enabled&&settings.interval_seconds?Math.round(86400/settings.interval_seconds*targets.length):0}} 次 / 天</b>
      <p>启用并保存后会向所选上游发送真实请求，可能产生供应商费用，尤其是生图请求。探测不会扣减用户余额或项目预算。</p>
      <small>请勿在请求中填写凭证和隐私数据。停止调度后，已发出的请求仍会完成。</small></section>
    </div>
  </form>
</template>
<style scoped>
article{display:grid;gap:14px;padding:18px;border:1px solid var(--line);border-radius:8px;grid-template-columns:minmax(0,1fr)}
textarea{font:12px/1.55 var(--mono);resize:vertical}
.invalid{color:#b53f10}.report{flex-wrap:wrap}
</style>
