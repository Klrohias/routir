<script setup lang="ts">
import {computed,onMounted,ref,watch} from 'vue'
import {api} from '../../api/client'
import {useWorkspaceStore} from '../../stores/workspace'
import ToolRates from '../../components/common/ToolRates.vue'
import {money} from '../../utils/format'
import Paged from '../../components/common/Paged.vue'

type Rates=Record<string,number>
type Model={model:string,tools:Rates,effective:Rates}
const store=useWorkspaceStore()
const defaults=ref<Rates>({})
const draft=ref<Record<string,number|''>>({})
const models=ref<Model[]>([])
const busy=ref(false)
const ready=ref(false)
const tool=ref('')
const names=computed(()=>Array.from(new Set([...Object.keys(defaults.value),...models.value.flatMap(row=>Object.keys(row.tools))])))
const query=ref('')
const match=ref('contains')
const selected=ref<string[]>([])
const mode=ref('custom')
const amount=ref<number|''>('')
const format=(value:number)=>value?money(value):'免费'
const pattern=computed(()=>{
  if(match.value!=='regex')return null
  try{return new RegExp(query.value,'i')}catch{return null}
})
const filtered=computed(()=>models.value.filter(row=>{
  const name=row.model.toLowerCase()
  const text=query.value.toLowerCase()
  if(match.value==='regex')return pattern.value?.test(row.model)
  return match.value==='prefix'?name.startsWith(text):name.includes(text)
}))
const changes=computed(()=>Object.fromEntries(Object.entries(draft.value)
  .filter(([key,value])=>value!==defaults.value[key] && !(value==='' && defaults.value[key]==null))
  .map(([key,value])=>[key,value===''?null:value])))
const other=computed(()=>tool.value==='google_search'?'google_search_grounded_prompt':
  tool.value==='google_search_grounded_prompt'?'google_search':'')
const next=computed(()=>mode.value==='inherit'?null:mode.value==='free'?0:Number(amount.value))
watch(tool,()=>{selected.value=[];amount.value='';mode.value='custom'})
async function refresh(){
  const {data}=await api.get('/prices/tools')
  defaults.value=data.defaults
  draft.value={...data.defaults}
  models.value=data.models
  ready.value=true
}
async function save(global:boolean){
  const prices:Record<string,number|null>=global?changes.value:{[tool.value]:next.value}
  if(!global && other.value && next.value)prices[other.value]=null
  if(!global && !confirm('更新 '+selected.value.length+' 个模型的「'+tool.value+'」定价？'+
    (other.value && next.value?'将清除这些模型另一种 Google 搜索计费方式的覆盖。':'')))return
  busy.value=true
  try{
    await api.post('/prices/tools',global?{scope:'global',prices}:{scope:'models',models:selected.value,prices})
    selected.value=[]
    store.notify(global?'全局工具价格已更新':'模型工具价格已更新')
    await refresh()
  }catch(error){store.fail(error)}finally{busy.value=false}
}
onMounted(()=>refresh().catch(error=>store.fail(error)))
</script>

<template>
  <div v-if="ready" class="pricing">
    <form class="panel form-section" @submit.prevent="save(true)">
      <div class="row"><h3>全局默认价格</h3><div class="grow"/><button class="primary" :disabled="busy||!Object.keys(changes).length">保存默认价</button></div>
      <p>按工具名精确匹配，美元 / 千次，另乘渠道倍率。添加或移除后请保存。google_search 和 google_search_grounded_prompt 只能选择一种正价。</p>
      <ToolRates global :prices="draft" :disabled="busy"/>
    </form>
    <form class="panel form-section" @submit.prevent="save(false)">
      <h3>模型覆盖</h3>
      <p v-if="!models.length">请先在 <RouterLink class="link" to="/prices">模型定价</RouterLink> 中为模型设置基础价或表达式。</p>
      <template v-else>
        <div class="row">
          <input aria-label="工具名" v-model.trim="tool" placeholder="输入或选择工具名" list="existing-tools">
          <datalist id="existing-tools"><option v-for="key in names" :key="key" :value="key"/></datalist>
          <span v-if="tool">全局 {{format(defaults[tool])}} / 千次</span>
          <div class="grow"/>
          <select aria-label="匹配方式" v-model="match"><option value="contains">名称包含</option><option value="prefix">前缀</option><option value="regex">正则</option></select>
          <input type="search" v-model="query" placeholder="筛选模型">
        </div>
        <div class="row">
          <button type="button" :disabled="!filtered.length" @click="selected=filtered.map(row=>row.model)">选中匹配项 ({{filtered.length}})</button>
          <button type="button" @click="selected=[]">清空选择</button>
          <div class="grow"/>
          <select v-model="mode" aria-label="覆盖方式"><option value="custom">自定义价格</option><option value="free">免费</option><option value="inherit">恢复继承</option></select>
          <input v-if="mode==='custom'" type="number" min="0" step="any" required v-model.number="amount" placeholder="美元 / 千次">
          <button class="primary" :disabled="busy||!tool||!selected.length||!!Object.keys(changes).length">应用所选 ({{selected.length}})</button>
        </div>
        <small v-if="Object.keys(changes).length">请先保存全局价格，再应用模型覆盖。</small>
        <p v-if="!filtered.length">{{match==='regex'&&!pattern?'正则表达式无效':'没有匹配的模型'}}</p>
        <Paged v-else :items="filtered" :reset="query+match" v-slot="{items}">
          <div class="scroll"><table><thead><tr><th>模型</th><th>价格来源</th><th>生效价 / 千次</th><th>拟应用价 / 千次</th></tr></thead>
            <tbody><tr v-for="row in items" :key="row.model">
              <td><label class="row"><input type="checkbox" :value="row.model" v-model="selected">{{row.model}}</label></td>
              <td>{{row.tools[tool]!=null?(row.tools[tool]===0?'免费':'自定义'):row.tools[other]>0?'另一方式计费':'继承全局'}}</td>
              <td>{{format(row.effective[tool])}}</td>
              <td>{{selected.includes(row.model)&&(mode!=='custom'||amount!=='')?format(next??(row.tools[other]>0?0:defaults[tool])):'—'}}</td>
            </tr></tbody>
          </table></div>
        </Paged>
      </template>
    </form>
  </div>
</template>

<style scoped>
.pricing{display:grid;gap:20px;grid-template-columns:minmax(0,1fr)}
.row{flex-wrap:wrap;align-items:center}
.row select,.row input{width:auto;max-width:100%}
p{color:var(--sub);font-size:13px}
h3{margin:0}
</style>
