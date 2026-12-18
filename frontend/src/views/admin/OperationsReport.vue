<script setup lang="ts">
import {computed,onMounted,ref} from 'vue'
import {useRoute} from 'vue-router'
import {RefreshCw,Search} from 'lucide-vue-next'
import {api} from '../../api/client'
import {pages,type Page} from '../../router/navigation'
import {useWorkspaceStore} from '../../stores/workspace'
import type {Row} from '../../types/workspace'
import {money,time} from '../../utils/format'

const props=defineProps<{page:Page}>()
const route=useRoute(),store=useWorkspaceStore()
const kinds:Record<string,string>={opening:'期初余额',hold:'冻结',release:'释放',charge:'消费',refund:'退款',adjust:'管理员调整',redeem:'兑换充值'}
const states:Record<string,string>={active:'在途',abnormal:'待核查',reviewed:'已处理',completed:'完成',rejected:'已拒绝',error:'错误',expired:'超时释放',interrupted:'中断',incomplete:'不完整',waiting:'等待响应',streaming:'响应中'}
const filters=computed(()=>props.page==='requests'?states:props.page==='funds'?kinds:props.page==='reconcile'?{diff:'仅差异'}:null)
const rows=ref<Row[]>([]),busy=ref(false),offset=ref(0),selected=ref<Row>()
const query=ref(String(route.query.q||'')),status=ref(String(route.query.status||''))
const note=ref(''),refund=ref<number|''>('')
const signed=(amount:number)=>amount===0?'—':(amount<0?'−':'+')+money(Math.abs(amount))
async function load(start=0){
  busy.value=true
  try{
    const {data}=await api.get(`/ops/${props.page}`,{params:{offset:start,q:query.value,status:status.value}})
    rows.value=data
    offset.value=start
    selected.value=undefined
  }catch(error){store.fail(error)}finally{busy.value=false}
}
function open(row:Row){
  selected.value=selected.value?.id===row.id?undefined:row
  note.value=''
  refund.value=''
}
async function resolve(){
  if(!selected.value||busy.value)return
  if(refund.value!==''&&!confirm(`向 ${selected.value.username} 退还 ${money(refund.value)}？这笔请求只能退款一次。`))return
  busy.value=true
  try{
    await api.post('/ops/resolve',{id:selected.value.id,reason:note.value,refund:refund.value===''?null:refund.value})
    store.notify('处理结果已记录')
    await load(offset.value)
    await store.refresh()
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function read(){
  busy.value=true
  try{await api.post('/notices/read');if(store.user)store.user.unread=0;await load(offset.value)}catch(error){store.fail(error)}finally{busy.value=false}
}
onMounted(()=>load())
</script>

<template>
  <div class="title row"><h1>{{pages[page][0]}}</h1><div class="grow"/>
    <button v-if="page==='notices'" :disabled="busy" @click="read">全部标记已读</button>
    <button :disabled="busy" class="icon" title="刷新" @click="load(offset)"><RefreshCw :class="{spin:busy}"/></button>
  </div>
  <form v-if="!['wallet','notices'].includes(page)" class="tools row" @submit.prevent="load()">
    <div class="field search"><Search/><input type="search" v-model.trim="query" :placeholder="page==='requests'?'请求 ID、用户、项目、模型或上游':page==='audit'?'管理员、操作路径或对象':page==='reconcile'?'用户名':'用户、事件 ID 或关联 ID'"></div>
    <select v-if="filters" v-model="status" :disabled="busy" aria-label="筛选类型" @change="load()"><option value="">全部</option><option v-for="(label,value) in filters" :key="value" :value="value">{{label}}</option></select>
    <button :disabled="busy">查询</button>
  </form>
  <p v-if="page==='requests'">待核查包含扣款不足、超时释放、断流和估算结算。点击详情查看路由、成本及处理历史。</p>
  <p v-if="page==='reconcile'">从期初和资金事件重新汇总余额及冻结额，与账户余额及在途请求比对。差异不会自动扣款或覆盖余额。</p>
  <p v-if="page==='wallet'||page==='funds'">总余额包含冻结金额。冻结和解冻只影响可用额度，结算时释放预留后再扣除实际费用。迁移前的余额合并为期初。</p>
  <template v-if="page==='notices'">
    <article v-for="row in rows.slice(0,50)" :key="row.id"><div class="row"><span v-if="!row.read_at" class="badge good">未读</span><b>{{row.category==='balance'?'低余额预警':row.category==='budget'?'预算预警':row.category}}</b><div class="grow"/><small>{{time(row.created_at)}}</small></div>
      <p>{{row.message}}</p><small v-if="row.delivery">邮件 · {{row.delivery==='sent'?'已发送':row.delivery==='failed'?'发送失败':'等待发送'}}</small>
    </article>
  </template>
  <div v-else-if="rows.length" class="scroll"><table>
    <template v-if="page==='requests'">
      <thead><tr><th>时间 / 用户</th><th>项目 / 密钥</th><th>模型 / 上游</th><th>状态</th><th>输入 / 输出</th><th>耗时</th><th>消费 / 成本</th><th></th></tr></thead>
      <tbody><template v-for="row in rows.slice(0,50)" :key="row.id">
        <tr><td>{{time(row.created_at)}}<small>{{row.username}}</small></td><td>{{row.project}}<small>{{row.key_name}} · {{row.key_prefix}}</small></td>
          <td>{{row.model}}<small>{{row.upstream||'—'}}</small></td><td><span class="badge" :class="{good:row.status==='completed',warn:row.abnormal&&!row.review}">{{states[row.status]||row.status}}</span><small>{{row.review?'已处理':row.abnormal?'待核查':''}} {{row.http_status}}</small></td>
          <td>{{row.estimated?'≈ ':''}}{{row.input_tokens}} / {{row.output_tokens}}</td><td>{{row.latency_ms}} ms</td>
          <td>{{money(row.cost)}}<small>{{row.supplier_cost==null?'—':money(row.supplier_cost)}}</small></td><td><button :disabled="busy" class="link" @click="open(row)">{{selected?.id===row.id?'收起':'详情'}}</button></td></tr>
        <tr v-if="selected?.id===row.id"><td colspan="8" class="detail">
          <code>{{row.id}}</code>　<RouterLink class="link" :to="{path:'/funds',query:{q:row.id}}">关联资金事件 →</RouterLink>
          <p>{{row.protocol}} · {{row.channel}} · {{row.model}} → {{row.billable_model||'—'}} → {{row.routed_model||'—'}} · 缓存 {{row.cached_tokens}} · 首字 {{row.first_token_ms??'—'}} ms</p>
          <p v-if="row.attempts.length">连接失败的上游 ID：{{row.attempts.join(' → ')}}</p>
          <p>预冻结 {{money(row.reserved)}} · 少扣 {{money(row.shortfall)}} · 已退款 {{money(row.refund)}} {{row.failure}}</p>
          <p v-if="row.review">处理说明：{{row.review}} · {{row.reviewer}}</p>
          <form class="row review" v-if="row.finished_at" @submit.prevent="resolve">
            <input v-model.trim="note" required maxlength="250" placeholder="核查结论或退款原因">
            <input v-if="row.cost>0&&!row.refund" v-model.number="refund" type="number" min="0.0000000001" step="0.0000000001" :max="row.cost" placeholder="退款 USD（可选）">
            <button :disabled="busy" class="primary">{{refund===''?'记录处理结果':'确认退款'}}</button>
          </form>
        </td></tr>
      </template></tbody>
    </template>
    <template v-else-if="page==='reconcile'">
      <thead><tr><th>账户</th><th>当前余额</th><th>账本余额</th><th>余额差异</th><th>在途冻结</th><th>账本冻结</th><th>冻结差异</th></tr></thead>
      <tbody><tr v-for="row in rows.slice(0,50)" :key="row.id"><td><RouterLink class="link" :to="{path:'/funds',query:{q:row.id}}">{{row.username}}</RouterLink></td><td>{{money(row.balance)}}</td><td>{{money(row.recorded)}}</td><td :class="{problem:row.difference}">{{signed(row.difference)}}</td><td>{{money(row.frozen)}}</td><td>{{money(row.recorded_frozen)}}</td><td :class="{problem:row.frozen_difference}">{{signed(row.frozen_difference)}}</td></tr></tbody>
    </template>
    <template v-else-if="page==='audit'">
      <thead><tr><th>时间</th><th>管理员</th><th>操作</th><th>目标</th><th>HTTP 结果</th></tr></thead>
      <tbody><tr v-for="row in rows.slice(0,50)" :key="row.id"><td>{{time(row.created_at)}}</td><td>{{row.username}}<small>{{row.actor}}</small></td><td>{{row.method}}<small>{{row.path}}</small></td><td class="wrap">{{row.target||'—'}}</td><td>{{row.status??'未确认'}}</td></tr></tbody>
    </template>
    <template v-else>
      <thead><tr><th>时间 / 事件</th><th v-if="page==='funds'">账户</th><th>类型</th><th>余额变动</th><th>冻结变动</th><th>变更后余额 / 冻结</th><th>关联 ID</th></tr></thead>
      <tbody><tr v-for="row in rows.slice(0,50)" :key="row.id"><td>{{time(row.created_at)}}<small>{{row.id}}</small></td><td v-if="page==='funds'">{{row.username||row.user_id}}<small v-if="row.actor">操作人 {{row.actor}}</small></td><td>{{kinds[row.kind]}}<small class="wrap">{{row.reason}}</small></td><td>{{signed(row.amount)}}</td><td>{{signed(row.frozen)}}</td><td>{{money(row.balance_after)}}<small>{{money(row.frozen_after)}}</small></td>
        <td><RouterLink v-if="page==='funds'&&['hold','release','charge','refund'].includes(row.kind)" class="link" :to="{path:'/requests',query:{q:row.reference}}">{{row.reference}}</RouterLink><code v-else>{{row.reference}}</code></td></tr></tbody>
    </template>
  </table></div>
  <p v-if="!rows.length" class="blank">{{busy?'正在加载…':'暂无匹配记录'}}</p>
  <div v-if="offset||rows.length>50" class="row pager"><button :disabled="busy||!offset" @click="load(offset-50)">上一页</button>{{offset/50+1}}<button :disabled="busy||rows.length<=50" @click="load(offset+50)">下一页</button></div>
</template>

<style scoped>
.tools,.review{flex-wrap:wrap}.tools select{width:auto}p{font-size:13px;margin:8px 0 16px}.pager{justify-content:flex-end;margin-top:16px}
.detail{padding:20px;background:var(--wash);white-space:normal}.detail p{margin:5px 0}.wrap{white-space:normal;overflow-wrap:anywhere;max-width:340px}.review{margin-top:12px}.review input{width:220px}.review input:first-child{flex:1;min-width:200px}.problem{color:#ad3521}article{padding:18px 0;border-top:1px solid var(--line)}
</style>
