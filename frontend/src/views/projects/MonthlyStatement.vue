<script setup lang="ts">
import {computed,ref,watch} from 'vue'
import {api} from '../../api/client'
import Paged from '../../components/common/Paged.vue'
import {useWorkspaceStore} from '../../stores/workspace'
import type {Row} from '../../types/workspace'
import {money} from '../../utils/format'

const store=useWorkspaceStore()
const current=new Date().toISOString().slice(0,7)
const month=ref(current),bill=ref<Row>(),member=ref(''),busy=ref(false)
const members=computed(()=>{
  const totals=new Map<string,{name:string;net:number}>()
  for(const row of bill.value?.rows??[]){
    const total=totals.get(row.member_id)??{name:row.member,net:0}
    total.net+=Number(row.net)
    totals.set(row.member_id,total)
  }
  return [...totals].map(([id,value])=>({id,...value}))
})
const rows=computed<Row[]>(()=>bill.value?.rows.filter((row:Row)=>!member.value||member.value===row.member_id)??[])
async function load(){
  bill.value=undefined
  member.value=''
  if(!month.value||month.value>current)return
  busy.value=true
  try{bill.value=(await api.get(`/projects/${store.current}/months/${month.value}`)).data}
  catch(error){store.fail(error)}finally{busy.value=false}
}
watch(month,load,{immediate:true})
function download(){
  const quote=(value:unknown)=>'"'+String(value).replace(/^\s*[=+@-]/,"'$&").replaceAll('"','""')+'"'
  const lines=rows.value.map(row=>[month.value,store.current,row.member,row.member_id,row.key_name,row.key_id,row.model,row.requests,row.tokens,row.gross,row.refund,row.net,row.frozen].map(quote).join(','))
  const link=document.createElement('a')
  link.download=`${store.current}-${month.value}.csv`
  link.href=URL.createObjectURL(new Blob(['\ufeff月份 UTC,项目 ID,成员,成员 ID,密钥名称,密钥 ID,模型,请求,Tokens,扣费,退款,净消费,冻结\r\n'+lines.join('\r\n')],{type:'text/csv;charset=utf-8'}))
  link.click();URL.revokeObjectURL(link.href)
}
</script>
<template>
  <div class="title row"><h1>分账与月账单</h1><div class="grow"/><input type="month" aria-label="账单月份" v-model="month" :max="current" :disabled="busy"><button @click="load" :disabled="busy">刷新</button><button class="primary" @click="download" :disabled="!rows.length">导出 CSV</button></div>
  <p>按请求发起时间（UTC）归月，退款冲减原月。实验室归调用人，API 归密钥创建者。分账仅用于核算，不从成员账户扣款。</p>
  <template v-if="bill">
    <section class="panel form-section"><h3>{{month===current||bill.pending?'暂估':'已结算'}} · 项目净消费 {{money(bill.net)}}</h3>
      <small>扣费 {{money(bill.gross)}}　退款 {{money(bill.refund)}}　冻结 {{money(bill.frozen)}}（{{bill.pending}} 笔未结算）</small>
      <label>成员分账<select v-model="member"><option value="">全部成员</option><option v-for="item in members" :key="item.id" :value="item.id">{{item.name}} · {{money(item.net)}}</option></select></label>
      <Paged v-if="rows.length" :items="rows" :reset="member" v-slot="{items}"><div class="scroll"><table>
        <thead><tr><th>成员</th><th>密钥</th><th>计费模型</th><th>请求</th><th>Tokens</th><th>扣费</th><th>退款</th><th>净消费</th></tr></thead>
        <tbody><tr v-for="row in items" :key="row.member_id+row.key_id+row.model"><td>{{row.member}}</td><td>{{row.key_name}}<small>{{row.key_prefix}}…</small></td><td>{{row.model}}</td><td>{{row.requests}}</td><td>{{row.tokens}}</td><td>{{money(row.gross)}}</td><td>{{money(row.refund)}}</td><td>{{money(row.net)}}</td></tr></tbody>
      </table></div></Paged><p v-else>本月暂无调用。</p>
    </section>
  </template>
</template>
<style scoped>input,select{width:auto}.panel{margin-top:24px}</style>
