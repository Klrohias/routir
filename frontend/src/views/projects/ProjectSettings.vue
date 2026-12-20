<script setup lang="ts">
import Paged from '../../components/common/Paged.vue'
import {computed,onMounted,reactive,ref} from 'vue'
import {useRouter} from 'vue-router'
import {Plus,Trash2,Check} from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import { money } from '../../utils/format'
import type { Row } from '../../types/workspace'
const store=useWorkspaceStore()
const router=useRouter()
const project=store.project!
const details=reactive({id:project.id,name:project.name,description:project.description,channel_id:project.channel_id})
const channels=computed(()=>store.channels.filter(channel=>channel.enabled))
const owner=project.access==='owner'
const base='/projects/'+project.id
const members=ref<Row[]>([])
const catalog=ref<Row[]>([])
const targets=computed(()=>catalog.value.filter(item=>item.channel_id===store.project?.channel_id))
const budget=ref<number|''>(project.monthly_budget??'')
const used=ref(project.monthly_used)
const aliases=ref(Object.entries(project.aliases).map(([name,target])=>({name,target})))
const username=ref('')
const role=ref('viewer')
const busy=ref(false)
async function saveDetails(){
  busy.value=true
  try{
    await api.post('/projects',details)
    await store.refresh()
    store.notify('项目信息已保存')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function toggle(){
  const enabled=!store.project?.enabled
  if(!enabled&&!window.confirm('停用后，所有项目密钥和实验室将暂停接受新请求。确认停用？'))return
  busy.value=true
  try{
    await api.put(base,{enabled})
    await store.refresh()
    store.notify(enabled?'项目已启用':'项目已停用')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function remove(){
  const name=store.project!.name
  if(window.prompt(`永久删除「${name}」将撤销全部密钥、移除成员和别名。请输入项目名称确认：`)!==name)return
  busy.value=true
  try{
    await api.delete(base)
    localStorage.removeItem(`routir.prompts.${store.user?.id}.${project.id}`)
    await router.replace('/projects')
    store.notify('项目已删除')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function load(){
  const entries=await api.get(base+'/members')
  members.value=entries.data
}
onMounted(async()=>{
  try{await load();catalog.value=(await api.get('/catalog')).data}catch(error){store.fail(error)}
})
async function change(name:string,next:string){
  busy.value=true
  try{
    await api.post(base+'/members',{username:name,role:next})
    username.value=''
    await load()
    store.notify('成员权限已更新')
  }catch(error){store.fail(error);await load().catch(store.fail)}finally{busy.value=false}
}
async function save(){
  if(aliases.value.some(entry=>!entry.name || !entry.target))return store.notify('请补全所有页的别名和目标模型')
  const mapping=Object.fromEntries(aliases.value.map(entry=>[entry.name,entry.target]))
  if(Object.keys(mapping).length!==aliases.value.length)return store.notify('别名不能重复')
  busy.value=true
  try{
    await api.put(base+'/policy',{monthly_budget:budget.value===''?null:budget.value,aliases:mapping})
    await store.refresh()
    used.value=store.project!.monthly_used
    store.notify('预算和别名已更新')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
</script>
<template>
  <div class="title row"><h1>设置</h1><span class="badge" :class="{good:store.project?.enabled}">{{store.project?.enabled?'已启用':'已停用'}}</span></div>
  <div class="form-grid">
    <div>
      <form class="panel form-section" @submit.prevent="saveDetails">
        <h3>项目信息</h3>
        <label>项目名称<input required maxlength="128" :disabled="!owner" v-model.trim="details.name"></label>
        <label>描述<textarea rows="2" :disabled="!owner" v-model="details.description"/></label>
        <label>所属渠道<select required v-model="details.channel_id" :disabled="!owner">
          <option v-if="!store.project?.channel_enabled" :value="store.project?.channel_id">{{store.project?.channel}}（已停用）</option>
          <option v-for="channel in channels" :key="channel.id" :value="channel.id">{{channel.name}} · ×{{channel.multiplier}}{{channel.description?' · '+channel.description:''}}</option>
        </select></label>
        <small v-if="details.channel_id!==store.project?.channel_id">切换渠道会影响所有密钥的路由和计费。保存后请检查别名目标是否可用。</small>
        <div v-if="owner"><button class="primary" :disabled="busy"><Check/>保存项目信息</button></div>
      </form>
      <section class="panel form-section">
        <h3>项目成员</h3>
        <small>只读成员可查看项目流水和配置。开发者还可运行实验室、创建并管理自己的密钥。所有密钥共用项目预算，费用由所有者承担。降级或移除开发者会停用其密钥。</small>
        <div class="row"><b>{{project.owner_name}}</b><div class="grow"></div><span class="badge">所有者</span></div>
        <Paged :items="members" v-slot="{items}">
        <div v-for="entry in items" :key="entry.username+entry.role" class="row member">
          <span class="grow">{{entry.username}}</span>
          <select :aria-label="entry.username+' 的角色'" :value="entry.role" :disabled="busy||!owner" @change="change(entry.username,($event.target as HTMLSelectElement).value)"><option value="viewer">只读</option><option value="developer">开发者</option></select>
          <button v-if="owner" class="icon" title="移除成员" :disabled="busy" @click="change(entry.username,'remove')"><Trash2/></button>
        </div>
        </Paged>
        <form v-if="owner" class="row member" @submit.prevent="change(username,role)">
          <input required placeholder="已注册用户名" v-model.trim="username">
          <select aria-label="成员权限" v-model="role"><option value="viewer">只读</option><option value="developer">开发者</option></select>
          <button :disabled="busy"><Plus/>添加</button>
        </form>
      </section>
      <form @submit.prevent="save" class="panel form-section">
        <h3>项目预算</h3>
        <label>每月上限（美元）<input :disabled="!owner" type="number" min="0" step="0.0000000001" v-model.number="budget" placeholder="不限量"></label>
        <small>本月已用及冻结 {{money(used)}} · 按 UTC 自然月计算。留空不限，填 0 阻止需要预冻结的调用。</small>
        <h3>模型别名</h3>
        <small>别名仅在本项目内生效。密钥权限与计费按目标模型计算。</small>
        <Paged :items="aliases" v-slot="{items,start}" follow-add>
        <div class="row" v-for="(entry,index) in items" :key="start+index">
          <input :disabled="!owner" required v-model.trim="entry.name" placeholder="例如 fast">
          <span>→</span>
          <select :disabled="!owner" required v-model="entry.target" aria-label="目标模型"><option value="" disabled>选择目标</option><option v-if="entry.target&&!targets.some(item=>item.model===entry.target)" :value="entry.target" disabled>{{entry.target}}（不可用）</option><option v-for="item in targets" :key="item.model">{{item.model}}</option></select>
          <button v-if="owner" type="button" class="icon" title="移除别名" @click="aliases.splice(start+index,1)"><Trash2/></button>
        </div>
        </Paged>
        <small v-if="!targets.length">当前渠道暂无支持别名的已定价模型。</small>
        <div class="row" v-if="owner"><button type="button" :disabled="!targets.length" @click="aliases.unshift({name:'',target:''})"><Plus/>添加别名</button><div class="grow"></div><button class="primary" :disabled="busy"><Check/>保存预算与别名</button></div>
      </form>
      <section v-if="owner" class="panel form-section danger">
        <h3>危险操作 · Danger Zone</h3>
        <div class="row"><div class="grow"><b>项目状态</b><small>停用会阻止新请求。重新启用后，密钥保持原有开关状态。</small></div>
          <button :disabled="busy" @click="toggle">{{store.project?.enabled?'停用项目':'重新启用'}}</button></div>
        <div class="row"><div class="grow"><b>永久删除</b><small>撤销全部密钥并移除成员和别名。账户流水保留，已受理的请求仍会结算。</small></div>
          <button :disabled="busy" @click="remove"><Trash2/>删除项目</button></div>
      </section>
    </div>
    <div class="side-info"><div class="form-section"><h3>预算与权限</h3><p>最先达到的限制生效。账户余额、项目月预算和密钥累计限额均会扣除正在处理的请求所占用的额度。</p><RouterLink class="link" :to="base+'/ledger'">查看项目流水 →</RouterLink></div></div>
  </div>
</template>
<style scoped>
.member select{width:105px;flex:none}.member span{overflow-wrap:anywhere}
.danger{border:1px solid #e69b95;border-radius:8px;padding:20px}.danger h3,.danger button{color:#b02e24}.danger small{display:block;margin-top:5px}
.danger .row+.row{border-top:1px solid var(--line);padding-top:16px}
</style>
