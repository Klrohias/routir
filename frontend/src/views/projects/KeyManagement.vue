<script setup lang="ts">
import {computed,ref,onMounted} from 'vue'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import { money, time } from '../../utils/format'
import type { Row } from '../../types/workspace'
import {ArrowLeft,Trash2} from 'lucide-vue-next'
import {endpoints} from '../../utils/studio'
const props=defineProps<{item:Row}>()
const emit=defineEmits(['saved'])
const store=useWorkspaceStore()
const canManage=computed(()=>props.item.can_manage)
const busy=ref(false)
const name=ref<string>(props.item.name)
const enabled=ref<boolean>(props.item.enabled)
const listPath=`/projects/${store.current}/keys`
const path=`${listPath}/${props.item.id}`
const networks=ref<string>((props.item.networks||[]).join('\n'))
const daily=ref<number|''>(props.item.daily??'')
const secret=ref('')
async function saveGuard(){
  if(busy.value||!canManage.value)return
  busy.value=true
  try{
    await api.put(path+'/guard',{networks:networks.value.split(/[\s,]+/).filter(Boolean),daily:daily.value===''?null:daily.value})
    store.notify('访问策略已更新')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function rotate(){
  if(!canManage.value||busy.value||!confirm('立即轮换密钥？旧凭证将立即失效。权限、限额与累计消费保持不变。'))return
  busy.value=true
  try{secret.value=(await api.post(path+'/rotate')).data.key}
  catch(error){store.fail(error)}finally{busy.value=false}
}
const limit=ref<number|''>(props.item.spending_limit??'')
const expiry=props.item.expires_at?new Date(props.item.expires_at):null
const initialExpiry=expiry?new Date(expiry.getTime()-expiry.getTimezoneOffset()*60000).toISOString().slice(0,16):''
const until=ref(initialExpiry)
const models=ref<string[]>([...props.item.allowed_models])
const protocols=ref<string[]>([...props.item.allowed_protocols])
const options=ref<string[]>([...models.value])
onMounted(async()=>{
  try{
    const {data}=await api.get<Row[]>('/catalog')
    options.value=[...new Set([...options.value,...data.filter(entry=>entry.channel_id===store.project?.channel_id).map(entry=>entry.model)])]
  }catch(error){store.fail(error)}
})
async function save(){
  if(!canManage.value||busy.value)return
  if(!name.value.trim())return store.notify('请填写密钥名称')
  busy.value=true
  try{
    await api.put(`${path}/policy`,{
      name:name.value.trim(),enabled:enabled.value,
      spending_limit:limit.value===''?null:limit.value,
      expires_at:until.value===initialExpiry?props.item.expires_at:until.value?new Date(until.value).toISOString():null,
      allowed_protocols:protocols.value,allowed_models:models.value,
    })
    store.notify('密钥设置已保存')
    emit('saved')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function remove(){
  if(!canManage.value||busy.value||!window.confirm(`永久删除密钥「${props.item.name}」(${props.item.key_prefix}…)？使用这把密钥的应用将无法继续发起请求。此操作不可撤销。`))return
  busy.value=true
  try{
    await api.delete(path)
    store.notify('密钥已删除')
    emit('saved')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
</script>
<template>
  <div class="title row"><RouterLink class="link" :to="listPath"><ArrowLeft/>返回列表</RouterLink><h1>{{canManage?'管理密钥':'密钥详情'}}</h1><code>{{secret.slice(0,11)||item.key_prefix}}…</code></div>
  <div class="form-grid">
    <form @submit.prevent="saveGuard" class="form-section">
      <h3>访问策略</h3>
      <label>每日支出上限（美元，UTC）<input :disabled="!canManage" type="number" min="0" step="0.0000000001" v-model.number="daily" placeholder="不限量"></label>
      <label>IP 白名单<textarea rows="3" v-model="networks" :disabled="!canManage" placeholder="每行一个 IPv4、IPv6 或 CIDR，留空不限制"/></label>
      <small>与管理员策略同时生效。限额包含当日已扣费用与在途冻结；填 0 将阻止付费调用。</small>
      <div v-if="canManage"><button :disabled="busy">保存访问策略</button></div>
    </form>
    <div v-if="canManage" class="side-info"><section class="form-section"><h3>轮换凭证</h3>
      <template v-if="secret"><p>完整凭证只显示一次，请立即保存。</p><code>{{secret}}</code><button @click="store.copy(secret)">复制新密钥</button><button @click="emit('saved')">我已保存</button></template>
      <template v-else><p>旧凭证立即失效，原有限额与消费记录保留。</p><button :disabled="busy" @click="rotate">轮换密钥</button></template>
    </section></div>
  </div>
  <form class="form-grid" @submit.prevent="save">
    <fieldset :disabled="!canManage||busy" class="form-section">
      <h3>基本设置</h3>
      <label>密钥名称<input required maxlength="128" v-model="name" autocomplete="off"></label>
      <label class="check"><input type="checkbox" v-model="enabled">启用密钥</label>
      <h3>用量与有效期</h3>
      <label>支出上限（美元）<input type="number" step="0.0000000001" min="0" v-model.number="limit" placeholder="不限量"></label>
      <small>已用及冻结 {{money(item.spent)}} · 包含此密钥的历史消费。</small>
      <label>过期时间（本地时间，留空长期有效）<input type="datetime-local" v-model="until"></label>
      <details>
        <summary>协议权限 · {{protocols.length?`已选 ${protocols.length} 项`:'不限'}}</summary>
        <div class="choices"><label class="check" v-for="entry in endpoints" :key="entry"><input type="checkbox" v-model="protocols" :value="entry">{{entry}}</label></div>
      </details>
      <h3>模型权限 · {{models.length||'不限'}}</h3>
      <div class="choices"><label class="check" v-for="entry in options" :key="entry"><input type="checkbox" v-model="models" :value="entry">{{entry}}</label></div>
      <small v-if="!options.length">此渠道暂无已定价模型。</small>
      <div><button v-if="canManage" class="primary">保存更改</button></div>
    </fieldset>
    <div class="side-info">
      <section class="form-section"><h3>密钥信息</h3>
        <div>创建者 · {{item.creator}}</div>
        <div>创建时间 · {{time(item.created_at)}}</div><div>最近使用 · {{time(item.last_used_at)}}</div>
        <p>修改名称不会改变密钥值。模型和协议分别限制，留空表示不限，项目别名按目标模型校验。</p>
        <small v-if="!canManage">仅项目所有者和创建此密钥的开发者可以管理。</small>
      </section>
      <section v-if="canManage" class="form-section">
        <h3>删除密钥</h3>
        <p>删除后无法恢复，历史流水仍会保留。若只是暂时停止调用，请取消启用并保存。</p>
        <div><button type="button" class="danger" :disabled="busy" @click="remove"><Trash2/>删除密钥</button></div>
      </section>
    </div>
  </form>
</template>
<style scoped>
fieldset{min-width:0;border:0;border-top:1px solid var(--line);padding-inline:0}
.choices{display:grid;grid-template-columns:repeat(auto-fit,minmax(170px,1fr));gap:12px;overflow-wrap:anywhere}
.choices input{flex:none}
summary{cursor:pointer;font-size:16px;font-weight:600}
details[open] summary{margin-bottom:16px}
.danger{color:#ac2d18;border-color:#e5b6ae}
.danger:hover{background:#fff1ee}
</style>
