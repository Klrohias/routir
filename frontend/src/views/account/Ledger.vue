<script setup lang="ts">
import PriceBreakdown from '../../components/common/PriceBreakdown.vue'
import {onMounted,ref} from 'vue'
import {Search,RefreshCw,ChevronDown} from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import { money, time } from '../../utils/format'
import type { Row } from '../../types/workspace'
const store=useWorkspaceStore()
const project=store.current
const labels:Record<string,string>={rejected:'已拒绝',waiting:'等待响应',streaming:'响应中',completed:'成功',expired:'超时释放',interrupted:'已中断',error:'失败',incomplete:'未完成',redeemed:'兑换充值',adjusted:'余额调整',refund:'请求退款'}
const rows=ref<Row[]>([])
const offset=ref(0)
const query=ref('')
const status=ref('')
const selected=ref('')
const loading=ref(false)
async function load(start=0){
  loading.value=true
  try{
    const {data}=await api.get('/ledger',{params:{project:project||undefined,offset:start,q:query.value||undefined,status:status.value||undefined}})
    rows.value=data.map((entry:Row)=>entry.detail)
    offset.value=start
    selected.value=''
    const account=await api.get('/me')
    store.user=account.data
  }catch(error){store.fail(error)}finally{loading.value=false}
}
onMounted(()=>load())
</script>
<template>
  <div class="title row"><h1>{{project?'项目':'账户'}}流水</h1><div class="grow"></div><button :disabled="loading" @click="load(offset)"><RefreshCw :class="{spin:loading}"/>刷新</button></div>
  <p v-if="!project">账户余额 {{money(store.user?.balance||0)}}　冻结中 {{money(store.user?.frozen||0)}}　仅包含此账户承担的费用与充值。</p>
  <p v-else>费用由项目所有者 {{store.project?.owner_name}} 承担。点击记录查看结算明细。</p>
  <form class="row filters" @submit.prevent="load()">
    <div class="field search"><Search/><input type="search" placeholder="项目、密钥、模型或请求 ID" v-model.trim="query"></div>
    <select v-model="status" aria-label="流水类型" @change="load()"><option value="">全部状态</option><option value="completed">成功</option><option value="failed">失败或中断</option><option value="waiting">等待响应</option><option value="streaming">响应中</option><option v-if="!project" value="redeemed">兑换充值</option><option v-if="!project" value="adjusted">余额调整</option><option v-if="!project" value="refund">请求退款</option></select>
    <button :disabled="loading">查询</button>
    <RouterLink v-if="!project" class="link" to="/wallet">查看资金明细 →</RouterLink>
  </form>
  <div class="scroll" v-if="rows.length"><table>
    <thead><tr><th>时间</th><th>项目 / 密钥</th><th>模型 / 协议</th><th>输入 / 输出</th><th>缓存命中</th><th>状态</th><th>金额</th><th></th></tr></thead>
    <tbody><template v-for="row in rows.slice(0,50)" :key="row.id">
      <tr class="entry" @click="selected=selected===row.id?'':row.id">
        <td>{{time(row.created_at)}}</td><td>{{row.project||'账户'}}<small>{{row.key_name}} {{row.key_prefix}}</small></td>
        <td>{{row.model||(row.status==='adjusted'?'管理员调整':row.status==='refund'?'请求退款':row.amount?'兑换码':'—')}}<small>{{row.protocol}}</small></td>
        <td>{{row.amount?'—':(row.estimated?'≈ ':'')+row.input_tokens+' / '+row.output_tokens}}</td>
        <td>{{row.input_tokens ? (100*row.cached_tokens/row.input_tokens).toFixed(1)+'%' : '—'}}<small v-if="row.cached_tokens">{{row.cached_tokens}} tokens</small></td>
        <td><span class="badge" :class="{good:row.status==='completed'||row.amount,warn:row.shortfall||row.status==='error'}">{{labels[row.status]||row.status}}</span><small v-if="row.shortfall">扣款不足</small></td>
        <td>{{row.amount?(row.amount>0?'+':'−')+money(Math.abs(row.amount)):row.finished_at?'−'+money(row.cost):'冻结 '+money(row.reserved)}}</td>
        <td><button class="icon" title="查看明细"><ChevronDown/></button></td>
      </tr>
      <tr v-if="selected===row.id"><td colspan="8" class="details">
        <code>{{row.id}}</code>
        <p v-if="row.request_id">原始请求 {{row.request_id}}</p>
        <p v-if="row.failure">HTTP {{row.http_status}} · {{row.failure}} · 未发往上游</p>
        <template v-else-if="!row.amount">
          <p>{{row.actor?'实验室 · '+row.actor:'API 调用'}}　{{row.model}} → {{row.billable_model}} → {{row.routed_model}}　HTTP {{row.http_status||'—'}}　首字 {{row.first_token_ms??'—'}} ms</p>
          <p>预冻结 {{money(row.reserved)}}　{{row.finished_at?'实扣 '+money(row.cost):'待结算'}}　未扣差额 {{money(row.shortfall)}}　{{row.estimated?'估算用量':'上游用量'}}</p>
          <p v-if="row.price_revision">定价版本 {{row.price_revision}}　{{row.image_variant}}</p>
          <p v-if="row.cache_written">缓存写入 {{row.cache_written}} tokens（含 1 小时 {{row.cache_written_1h}}）</p>
          <p v-for="(count,name) in row.tool_calls" :key="name">{{name}} · {{count}} 次 · {{money(row.extras?.tools?.[name]??0)}} / 千次</p>
          <p v-if="row.tool_cost">工具应收 {{money(row.tool_cost)}}（已计入总费用）</p>
          <div v-if="row.expression" class="price-rule"><p>命中档位 {{row.matched_tier || '—'}}　已含渠道倍率 ×{{row.multiplier}}</p><PriceBreakdown :item="row"/></div>
          <p v-else-if="row.per_image!=null">输出 {{row.image_count}} 张 × {{money(row.per_image)}} × 渠道倍率 {{row.multiplier}}</p>
          <p v-else>每百万 tokens　输入 {{money(row.input_price)}}　缓存 {{money(row.cached_price??row.input_price)}}　图片输入 {{money(row.image_input_price??row.input_price)}}（{{row.image_tokens}} tokens）　输出 {{money(row.output_price)}}　阶梯 ×{{row.tier_factor}}　渠道 ×{{row.multiplier}}</p>
        </template>
      </td></tr>
    </template></tbody></table></div>
    <p v-else class="blank">{{loading?'正在读取流水…':'暂无匹配的流水'}}</p>
    <div class="pager row" v-if="offset||rows.length>50"><button :disabled="loading||!offset" @click="load(offset-50)">上一页</button>{{offset/50+1}}<button :disabled="loading||rows.length<=50" @click="load(offset+50)">下一页</button></div>
</template>
<style scoped>
.filters{margin:22px 0;flex-wrap:wrap}.filters select{width:auto}.entry{cursor:pointer}td.details{background:var(--wash);white-space:normal;max-width:none;text-align:left;padding:18px}td.details p{font-size:13px}
</style>
