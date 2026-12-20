<script setup lang="ts">
import Paged from '../../components/common/Paged.vue'
import { computed, reactive, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { ArrowLeft, ArrowRight, Boxes, RefreshCw, Check, GitFork, Plus, Server, Trash2 } from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import type { Row } from '../../types/workspace'

const props = defineProps<{item?:Row}>()
const store = useWorkspaceStore()
const router = useRouter()
const busy = ref(false)
const form = reactive({
  name:'', channel_id:store.channels.find(channel => channel.enabled)?.id || '',
  priority:0, weight:100, enabled:true,
  api_base:'https://api.openai.com/v1', api_key:'',
  ...props.item,
  protocols:[...(props.item?.protocols || ['chat/completions','responses'])] as string[],
})
const protocols:Record<string,string>={messages:'Anthropic Messages',gemini:'Gemini GenerateContent',embeddings:'Embeddings',rerank:'Rerank','chat/completions':'Chat Completions',responses:'Responses','images/generations':'图片生成','images/edits':'图片编辑'}
const capabilities=['图片输入','音频输入','音频输出','结构化输出','工具调用','推理']
type Model = {capabilities:string[];protocols:string[];name:string;target:string;mapped:boolean}
const models = ref<Model[]>((props.item?.models || []).map((name:string) => {
  const target = Object.hasOwn(props.item?.model_mapping || {},name) ? props.item?.model_mapping[name] : ''
  return {name,target,capabilities:[...(props.item?.model_capabilities?.[name]||[])],mapped:!!target,protocols:[...(props.item?.model_protocols?.[name] || [])]}
}))
const mappings = computed(()=>models.value.filter(model=>model.mapped))
const source = ref('')
const query = ref('')
const draft = ref('')
const remote = ref<string[]>([])
const fetching = ref(false)
let revision=0
watch(()=>[form.api_base,form.api_key],()=>{revision++;remote.value=[]})
const shown = computed(()=>models.value.filter(model=>model.name.toLowerCase().includes(query.value.trim().toLowerCase())))
const candidates = computed(()=>{
  const existing = new Set(models.value.map(model=>model.name))
  return remote.value.filter(name=>!existing.has(name) && name.toLowerCase().includes(query.value.trim().toLowerCase()))
})
function add(names:string[]){
  const all = new Set(models.value.map(model=>model.name))
  const fresh = [...new Set(names)].filter(name=>name && !all.has(name))
  if(!fresh.length) return store.notify('请输入新的模型名')
  models.value.unshift(...fresh.map(name=>({name,target:'',mapped:false,capabilities:[],protocols:[]})))
  draft.value=''
  query.value=''
}
function mapModel(){
  const selected = models.value.find(model=>model.name===source.value)
  if(selected){
    selected.mapped=true
    models.value.splice(models.value.indexOf(selected),1)
    models.value.unshift(selected)
  }
  source.value=''
}
async function pull(){
  const current=revision
  fetching.value=true
  try{
    const {data}=await api.post<string[]>('/upstreams/models',{id:props.item?.id,api_base:form.api_base,api_key:form.api_key,protocol:form.protocols[0]})
    if(current!==revision)return
    remote.value=data
    query.value=''
    store.notify(data.length ? `已拉取 ${data.length} 个模型，请选择要添加的模型` : '上游未返回模型')
  }catch(error){store.fail(error)}finally{fetching.value=false}
}
const channel = computed(() => store.channels.find(item => item.id === form.channel_id))
const requiresKey = computed(() => !props.item || props.item.api_base !== form.api_base)
async function save() {
  const names = models.value.map(model => model.name)
  if (!names.length || names.includes('')) return store.notify('请填写至少一个有效模型')
  if (new Set(names).size !== names.length) return store.notify('对外模型名称不能重复')
  if (!form.protocols.length) return store.notify('请至少选择一种协议')
  const overrides=Object.fromEntries(models.value.filter(entry=>entry.protocols.length).map(entry=>[entry.name,entry.protocols]))
  if(models.value.some(entry=>entry.protocols.some(protocol=>!form.protocols.includes(protocol))))return store.notify('请先移除模型中已停用的协议')
  if(mappings.value.some(model=>!model.target))return store.notify('请补全所有映射的上游模型名')
  const mapping = Object.fromEntries(mappings.value.map(model => [model.name,model.target]))
  busy.value = true
  try {
    await api.post('/upstreams',{...form,models:names,model_mapping:mapping,model_protocols:overrides,model_capabilities:Object.fromEntries(models.value.filter(m=>m.capabilities.length).map(m=>[m.name,m.capabilities]))})
    store.notify('上游已保存')
    await router.push('/upstreams')
  } catch(error) {store.fail(error)} finally {busy.value = false}
}
</script>

<template>
  <form @submit.prevent="save">
    <div class="title row">
      <RouterLink to="/upstreams" class="icon" title="返回上游管理"><ArrowLeft/></RouterLink>
      <h1>{{ item ? '编辑上游' : '添加上游' }}</h1>
      <div class="grow"></div>
      <RouterLink to="/upstreams" class="link">取消</RouterLink>
      <button class="primary" :disabled="busy"><Check/>保存上游</button>
    </div>
    <div class="form-grid">
      <div>
        <section class="panel form-section">
          <h3><Server/>连接配置</h3>
          <label>上游名称<input required maxlength="128" v-model.trim="form.name" placeholder="例如 OpenAI 主线路"></label>
          <label>API Base URL<input required type="url" v-model.trim="form.api_base"></label>
          <label>上游 API Key<input type="password" :required="requiresKey" autocomplete="new-password" :placeholder="requiresKey ? 'sk-…' : '留空保留原密钥'" v-model.trim="form.api_key"></label>
          <div class="row protocols"><label v-for="(label,value) in protocols" :key="value" class="check"><input type="checkbox" :value="value" v-model="form.protocols">{{label}}</label></div>
        </section>
        <section class="panel form-section">
          <h3><GitFork/>路由策略</h3>
          <label>所属渠道<select required v-model="form.channel_id"><option v-if="!form.channel_id" disabled value="">选择渠道</option><option v-for="entry in store.channels" :key="entry.id" :value="entry.id" :disabled="!entry.enabled">{{ entry.name }} · ×{{ entry.multiplier }}{{entry.description?' · '+entry.description:''}}{{ entry.enabled ? '' : '（已停用）' }}</option></select></label>
          <RouterLink v-if="!store.channels.some(entry=>entry.enabled)" class="link" to="/channels">请先创建或启用渠道</RouterLink>
          <div class="row"><label>优先级<input required type="number" v-model.number="form.priority"></label><label>同级权重<input required type="number" min="1" v-model.number="form.weight"></label></div>
          <small>优先级越高越先使用；优先级相同时，按权重比例分配请求。</small>
          <label class="check"><input type="checkbox" v-model="form.enabled">启用上游</label>
        </section>
        <section class="panel form-section">
          <div class="row"><h3><Boxes/>模型 · {{ models.length }}</h3><div class="grow"></div>
            <button type="button" :disabled="fetching || !form.api_base || (requiresKey && !form.api_key)" @click="pull"><RefreshCw :class="{spin:fetching}"/>从上游拉取</button>
          </div>
          <div class="row"><input v-model="draft" placeholder="对外模型名，多个用逗号或空格分隔" @keydown.enter.prevent="add(draft.split(/[,，\s]+/))">
            <button type="button" @click="add(draft.split(/[,，\s]+/))"><Plus/>添加</button></div>
          <input v-if="models.length || remote.length" type="search" v-model="query" placeholder="搜索已添加和上游返回的模型">
          <div v-if="remote.length" class="remote">
            <div class="row"><small>可添加 · {{ candidates.length }}</small><div class="grow"></div><button type="button" class="link" :disabled="!candidates.length" @click="add(candidates)">添加全部匹配项</button></div>
            <Paged :items="candidates" :reset="query" v-slot="{items}">
            <div class="choices"><button type="button" v-for="name in items" :key="name" @click="add([name])"><Plus/>{{ name }}</button></div>
            </Paged>
          </div>
          <div v-if="models.length" class="model-list">
            <Paged :items="shown" :reset="query" v-slot="{items}" follow-add>
            <div v-for="model in items" :key="models.indexOf(model)" class="model-line">
              <div class="row"><input aria-label="对外模型" v-model.trim="model.name" required>
              <small v-if="model.mapped">已映射</small>
              <button type="button" class="icon" title="移除模型及其映射" @click="models.splice(models.indexOf(model),1)"><Trash2/></button>
              </div>
              <details><summary>{{model.protocols.length ? `自定义协议 · ${model.protocols.length} 项` : '沿用上游协议'}}</summary>
                <div class="row protocols"><label v-for="protocol in [...new Set([...form.protocols,...model.protocols])]" :key="protocol" class="check"><input type="checkbox" :value="protocol" v-model="model.protocols">{{protocols[protocol]}}</label></div>
                <small>扩展能力 · 仅用于模型目录展示</small>
                <div class="row protocols"><label v-for="feature in capabilities" :key="feature" class="check"><input type="checkbox" :value="feature" v-model="model.capabilities">{{feature}}</label></div>
              </details>
            </div>
            </Paged>
            <small v-if="!shown.length">无匹配模型</small>
          </div>
        </section>
        <section class="panel form-section">
          <h3><GitFork/>模型映射</h3>
          <small>左侧为请求和计费模型，右侧为发往上游的模型。网关保留其他请求字段和业务请求头，并替换上游凭证。</small>
          <Paged :items="mappings" v-slot="{items}" follow-add>
          <div v-for="model in items" :key="models.indexOf(model)" class="row model-row">
            <input readonly :value="model.name" aria-label="请求模型">
            <ArrowRight/><input list="targets" required placeholder="上游模型" v-model.trim="model.target">
            <button type="button" class="icon" title="移除映射" @click="model.mapped=false;model.target=''"><Trash2/></button>
          </div>
          </Paged>
          <datalist id="targets"><option v-for="name in remote" :key="name" :value="name"/></datalist>
          <div class="row" v-if="models.length>mappings.length">
            <select v-model="source"><option disabled value="">选择请求模型</option><option v-for="entry in models.filter(item=>!item.mapped)" :key="entry.name">{{ entry.name }}</option></select>
            <button type="button" :disabled="!source" @click="mapModel"><Plus/>添加映射</button>
          </div>
        </section>
      </div>
      <div class="side-info">
        <section class="panel form-section">
          <h3>配置摘要</h3>
          <div class="summary-line"><small>所属渠道</small>{{ channel?.name || '待选择' }}</div>
          <div class="summary-line"><small>计费倍率</small>{{ channel ? `× ${channel.multiplier}` : '—' }}</div>
          <div class="summary-line"><small>对外模型</small>{{ models.filter(model => model.name).length }} 个</div>
          <p>计费使用对外模型名称。请在模型定价页面确认单价，否则该模型无法调用。</p>
        </section>
      </div>
    </div>
  </form>
</template>

<style scoped>
.model-list,.choices {max-height:300px;overflow:auto;display:grid;gap:7px}
.choices {display:flex;flex-wrap:wrap;max-height:185px;margin-top:10px}
.choices button {font:12px var(--mono);padding:5px 8px}
.remote {background:var(--wash);padding:14px;border-radius:6px}
summary{font-size:12px;cursor:pointer;color:var(--sub);margin:6px 0}
.model-list small {white-space:nowrap}
</style>
