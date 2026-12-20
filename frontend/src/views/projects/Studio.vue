<script setup lang="ts">
import {computed,defineAsyncComponent,nextTick,onMounted,onUnmounted,reactive,ref,watch} from 'vue'
import {ArrowUp,Copy,SlidersHorizontal,Square,Plus,ImagePlus,X,CodeXml,Download,Columns2,TextQuote,Pencil,RefreshCw,ArrowUpRight,Check,MessagesSquare,Image,Braces,Bookmark,Trash2} from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import type { Row } from '../../types/workspace'
import {endpoints,readPicture,receive,userContent,type Answer,type Turn,type Picture,type Mode} from '../../utils/studio'

const MarkdownAnswer=defineAsyncComponent(()=>import('../../components/projects/MarkdownAnswer.vue'))
const store=useWorkspaceStore()
const base='/projects/'+store.current
const keys=ref<Row[]>([])
const models=ref<{model:string;protocols:string[]}[]>([])
const key=ref('')
const model=ref('')
const second=ref('')
const mode=ref<Mode>('responses')
const tabs=[{id:'talk',label:'对话',icon:MessagesSquare},{id:'image',label:'图像',icon:Image},{id:'json',label:'JSON',icon:Braces}] as const
type Tab=typeof tabs[number]['id']
const tab=ref<Tab>('talk')
const names:Record<Mode,string>={messages:'Anthropic Messages',gemini:'Gemini GenerateContent',embeddings:'Embeddings',rerank:'Rerank',responses:'Responses',chat:'Chat Completions',generate:'图片生成',edit:'图片编辑'}
const options=computed(()=>Object.keys(names).filter(entry=>tab.value==='json'||(tab.value==='image'?['edit','generate']:['responses','chat']).includes(entry)) as Mode[])
const instructions=ref('')
const temperature=ref<number|''>('')
const topP=ref<number|''>('')
const limit=ref<number|''>('')
const reasoning=ref('')
const outputFormat=ref('text')
const schema=ref(JSON.stringify({type:'object',properties:{answer:{type:'string'}},required:['answer'],additionalProperties:false},null,2))
const streaming=ref(true)
const quality=ref('auto')
const size=ref('auto')
const count=ref(1)
const draft=ref('')
const pictures=ref<Picture[]>([])
const history=ref<Turn[]>([])
const busy=ref(false)
const comparing=ref(false)
const expanded=ref(window.innerWidth>820)
const code=ref('')
const scrollBox=ref<HTMLElement>()
const picker=ref<HTMLInputElement>()
const editor=ref<HTMLTextAreaElement>()
const dialog=ref<HTMLDialogElement>()
const loading=ref(true)
const compatible=computed(()=>models.value.filter(entry=>entry.protocols.includes(endpoints[mode.value])))
const ready=computed(()=>!loading.value && key.value && model.value && store.project?.channel_enabled && (!comparing.value || second.value))
const prompts=computed(()=>tab.value==='image'?['雨夜霓虹下的复古街景，35mm 胶片质感','为一个开源网关设计黑白几何标识']:['解释这段代码的时间复杂度，并给出优化建议','把以下内容整理成关键结论和行动清单'])
const storage='routir.prompts.'+store.user?.id+'.'+store.current
const saved=ref<{prompt:string;system:string;tab:Tab;mode:Mode}[]>([])
try{saved.value=JSON.parse(localStorage.getItem(storage)||'[]')}catch{}
function persist(items:typeof saved.value){
  try{localStorage.setItem(storage,JSON.stringify(items));saved.value=items}
  catch{store.notify('浏览器存储不可用')}
}
function save(){
  if(!draft.value.trim())return
  persist([{prompt:draft.value,system:instructions.value,tab:tab.value,mode:mode.value},...saved.value].slice(0,20))
  store.notify('提示词已保存到此浏览器，不包含图片')
}
function restore(entry:typeof saved.value[number]){
  selectTab(entry.tab)
  mode.value=entry.mode
  instructions.value=entry.system
  draft.value=entry.prompt
  editor.value?.focus()
}
let controller:AbortController|undefined
function pickModels(){
  if(!compatible.value.some(item=>item.model===model.value))model.value=compatible.value[0]?.model || ''
  second.value=compatible.value.find(item=>item.model!==model.value)?.model || ''
  if(!second.value)comparing.value=false
}
watch(model,()=>{
  if(model.value===second.value)pickModels()
})
async function load(){
  loading.value=true
  try{
    const list=await api.get(base+'/keys')
    keys.value=list.data.filter((entry:Row)=>entry.enabled&&(!entry.expires_at||Date.parse(entry.expires_at)>Date.now()))
    if(!keys.value.some(item=>item.id===key.value))key.value=keys.value[0]?.id || ''
    models.value=key.value?(await api.get(base+'/models',{params:{key:key.value}})).data:[]
    if(!compatible.value.length)mode.value=options.value.find(entry=>models.value.some(item=>item.protocols.includes(endpoints[entry]))) || mode.value
    pickModels()
  }catch(reason){store.fail(reason)}finally{loading.value=false}
}
onMounted(load)
onUnmounted(()=>controller?.abort())
function clear(){
  history.value=[]
  pictures.value=[]
  if(tab.value==='json' && ['messages','gemini'].includes(mode.value)){
    draft.value=JSON.stringify(mode.value==='messages'?{messages:[{role:'user',content:'你好'}],max_tokens:512}:{contents:[{role:'user',parts:[{text:'你好'}]}]},null,2)
    return
  }
  draft.value=tab.value==='json'?JSON.stringify(mode.value==='embeddings'?{input:'你好'}:mode.value==='rerank'?{query:'什么是向量检索？',documents:['向量表示语义','今天是星期一'],top_n:1}:mode.value==='chat'?{messages:[{role:'user',content:'你好'}]}:mode.value==='responses'?{input:'你好'}:mode.value==='edit'?{images:[{image_url:'https://example.com/image.png'}],prompt:'调整色彩'}:{prompt:'日落'},null,2):''
}
function selectTab(value:Tab){
  if(value===tab.value)return
  tab.value=value
  comparing.value=false
  mode.value=options.value.find(entry=>models.value.some(item=>item.protocols.includes(endpoints[entry]))) || options.value[0]
  clear()
  pickModels()
}
watch(mode,()=>{
  pickModels()
  if(tab.value==='json')clear()
},{flush:'sync'})
async function attach(files:FileList|null){
  if(!files?.length || busy.value || tab.value==='json')return
  if(pictures.value.length+files.length>8)return store.notify('最多添加 8 张图片')
  const selected=Array.from(files)
  if(selected.some(file=>!['image/png','image/jpeg','image/webp'].includes(file.type)))return store.notify('请选择 PNG、JPEG 或 WebP 图片')
  if(selected.reduce((sum,file)=>sum+file.size,0)*4/3+pictures.value.reduce((sum,item)=>sum+item.url.length,0)>30*1024*1024)return store.notify('图片合计超过 22 MiB')
  if(tab.value==='image')mode.value='edit'
  try{pictures.value.push(...await Promise.all(selected.map(readPicture)))}catch{store.notify('图片读取失败')}
  if(picker.value)picker.value.value=''
}
function request(selected:string):Row{
  if(tab.value==='json'){
    const data=JSON.parse(draft.value)
    if(!data || typeof data!=='object'||Array.isArray(data))throw new Error('请输入 JSON 对象')
    if(['embeddings','rerank'].includes(mode.value)){
      delete data.stream
      return {...data,model:selected}
    }
    return {...data,model:selected,stream:false}
  }
  if(tab.value==='image'){
    if(mode.value==='edit'&&!pictures.value.length)throw new Error('请添加参考图')
    if(mode.value==='generate'&&pictures.value.length)throw new Error('使用参考图请切换到图片编辑')
    return {model:selected,prompt:draft.value.trim(),size:size.value,quality:quality.value,n:count.value}
  }
  const chat=mode.value==='chat'
  const messages:Row[]=[]
  for(const turn of history.value){
    const answer=turn.answers[turn.chosen]
    if(answer?.error || !answer?.text)continue
    messages.push({role:'user',content:userContent(turn.prompt,turn.images,chat)},{role:'assistant',content:answer.text})
  }
  messages.push({role:'user',content:userContent(draft.value.trim(),pictures.value,chat)})
  const body:Row={model:selected,stream:streaming.value}
  if(chat && streaming.value) body.stream_options={include_usage:true}
  if(outputFormat.value!=='text'){
    const format:Row={type:outputFormat.value}
    if(outputFormat.value==='json_schema'){
      let parsed
      try{parsed=JSON.parse(schema.value)}catch{throw new Error('JSON Schema 语法无效')}
      if(parsed?.type!=='object')throw new Error('请使用 object 类型的根 Schema')
      const config={name:'result',strict:true,schema:parsed}
      if(chat)format.json_schema=config
      else Object.assign(format,config)
    }
    if(chat)body.response_format=format
    else body.text={format}
  }
  if(instructions.value.trim()){
    if(chat)messages.unshift({role:'system',content:instructions.value})
    else body.instructions=instructions.value
  }
  body[chat?'messages':'input']=messages
  if(outputFormat.value==='json_object' && !JSON.stringify(messages).toLowerCase().includes('json') && !instructions.value.toLowerCase().includes('json'))throw new Error('请在消息或系统指令中要求输出 JSON')
  if(temperature.value!=='')body.temperature=temperature.value
  if(topP.value!=='')body.top_p=topP.value
  if(limit.value!=='')body[chat?'max_completion_tokens':'max_output_tokens']=limit.value
  if(reasoning.value){
    if(chat)body.reasoning_effort=reasoning.value
    else body.reasoning={effort:reasoning.value}
  }
  return body
}
function showCode(){
  try{
    const body=request(model.value||'YOUR_MODEL')
    const quote=(text:string)=>"'"+text.replaceAll("'","'\\''")+"'"
    let url=store.endpoint+'/'+endpoints[mode.value]
    if(mode.value==='gemini'){
      url=store.endpoint.replace(/\/v1$/,'')+'/v1beta/models/'+encodeURIComponent(body.model)+':generateContent'
      delete body.model
      delete body.stream
    }
    const parts=['curl -N '+quote(url),'-H "Authorization: Bearer $PROJECT_API_KEY"']
    if(mode.value==='edit' && tab.value==='image'){
      for(const [field,value] of Object.entries(body))parts.push('--form-string '+quote(field+'='+value))
      pictures.value.forEach((item,index)=>parts.push('-F '+quote('image[]=@image-'+(index+1)+'.'+item.url.split(';')[0].split('/')[1])))
    }else parts.push("-H 'Content-Type: application/json'",'--data-binary @- <<\\EOF\n'+JSON.stringify(body,null,2)+'\nEOF')
    code.value=parts.join(' \\\n  ')
    dialog.value?.showModal()
  }catch(reason){store.notify((reason as Error).message)}
}
function scroll(){
  nextTick(()=>{if(scrollBox.value)scrollBox.value.scrollTop=scrollBox.value.scrollHeight})
}
function edit(index:number){
  const turn=history.value[index]
  draft.value=turn.prompt
  pictures.value=[...turn.images]
  history.value.splice(index)
  editor.value?.focus()
}
async function invoke(body:Row,answer:Answer,images:Picture[],signal:AbortSignal){
  const start=performance.now()
  try{
    const headers:Record<string,string>={Authorization:'Bearer '+localStorage.routirToken}
    let content:string|FormData
    if(mode.value==='edit' && tab.value==='image'){
      const form=new FormData()
      for(const [name,value] of Object.entries(body))form.append(name,String(value))
      for(const image of images)form.append('image[]',await (await fetch(image.url)).blob(),image.name)
      content=form
    }else{
      headers['Content-Type']='application/json'
      content=JSON.stringify(body)
      if(new Blob([content]).size>32*1024*1024)throw new Error('上下文超过 32 MiB，请开启新会话或减少图片')
    }
    const response=await fetch('/api'+base+'/studio/'+key.value+'/'+mode.value,{method:'POST',signal,headers,body:content})
    await receive(response,answer,tab.value==='json',scroll)
    if(tab.value==='talk' && outputFormat.value!=='text' && answer.text){
      try{answer.text=JSON.stringify(JSON.parse(answer.text),null,2)}catch{throw new Error('上游未返回有效 JSON')}
    }
    if(!answer.text&&!answer.images.length)throw new Error('未返回文本或图片，请用 JSON 模式查看完整响应')
  }catch(reason){answer.error=signal.aborted?'已停止生成':(reason as Error).message}
  finally{answer.seconds=((performance.now()-start)/1000).toFixed(2);scroll()}
}
async function run(){
  if(!ready.value || busy.value || !draft.value.trim())return
  let requests:Row[]
  try{requests=(comparing.value?[model.value,second.value]:[model.value]).map(request)}
  catch(reason){return store.notify((reason as Error).message)}
  const turn=reactive<Turn>({prompt:draft.value,images:pictures.value,chosen:0,markdown:tab.value==='talk'&&outputFormat.value==='text',answers:requests.map(body=>({model:body.model,text:'',images:[],error:''}))})
  history.value.push(turn)
  if(tab.value!=='json')draft.value=''
  pictures.value=[]
  busy.value=true
  scroll()
  controller=new AbortController()
  const signal=controller.signal
  await Promise.all(requests.map((body,index)=>invoke(body,turn.answers[index],turn.images,signal)))
  if(turn.answers[0].error && turn.answers[1] && !turn.answers[1].error)turn.chosen=1
  busy.value=false
  api.get('/me').then(({data})=>store.user=data).catch(store.fail)
}
</script>
<template>
  <div class="lab">
    <div class="toolbar row">
      <h2>对话实验室</h2>
      <div class="modes row"><button v-for="item in tabs" :key="item.id" :disabled="busy" :aria-pressed="tab===item.id" @click="selectTab(item.id)"><component :is="item.icon"/>{{item.label}}</button></div>
      <div class="grow"></div>
      <button class="link" title="新会话" :disabled="busy" @click="clear"><Plus/><span>新会话</span></button>
      <button class="link" title="获取代码" :disabled="busy" @click="showCode"><CodeXml/><span>获取代码</span></button>
      <button class="icon" title="运行设置" :aria-expanded="expanded" @click="expanded=!expanded"><SlidersHorizontal/></button>
    </div>
    <div class="surface" :class="{expanded}">
      <div class="stage">
        <details v-if="tab==='talk'" class="system">
          <summary><TextQuote/>系统指令 <span>{{instructions || '为模型设定角色、任务和回答方式'}}</span></summary>
          <textarea v-model="instructions" :disabled="busy" placeholder="例如，你是一名代码审查员，请优先检查并发安全和异常处理。"/>
        </details>
        <div class="flow" ref="scrollBox">
          <div class="start" v-if="!history.length">
            <small>{{tab==='image'?'IMAGE STUDIO':tab==='talk'?'PLAYGROUND':'API EXPLORER'}}</small>
            <h1>{{tab==='image'?'描述你想创作的画面':tab==='talk'?'想试试什么？':'直接调试请求体'}}</h1>
            <p v-if="loading">正在读取项目配置…</p>
            <p v-else-if="!store.project?.channel_enabled">项目渠道已停用，请在项目列表更换渠道。</p>
            <p v-else-if="!key">请先 <RouterLink class="link" :to="base+'/keys'">创建或启用密钥 <ArrowUpRight/></RouterLink></p>
            <p v-else-if="!model">当前协议没有已定价的模型。请切换协议或检查上游配置。</p>
            <p v-else>{{model}} · {{names[mode]}}</p>
            <div v-if="tab!=='json'" class="examples">
              <button v-for="prompt in prompts" :key="prompt" @click="draft=prompt;editor?.focus()">{{prompt}}<ArrowUpRight/></button>
            </div>
          </div>
          <div v-for="(turn,index) in history" :key="index" class="turn">
            <div class="question">
              <div class="row"><b>你</b><div class="grow"></div>
                <button class="icon" :disabled="busy" title="编辑并移除本轮及后续回答" @click="edit(index)"><Pencil/></button>
                <button class="icon" :disabled="busy" title="从上下文删除本轮对话" @click="history.splice(index,1)"><Trash2/></button>
                <button class="icon" v-if="index===history.length-1" :disabled="busy || !ready" title="重新运行并计费" @click="edit(index);run()"><RefreshCw/></button>
              </div>
              <div class="thumbs"><img v-for="(pic,num) in turn.images" :key="num" :src="pic.url" :alt="pic.name"/></div>
              <div class="message">{{turn.prompt}}</div>
            </div>
            <div class="answers" :class="{paired:turn.answers.length>1}">
              <article v-for="(answer,slot) in turn.answers" :key="slot" :class="{chosen:slot===turn.chosen}">
                <div class="row"><b>{{answer.model}}</b><div class="grow"></div>
                  <button v-if="answer.text" title="复制回答" class="icon" @click="store.copy(answer.text)"><Copy/></button>
                </div>
                <small v-if="!answer.seconds&&!answer.text">正在生成…</small>
                <MarkdownAnswer v-if="turn.markdown && answer.text" :text="answer.text"/>
                <div v-else class="message" :class="{mono:tab!=='image'}">{{answer.text}}</div>
                <figure v-for="(pic,num) in answer.images" :key="num"><img :src="pic.url" referrerpolicy="no-referrer" :alt="pic.name">
                  <div class="row"><a class="link" :href="pic.url" target="_blank" rel="noopener noreferrer" :download="pic.name"><Download/>保存图片</a>
                    <button v-if="pic.url.startsWith('data:')" class="link" :disabled="busy" @click="selectTab('image');mode='edit';pictures=[pic]">用作参考图</button></div>
                </figure>
                <p v-if="answer.error" role="alert">{{answer.error}}</p>
                <div class="row metadata" v-if="answer.seconds"><small>{{answer.seconds}} s {{answer.tokens!=null?' · '+answer.tokens+' tokens':''}}</small>
                  <button v-if="turn.answers.length>1&&!answer.error&&index===history.length-1" class="link" :disabled="busy" @click="turn.chosen=slot"><Check v-if="slot===turn.chosen"/>{{slot===turn.chosen?'用于下文':'采纳回答'}}</button>
                </div>
              </article>
            </div>
          </div>
        </div>
        <div class="bottom">
          <div class="compose" @dragover.prevent @drop.prevent="attach($event.dataTransfer?.files || null)">
            <div class="thumbs" v-if="pictures.length"><div v-for="(pic,num) in pictures" :key="num"><img :src="pic.url" :alt="pic.name"><button class="icon" title="移除图片" @click="pictures.splice(num,1)"><X/></button></div></div>
            <textarea ref="editor" :disabled="busy" v-model="draft" :class="{mono:tab==='json'}" :rows="tab==='json'?8:3"
              :placeholder="tab==='image'?'描述画面、构图与光线…':'输入提示词，或粘贴图片…'"
              @paste="attach($event.clipboardData?.files || null)" @keydown.enter="!$event.isComposing && ($event.metaKey || $event.ctrlKey) && ($event.preventDefault(),run())"/>
            <div class="row">
              <input hidden type="file" multiple accept="image/png,image/jpeg,image/webp" ref="picker" @change="attach(picker?.files || null)">
              <button v-if="tab!=='json'" class="icon" title="添加图片" :disabled="busy" @click="picker?.click()"><ImagePlus/></button>
              <button class="icon" title="保存提示词到当前浏览器" :disabled="busy || !draft.trim()" @click="save"><Bookmark/></button>
              <small>{{draft.length}} 字符</small><div class="grow"></div>
              <button v-if="busy" @click="controller?.abort()"><Square/>停止</button>
              <button v-else class="primary" :disabled="!ready || !draft.trim()" @click="run"><ArrowUp/>运行 <kbd>⌘ / Ctrl ↵</kbd></button>
            </div>
          </div>
          <small>{{comparing?'将发起两次独立计费的请求':tab==='json'?'模型由运行设置指定，非流式返回':tab==='image'?'每次生成独立计费，上传参考图会切换到编辑':'每轮包含已采纳的上文，按实际用量计费'}} · <RouterLink :to="base+'/usage'">查看用量</RouterLink></small>
        </div>
      </div>
      <div v-show="expanded" class="settings">
        <div class="row"><h3>运行设置</h3><div class="grow"></div><button class="icon" title="刷新密钥和模型" :disabled="busy||loading" @click="load"><RefreshCw :class="{spin:loading}"/></button><button class="icon" title="收起设置" @click="expanded=false"><X/></button></div>
        <fieldset :disabled="busy">
          <label>项目密钥<select v-model="key" :disabled="loading" @change="load"><option v-for="entry in keys" :key="entry.id" :value="entry.id">{{entry.name}} · {{entry.key_prefix}}…</option><option v-if="!keys.length" value="">暂无启用密钥</option></select></label>
          <label>协议<select v-model="mode"><option v-for="entry in options" :key="entry" :value="entry">{{names[entry]}}</option></select></label>
          <label>模型<select v-model="model"><option v-for="entry in compatible" :key="entry.model">{{entry.model}}</option><option v-if="!compatible.length" value="">暂无可用模型</option></select></label>
          <template v-if="tab==='talk'">
            <button :disabled="compatible.length<2" :title="compatible.length<2?'同一协议至少需要两个模型':'两个模型分别计费'" :aria-pressed="comparing" @click="comparing=!comparing"><Columns2/>{{comparing?'退出对比':'并排对比模型'}}</button>
            <label v-if="comparing">第二个模型<select v-model="second"><option v-for="entry in compatible.filter(item=>item.model!==model)" :key="entry.model">{{entry.model}}</option></select></label>
            <h4>输出设置</h4>
            <label class="check"><input type="checkbox" v-model="streaming">流式响应</label>
            <label>输出格式<select v-model="outputFormat"><option value="text">文本</option><option value="json_object">JSON 对象</option><option value="json_schema">JSON Schema · 严格</option></select></label>
            <label v-if="outputFormat==='json_schema'">结构定义<textarea class="mono" rows="10" v-model="schema" spellcheck="false"></textarea><small>对象字段应全部列入 required，并设置 additionalProperties 为 false。</small></label>
            <small v-if="outputFormat==='json_object'">请在指令或消息中明确要求模型输出 JSON。</small>
            <h4>生成参数</h4>
            <label>温度<div class="row"><input type="range" min="0" max="2" step=".05" v-model.number="temperature"><input type="number" min="0" max="2" step=".05" v-model.number="temperature" placeholder="默认"></div></label>
            <label>Top P<div class="row"><input type="range" min="0" max="1" step=".01" v-model.number="topP"><input type="number" min="0" max="1" step=".01" v-model.number="topP" placeholder="默认"></div></label>
            <label>最大输出 tokens<input type="number" min="1" v-model.number="limit" placeholder="模型默认"></label>
            <label>推理强度<select v-model="reasoning"><option value="">模型默认</option><option>low</option><option>medium</option><option>high</option></select></label>
            <button class="link" @click="temperature=topP=limit=reasoning=''">恢复模型默认参数</button>
          </template>
          <template v-if="tab==='image'">
            <h4>图像参数</h4>
            <label>画幅<select v-model="size"><option value="auto">自动</option><option>1024x1024</option><option>1536x1024</option><option>1024x1536</option><option>1920x1088</option></select></label>
            <label>质量<select v-model="quality"><option value="auto">自动</option><option>low</option><option>medium</option><option>high</option></select></label>
            <label>生成数量<select v-model="count"><option v-for="num in 4" :value="num" :key="num">{{num}} 张</option></select></label>
          </template>
          <h4>本地提示词 · {{saved.length}}</h4>
          <small v-if="!saved.length">点击输入框下方的书签保存提示词与系统指令。只存于此浏览器，不保存图片。</small>
          <div class="row preset" v-for="(entry,index) in saved" :key="index"><button class="link" @click="restore(entry)">{{entry.prompt}}</button><button class="icon" title="删除提示词" @click="persist(saved.filter((_,slot)=>slot!==index))"><Trash2/></button></div>
        </fieldset>
      </div>
    </div>
    <dialog ref="dialog"><div class="row"><h2>获取代码 · cURL</h2><div class="grow"></div><button class="icon" title="关闭" @click="dialog?.close()"><X/></button></div>
      <p>先设置 PROJECT_API_KEY 环境变量。代码包含请求上下文，图片编辑需在当前目录准备对应文件。</p>
      <pre>{{code}}</pre><button class="primary" @click="store.copy(code)"><Copy/>复制代码</button>
    </dialog>
  </div>
</template>
<style scoped>
:global(.content:has(.lab)){max-width:none;padding:0}
.lab{height:calc(100dvh - var(--top));display:flex;flex-direction:column}
.toolbar{padding:0 22px;border-bottom:1px solid var(--line);height:59px;gap:20px;flex:none}
.toolbar h2{font-size:16px}
.modes{height:100%;gap:6px}
.modes button{height:100%;border:0;border-radius:0;color:var(--sub);border-bottom:2px solid transparent;padding:0 12px}
.modes button[aria-pressed=true]{border-color:var(--accent);color:var(--ink)}
.surface{display:grid;grid-template-columns:minmax(0,1fr);flex:1;min-height:0;position:relative}
.surface.expanded{grid-template-columns:minmax(0,1fr) clamp(266px,22vw,334px)}
.stage{display:flex;flex-direction:column;min-height:0;min-width:0}
.settings{overflow:auto;background:#fafbf9;border-left:1px solid var(--line);padding:16px 21px}
fieldset{border:0;margin:0;padding:16px 0;display:grid;gap:16px;grid-template-columns:minmax(0,1fr);min-width:0}
fieldset h4{border-top:1px solid var(--line);padding-top:18px;margin:5px 0 0}
fieldset input[type=range]{padding:0;accent-color:var(--ink);box-shadow:none}
fieldset input[type=range]+input{width:75px;flex:none}
fieldset button[aria-pressed=true]{border-color:var(--accent)}
.preset .link{display:block;overflow:hidden;text-overflow:ellipsis;text-align:left;flex:1}
.system{margin:18px 5% 0;border:1px solid var(--line);border-radius:8px;padding:12px 15px}
summary{display:flex;align-items:center;cursor:pointer;gap:10px;font-size:13px;white-space:nowrap}
summary span{overflow:hidden;text-overflow:ellipsis;color:var(--sub);flex:1;font-size:12px}
summary:after{content:'+';font-size:17px}
details[open] summary:after{content:'−'}
details[open] span{visibility:hidden}
.flow{flex:1;overflow:auto;min-height:0;padding:0 5%}
.start{max-width:520px;margin:clamp(24px,12vh,150px) auto 30px}
.start small{color:#b74416;font:11px var(--mono);letter-spacing:.14em}
.start h1{font-size:clamp(26px,3vw,40px);margin:10px 0}
.start a{color:#b74416}
.examples{margin-top:24px}
.examples button{width:100%;background:none;border:none;border-top:1px solid var(--line);border-radius:0;padding:14px 0;justify-content:space-between;text-align:left;white-space:normal;color:var(--sub)}
.examples button:hover{color:var(--accent)}
.turn{max-width:980px;margin:24px auto;overflow-wrap:anywhere}
.question{padding:10px 18px 18px;background:var(--wash);border-radius:10px}
.answers{display:grid;gap:12px;margin-top:14px;grid-template-columns:minmax(0,1fr)}
.paired{grid-template-columns:repeat(2,minmax(0,1fr))}
article{padding:10px 16px}
article b{color:#b74416}
.paired article{border:1px solid var(--line);border-radius:10px}
.paired article.chosen{border-color:#bd896f}
.message{white-space:pre-wrap;line-height:1.85}
.metadata{margin-top:14px;flex-wrap:wrap}
.mono{font:12px/1.75 var(--mono);overflow-wrap:anywhere}
[role=alert]{color:#a33917}
.bottom{width:90%;max-width:980px;margin:10px auto 15px}
.bottom>small{margin-top:9px;text-align:center}
.bottom a{text-decoration:underline}
.compose{border:1px solid #ced0ca;box-shadow:0 3px 12px #23261809;border-radius:16px;padding:10px 14px}
.compose:focus-within{border-color:#979b91}
textarea{border:none;box-shadow:none;min-height:52px;max-height:28vh;padding:6px;resize:vertical}
kbd{opacity:.7;font:11px var(--mono)}
.thumbs{display:flex;gap:10px;flex-wrap:wrap}
.thumbs div{position:relative}
.thumbs img{width:66px;height:66px;object-fit:cover;border-radius:6px}
.thumbs button{position:absolute;top:0;right:0;background:white;width:22px;height:22px}
figure{margin:10px 0}
figure img{max-width:100%;max-height:55vh;border-radius:8px}
dialog{width:min(680px,94vw);border:0;border-radius:12px;padding:24px}
dialog::backdrop{background:#10151055}
dialog p{font-size:13px;margin-top:12px}
pre{max-height:52vh;overflow:auto;background:var(--wash);padding:14px;margin:16px 0}
@media(max-width:1060px){.toolbar h2{display:none}.toolbar{gap:10px}.paired{grid-template-columns:minmax(0,1fr)}}
@media(max-width:820px){.surface.expanded{grid-template-columns:minmax(0,1fr)}.settings{position:absolute;inset:0 0 0 auto;width:min(330px,100%);box-shadow:-8px 0 26px #171a1514}.toolbar span,kbd{display:none}.toolbar{padding:0 10px}.modes button{padding:0 6px}.start{margin-top:40px}}
@media(max-width:470px){.modes svg{display:none}.toolbar{gap:7px}.bottom>small{font-size:11px}}
</style>
