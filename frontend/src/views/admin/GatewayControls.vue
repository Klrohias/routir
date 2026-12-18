<script setup lang="ts">
import {computed,onMounted,ref} from 'vue'
import Paged from '../../components/common/Paged.vue'
import {api} from '../../api/client'
import {useWorkspaceStore} from '../../stores/workspace'
import type {Row} from '../../types/workspace'
import {money} from '../../utils/format'

const store=useWorkspaceStore()
const tabs=['流量限制','熔断与重试','预冻结','通知与告警','反向代理']
const tab=ref(0),busy=ref(false)
const emptyId='00000000-0000-0000-0000-000000000000'
const scopes:Record<string,string>={user:'用户',project:'项目',key:'密钥',upstream:'上游'}
const empty=(scope='user',target=emptyId)=>({scope,target,rpm:0,tpm:0,concurrency:0,networks:[],daily:0})
const draft=ref<Row>(empty()),config=ref<Row>(),targets=ref<Row[]>([]),rules=ref<Row[]>([])
const proxies=ref(''),networks=ref('')
const choices=computed(()=>targets.value.filter(item=>item.scope===draft.value.scope))
const split=(value:string)=>value.split(/[\s,]+/).filter(Boolean)
function select(scope:string,target=emptyId){
  draft.value={...rules.value.find(item=>item.scope===scope&&item.target===target)??empty(scope,target)}
  networks.value=draft.value.networks.join('\n')
}
async function load(){
  try{
    const {data}=await api.get('/ops/controls')
    if(!config.value){config.value=data.config;proxies.value=data.config.proxies.join('\n')}
    targets.value=data.targets
    rules.value=data.rules
    select(draft.value.scope,draft.value.target)
  }catch(error){store.fail(error)}
}
async function save(remove=false){
  if(busy.value)return
  if(remove&&!confirm('移除此条策略？其他适用的限制仍然有效。'))return
  busy.value=true
  try{
    if(tab.value===0){
      await api.put('/ops/rule',remove?empty(draft.value.scope,draft.value.target):{...draft.value,networks:split(networks.value)})
      await load()
    }else{
      config.value=(await api.put('/ops/config',{...config.value,proxies:split(proxies.value)})).data
    }
    store.notify('策略已更新')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
onMounted(load)
</script>

<template>
  <div class="title row"><h1>网关策略与告警</h1></div>
  <nav><button v-for="(label,index) in tabs" :key="label" :aria-pressed="tab===index" :disabled="busy" @click="tab=index">{{label}}</button></nav>
  <div class="form-grid" v-if="config">
    <form class="form-section" @submit.prevent="save()">
      <template v-if="tab===0">
        <div class="fields"><label>限制层级<select :value="draft.scope" @change="select(($event.target as HTMLSelectElement).value)"><option v-for="(name,scope) in scopes" :key="scope" :value="scope">{{name}}</option></select></label>
        <label>作用对象<select :value="draft.target" @change="select(draft.scope,($event.target as HTMLSelectElement).value)"><option :value="emptyId">每个{{scopes[draft.scope]}}</option><option v-for="item in choices" :key="item.id" :value="item.id">{{item.name}}</option></select></label></div>
        <div class="fields"><label>每分钟请求数 · RPM<input type="number" v-model.number="draft.rpm" required min="0"></label><label>每分钟 Token · TPM<input type="number" v-model.number="draft.tpm" required min="0"></label><label>最大并发请求<input type="number" v-model.number="draft.concurrency" required min="0"></label>
          <label v-if="draft.scope==='key'">每日消费上限 · USD<input type="number" v-model.number="draft.daily" required min="0" step="0.0000000001"></label></div>
        <label v-if="draft.scope==='key'">IP 白名单<textarea rows="3" v-model.trim="networks" placeholder="每行一个 IP 或 CIDR，留空不限"/></label>
      </template>
      <template v-else-if="tab===1">
        <label>连续失败次数<input type="number" min="0" max="1000" v-model.number="config.failures" required><small>0 关闭熔断。修改阈值将清空已有熔断状态。</small></label>
        <label>冷却时间（秒）<input type="number" min="1" max="86400" v-model.number="config.cooldown" required></label>
        <label>HTTP 连接失败时最多切换次数<input type="number" min="0" max="5" v-model.number="config.retries" required></label>
      </template>
      <template v-else-if="tab===2">
        <label>未指定输出上限时的预估 Token<input type="number" min="1" max="10000000" v-model.number="config.default_output" required></label>
        <label>每张图片预估输出 Token<input type="number" min="1" max="10000000" v-model.number="config.image_tokens" required></label>
        <label>输出预估安全系数<input type="number" min="1" max="100" step="0.01" v-model.number="config.reserve_factor" required></label>
      </template>
      <template v-else-if="tab===3">
        <label>低余额阈值 · USD<input type="number" min="0" step="0.0000000001" v-model.number="config.low_balance" required></label>
        <label>项目月预算预警（%）<input type="number" min="0" max="100" v-model.number="config.budget_percent" required></label>
        <label>同类告警冷却（分钟）<input type="number" min="1" max="10080" v-model.number="config.alert_minutes" required></label>
        <label class="check"><input type="checkbox" v-model="config.upstream_alerts">上游异常、熔断和恢复时通知管理员</label>
        <label class="check"><input type="checkbox" v-model="config.email">同时发送邮件（须配置 SMTP）</label>
      </template>
      <template v-else>
        <label>受信反向代理<textarea v-model.trim="proxies" rows="6" placeholder="每行一个直连代理 IP 或 CIDR；默认不信任转发头"/></label>
        <p>仅对来自这些地址的连接使用 X-Real-IP。请确保代理覆盖该请求头，禁止客户端直接指定。不要填写整个公网。</p>
      </template>
      <div class="row"><button class="primary" :disabled="busy">{{tab===0?'保存限制':'保存网关配置'}}</button>
        <button v-if="tab===0" type="button" :disabled="busy" @click="save(true)">移除限制</button></div>
    </form>
    <div class="side-info"><div class="form-section">
      <h3>{{tabs[tab]}}</h3>
      <p v-if="tab===0">所有适用规则同时生效，数值 0 表示不设管理员限制。按滚动 60 秒统计，在途请求使用预估 Token，结算后替换为实际用量。每日额度按 UTC 重置。</p>
      <p v-else-if="tab===1">以「上游 + 模型」为单位隔离故障。冷却后仅放行一个试探请求，探测成功也能恢复。已发送的请求和 WebSocket 消息不自动重放。</p>
      <p v-else-if="tab===2">用于请求开始前的额度校验和 TPM 预留，不更改模型的实际销售单价。按张计价不受输出安全系数影响。</p>
      <p v-else-if="tab===3">阈值填 0 关闭。余额下降和项目预算告警发送给账户所有者，项目预算包含在途冻结。可在「通知中心」查阅。</p>
      <p v-else>未列出的来源使用直连 IP。受信代理缺少有效转发地址时，有 IP 限制的密钥将拒绝请求。</p>
    </div></div>
  </div>
  <template v-if="tab===0 && rules.length">
    <h2>生效中的限制</h2>
    <Paged :items="rules" v-slot="{items}"><div class="scroll"><table><thead><tr><th>层级</th><th>对象</th><th>RPM</th><th>TPM</th><th>并发</th><th>日限额</th><th>IP 网段</th><th></th></tr></thead>
      <tbody><tr v-for="item in items" :key="item.scope+item.target"><td>{{scopes[item.scope]}}</td><td>{{item.target===emptyId?'全部':targets.find(entry=>entry.scope===item.scope&&entry.id===item.target)?.name||item.target}}</td><td>{{item.rpm||'—'}}</td><td>{{item.tpm||'—'}}</td><td>{{item.concurrency||'—'}}</td><td>{{item.daily?money(item.daily):'—'}}</td><td>{{item.networks.length||'—'}}</td><td><button class="link" @click="select(item.scope,item.target)">编辑</button></td></tr></tbody>
    </table></div></Paged>
  </template>
</template>

<style scoped>
nav{display:flex;gap:16px;overflow:auto;margin-bottom:18px}nav button{background:none;border:none;border-radius:0;box-shadow:none;padding:10px 2px;border-bottom:2px solid transparent;color:var(--sub)}nav button[aria-pressed=true]{border-color:var(--accent);color:var(--ink)}
.fields{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(210px,100%),1fr));gap:16px}.fields label{min-width:0}h2{margin-bottom:16px}
</style>
