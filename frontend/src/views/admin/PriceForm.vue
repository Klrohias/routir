<script setup lang="ts">
import {ref,reactive,watch} from 'vue'
import {ArrowLeft, X, Calculator} from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import { money } from '../../utils/format'
import Paged from '../../components/common/Paged.vue'
import type { Row } from '../../types/workspace'

const props=defineProps<{item:Row}>()
const emit=defineEmits(['saved','close'])
const store=useWorkspaceStore()
const form=reactive<Row>(JSON.parse(JSON.stringify(props.item)))
form.tiers ??= []
const tools:Row=reactive({...form.extras?.tools})
import ToolRates from '../../components/common/ToolRates.vue'
const images=ref(Object.entries<number>(form.extras?.images??{}).map(([spec,price])=>({spec,price})))
const writes=reactive<Row>({write:form.extras?.write,write_1h:form.extras?.write_1h})
const history=ref<Row[]>()
async function versions(){
  try {history.value=(await api.get('/prices/versions',{params:{model:form.model}})).data} catch(error){store.fail(error)}
}
async function restore(id:string){
  if(!confirm('用该快照覆盖当前定价？会生成新的手动价格版本。'))return
  busy.value=true
  try{await api.post(`/prices/rollback/${id}`);emit('saved')}catch(error){store.fail(error)}finally{busy.value=false}
}
const presets=[
  ['按用量','tier("base", p * 2.5 + c * 15 + cr * 0.25)'],
  ['长上下文','len <= 128000\n  ? tier("standard", p * 2 + c * 8 + cr * 0.2)\n  : tier("long", p * 4 + c * 16 + cr * 0.4)'],
  ['按次','tier("request", fixed(0.01))'],
  ['按张','tier("image", fixed(0.04)) * image_count'],
]
const expression=ref<string>(form.expression || presets[0][1])
const mode=ref(form.expression || !form.source ? 'expression':'simple')
const tokens=reactive({p:1000,c:250,cr:200,image_count:1})
const context=ref('{"body": {}, "headers": {}}')
const preview=ref<Row>()
const busy=ref(false)
const issue=ref('')
let version=0
watch([tokens,context,expression,mode],()=>{version++;preview.value=undefined;issue.value=''})
async function simulate(){
  const ticket=++version
  issue.value=''
  try {
    const {data}=await api.post('/prices/preview',{expression:expression.value,tokens,context:JSON.parse(context.value)})
    if(ticket===version) preview.value=data
  }catch(e:any){if(ticket===version)issue.value=e.response?.data?.error?.message || '请检查计价公式、用量和模拟请求 JSON'}
}
async function save(){
  busy.value=true
  try{
    const payload:Row=mode.value==='expression'?{model:form.model,expression:expression.value}:{...form,expression:null}
    payload.extras={tools:Object.fromEntries(Object.entries(tools).filter(([,value])=>value!==''))}
    if(mode.value==='simple'){
      if(new Set(images.value.map(row=>row.spec)).size!==images.value.length)return store.notify('图片规格重复')
      payload.extras.images=Object.fromEntries(images.value.map(row=>[row.spec,row.price]))
      for(const field of ['write','write_1h'])if(writes[field]!=='')payload.extras[field]=writes[field]
    }
    for(const field of ['image_input_price','per_image','cached_price']) if(payload[field]==='')payload[field]=null
    await api.post('/prices',payload)
    store.notify('已保存模型定价')
    emit('saved')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
</script>
<template>
  <div class="title row"><button class="icon" aria-label="返回模型定价" @click="emit('close')"><ArrowLeft/></button><h1>{{item.source?'编辑':'设置'}}模型定价</h1></div>
  <form id="price-save" class="form-grid" @submit.prevent="save">
    <div>
      <section class="form-section">
        <label>对外模型名称<input required maxlength="255" :readonly="!!item.model" v-model.trim="form.model"></label>
        <div class="row modes"><button type="button" :aria-pressed="mode==='expression'" @click="mode='expression'">计价表达式</button><button type="button" :aria-pressed="mode==='simple'" @click="mode='simple'">基础单价</button></div>
        <template v-if="mode==='expression'">
          <div class="row examples"><small>填入示例</small><button type="button" class="link" v-for="[label,value] in presets" :key="label" @click="expression=value">{{label}}</button></div>
          <label>表达式<textarea rows="7" maxlength="4096" required v-model="expression" spellcheck="false"/></label>
          <small>用 len 判断完整输入长度。单独计价的缓存、图片和音频会从 p 或 c 中扣除。单价按美元 / 百万 tokens 填写，fixed() 按美元 / 次填写。</small>
          <details><summary>变量和函数</summary>
            <p>p 输入 · c 输出 · cr 缓存读取 · cc / cc1h / cc12h 缓存写入 · img / img_o 图片输入和输出 · img_cr 缓存图片 · ai / ao 音频输入和输出 · image_count 图片张数</p>
            <p>支持 tier、fixed、min、max、abs、ceil、floor、has、header 和 param。可用 param("service_tier") 或 param("messages.0.role") 读取请求字段。</p>
            <p>hour、minute、weekday、month、day 接受时区名，例如 hour("Asia/Shanghai")。周日为 0。</p>
          </details>
        </template>
        <template v-else>
          <label>输入单价（美元 / 百万 tokens）<input required type="number" step="0.00000001" min="0" v-model.number="form.input_price"></label>
          <label>输出单价（美元 / 百万 tokens）<input required type="number" step="0.00000001" min="0" v-model.number="form.output_price"></label>
          <label>缓存命中单价（美元 / 百万 tokens）<input type="number" step="0.00000001" min="0" placeholder="留空沿用输入单价" v-model.number="form.cached_price"></label>
          <label>图片输入单价（美元 / 百万 tokens）<input type="number" step="0.00000001" min="0" placeholder="留空沿用输入单价" v-model.number="form.image_input_price"></label>
          <label>生图固定单价（美元 / 张）<input type="number" step="0.00000001" min="0" placeholder="留空按 tokens 计费" v-model.number="form.per_image"><small>填写后，图片生成和编辑仅按返回张数计费。无 usage 的上游建议填写。</small></label>
          <div class="row"><label>缓存写入 / 百万<input type="number" step="any" min="0" v-model.number="writes.write" placeholder="沿用输入价"></label><label>1 小时写入 / 百万<input type="number" step="any" min="0" v-model.number="writes.write_1h" placeholder="沿用写入价"></label></div>
          <div class="row"><b>画幅与质量 · 美元 / 张</b><div class="grow"/><button type="button" @click="images.push({spec:'',price:0})">添加规格</button></div>
          <small>按 size:quality 匹配，例如 1024x1024:high、1024x1024:* 或 *:low。未指定参数用 auto。</small>
          <div class="row" v-for="(row,index) in images" :key="index"><input required v-model.trim="row.spec" aria-label="图片规格" placeholder="1024x1024:high"><input aria-label="规格单价" type="number" required min="0" step="any" v-model.number="row.price"><button class="icon" type="button" @click="images.splice(index,1)"><X/></button></div>
          <div class="row"><b>输入长度阶梯</b><div class="grow"></div><button type="button" @click="form.tiers.push({threshold:(form.tiers.at(-1)?.threshold||0)+128000,factor:2})">添加阶梯</button></div>
          <small>按输入 tokens 选择达到的最高一档，倍率作用于整次 Token 费用，不影响按张计费。</small>
          <div class="row" v-for="(rule,index) in form.tiers" :key="index">
            <label>起点（含）<input type="number" min="1" required v-model.number="rule.threshold"></label>
            <label>倍率<input type="number" min="0.000001" step="0.000001" required v-model.number="rule.factor"></label>
            <button class="icon" type="button" title="移除阶梯" @click="form.tiers.splice(index,1)"><X/></button>
          </div>
        </template>
      </section>
      <section class="form-section"><h3>工具单价 · 美元 / 千次</h3><small>未配置的工具继承全局价，填 0 免费。另计渠道倍率。表达式试算不含工具费。</small>
        <ToolRates :prices="tools" :disabled="busy"/>
      </section>
      <div class="row"><button class="primary" :disabled="busy || (mode==='expression'&&!expression.trim())">保存定价</button><button type="button" @click="emit('close')">取消</button></div>
    </div>
    <div class="side-info">
      <button type="button" @click="versions">查看历史版本</button>
      <template v-if="history"><small v-if="!history.length">尚无价格记录</small><Paged v-else :items="history" v-slot="{items}"><details v-for="row in items" :key="row.revision"><summary>{{new Date(row.recorded_at).toLocaleString()}} · {{row.snapshot.source}}</summary><pre>{{JSON.stringify(row.snapshot,null,2)}}</pre><button type="button" :disabled="busy||row.revision===form.revision" @click="restore(row.revision)">{{row.revision===form.revision?'当前版本':'回滚到此版本'}}</button></details></Paged></template>
      <section v-if="mode==='expression'" class="form-section">
        <h3><Calculator/>费用试算</h3>
        <div class="row"><label>总输入<input form="price-preview" min="0" type="number" v-model.number="tokens.p"></label><label>总输出<input form="price-preview" min="0" type="number" v-model.number="tokens.c"></label></div>
        <div class="row"><label>缓存命中<input form="price-preview" min="0" :max="tokens.p" type="number" v-model.number="tokens.cr"></label><label>图片张数<input form="price-preview" min="0" type="number" v-model.number="tokens.image_count"></label></div>
        <details><summary>模拟请求</summary><textarea aria-label="模拟请求 JSON" rows="5" v-model="context"/></details>
        <button type="button" @click="simulate">试算费用</button>
        <p v-if="issue" role="alert">{{issue}}</p>
        <div v-if="preview" aria-live="polite"><h2>{{money(preview.usd)}}</h2><small>命中 {{preview.tier}} · 未乘渠道倍率</small></div>
      </section>
      <small>只应用当前选中的计价方式，保存后覆盖原规则。定价同步会保留手动价格。</small>
    </div>
  </form>
  <form id="price-preview" @submit.prevent="simulate"></form>
</template>
<style scoped>
pre{white-space:pre-wrap;overflow-wrap:anywhere}
.modes{gap:0;border-bottom:1px solid var(--line)}
.modes button{border:0;border-radius:0;border-bottom:2px solid transparent;color:var(--sub)}
.modes button[aria-pressed=true]{border-color:var(--accent);color:var(--ink);font-weight:600}
.examples{flex-wrap:wrap}
textarea{font:13px/1.8 var(--mono);resize:vertical}
summary{cursor:pointer;font-size:13px}
details>*+*{margin-top:12px}
[role=alert]{color:#ad3210}
</style>
