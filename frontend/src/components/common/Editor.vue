<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { X, Copy } from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import { money } from '../../utils/format'
import type { Row } from '../../types/workspace'
import Turnstile from './Turnstile.vue'

const props = defineProps<{type:string;item:Row}>()
const emit = defineEmits(['close','saved'])
const store = useWorkspaceStore()
const busy = ref(false)
const secret = ref('')
const turnstileToken = ref('')
const titles:Record<string,string> = {projects:'项目',keys:'API 密钥',channels:'渠道',billing:'余额充值',codes:'批量生成兑换码',users:'用户'}
const title = computed(() => secret.value ? '请保存你的密钥' : (props.item.id || props.item.model ? '编辑' : ['projects','channels','keys','users'].includes(props.type) ? '新建' : '') + titles[props.type])
const available = computed(()=>store.channels.filter(channel=>channel.enabled))
const form = reactive<Row>({
  enabled:true, multiplier:1,
  ...(props.type==='users'?{role:'user',suspended:false,password:'',balance:0}:{}),
  channel_id:store.channels.find(channel=>channel.enabled)?.id || '',count:1,amount:10,
  ...JSON.parse(JSON.stringify(props.item)),
})
if (props.type==='projects' && !available.value.some(channel=>channel.id===form.channel_id)) form.channel_id=''
async function save() {
  busy.value = true
  try {
    const payload:Row = {...form, ...(props.type==='billing' ? {turnstile_token:turnstileToken.value} : {})}
    if(props.type==='users' && props.item.id){
      if(form.balance===props.item.balance) delete payload.balance
      else payload.previous_balance=props.item.balance
    }
    const paths:Record<string,string> = {billing:'/redeem',codes:'/redeem-codes',keys:`/projects/${store.current}/keys`,users:form.id?`/users/${form.id}`:'/users'}
    const {data} = await api.request({url:paths[props.type] || `/${props.type}`,method:props.type === 'users' && form.id ? 'PUT' : 'POST',data:payload})
    emit('saved')
    if (data.key) secret.value = data.key
    else { store.notify(props.type === 'billing' ? `已充值 ${money(data.amount)}` : '已保存'); emit('close') }
  } catch(error) { store.fail(error) } finally { busy.value = false }
}
</script>

<template>
  <div class="overlay" @click.self="!busy && !secret && emit('close')">
    <section class="modal" role="dialog" aria-modal="true" :aria-label="title">
      <div class="row"><h2>{{ title }}</h2><div class="grow"></div><button class="icon" :disabled="busy" @click="emit('close')"><X/></button></div>
      <template v-if="secret"><p>完整密钥只显示这一次。请复制到安全的位置。</p><code class="secret">{{ secret }}</code><button class="primary" @click="store.copy(secret)"><Copy/>复制密钥</button></template>
      <form v-else @submit.prevent="save">
        <label v-if="['projects','keys','channels'].includes(type)">名称<input required maxlength="128" v-model.trim="form.name" autofocus></label>
        <label v-if="['projects','channels'].includes(type)">描述<input v-model="form.description"></label>
        <label v-if="type==='projects'">所属渠道<select required v-model="form.channel_id"><option v-if="!form.channel_id" disabled value="">{{ available.length ? '请选择可用渠道' : '暂无可用渠道' }}</option><option v-for="channel in available" :key="channel.id" :value="channel.id" :disabled="!channel.enabled">{{ channel.name }} · ×{{ channel.multiplier }}{{ channel.description ? ' · '+channel.description : '' }}</option></select>
          <small v-if="!available.length">{{ store.admin ? '请先创建或启用渠道' : '请联系管理员启用渠道' }}</small>
          <small v-else-if="item.channel_enabled===false">原渠道「{{ item.channel }}」已停用，请重新选择。</small>
        </label>
        <label v-if="type==='channels'">计费倍率<input required type="number" min="0.000001" step="0.000001" v-model.number="form.multiplier"></label>
        <label v-if="type==='channels'" class="check"><input type="checkbox" v-model="form.enabled">启用</label>
        <template v-if="type==='users'">
          <label>用户名<input required v-model.trim="form.username" minlength="3" maxlength="64" autocomplete="off"></label>
          <label>邮箱<input required type="email" v-model.trim="form.email" maxlength="254" autocomplete="off"></label>
          <label>{{item.id?'重置密码':'初始密码'}}<input type="password" v-model="form.password" minlength="8" maxlength="256" :required="!item.id" :placeholder="item.id?'留空保持不变':'至少 8 位'" autocomplete="new-password"></label>
          <label>总余额（美元）<input required type="number" min="0" step="0.0000000001" v-model.number="form.balance"></label>
          <small>含冻结额度，调整差额会计入账户流水。</small>
          <template v-if="item.id!==store.user?.id">
            <label>角色<select v-model="form.role"><option value="user">用户</option><option value="admin">管理员</option></select></label>
            <label class="check"><input type="checkbox" v-model="form.suspended">停用此账户及全部密钥</label>
            <small v-if="item.id">保存后该用户需要重新登录。</small>
          </template>
          <small v-else>保存后仅保留当前会话。不能停用自己或更改自己的角色。</small>
        </template>
        <template v-if="type==='codes'"><label>生成数量<input required type="number" min="1" max="10000" v-model.number="form.count"></label><label>每个兑换码的额度（美元）<input required type="number" min="0.00000001" step="0.00000001" v-model.number="form.amount"></label></template>
        <label v-if="type==='billing'">兑换码<input required v-model.trim="form.code" placeholder="RT-…"></label>
        <Turnstile v-if="type==='billing'" :enabled="!!(store.site.turnstile?.enabled&&store.site.turnstile.redeem)" :site-key="store.site.turnstile?.site_key||''" @token="turnstileToken=$event"/>
        <footer class="row"><button type="button" :disabled="busy" @click="emit('close')">取消</button><button class="primary" :disabled="busy || (type==='projects' && !form.channel_id)">{{ busy ? '处理中…' : type === 'billing' ? '确认兑换' : '确认' }}</button></footer>
      </form>
    </section>
  </div>
</template>
