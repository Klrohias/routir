<script setup lang="ts">
import {computed,onMounted,ref} from 'vue'
import Paged from '../../components/common/Paged.vue'
import {api} from '../../api/client'
import {useWorkspaceStore} from '../../stores/workspace'
import type {Row} from '../../types/workspace'
import {money,time} from '../../utils/format'

const props=defineProps<{page:'costs'|'archive'}>()
const store=useWorkspaceStore()
const rows=ref<Row[]>([]),editing=ref<Row>(),busy=ref(false),query=ref('')
const visible=computed(()=>rows.value.filter(row=>[row.name,row.model].join(' ').toLowerCase().includes(query.value.toLowerCase())))
const names:Record<string,string>={channel:'渠道',upstream:'上游',price:'销售定价'}
const fields={input:'输入',output:'输出',cached:'缓存读取',image:'图片输入',per_image:'生图 / 张'}
async function load(){
  try{rows.value=(await api.get('/ops/'+props.page)).data}catch(error){store.fail(error)}
}
async function save(clear=false){
  if(!editing.value||busy.value)return
  if(clear&&!confirm('清除采购价？新请求的采购成本将标记为未知，历史快照不变。'))return
  busy.value=true
  try{
    const price={...editing.value}
    for(const field of Object.keys(fields))if(price[field]==='')price[field]=null
    await api.put('/ops/cost',clear?{upstream_id:price.upstream_id,model:price.model,input:0,output:0,clear:true}:price)
    editing.value=undefined
    await load()
    store.notify(clear?'已清除采购价':'采购价已保存，仅影响新请求')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
async function change(item:Row,action:'restore'|'delete'){
  if(busy.value||action==='delete'&&!confirm(`永久删除「${item.name}」？此操作无法撤销，历史请求和资金流水保留。`))return
  busy.value=true
  try{
    await api.post('/ops/resource',{kind:item.kind,target:item.target,action})
    await load()
    await store.refresh()
    store.notify(action==='delete'?'已删除':'已恢复')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
onMounted(load)
</script>

<template>
  <div class="title row"><h1>{{page==='costs'?'采购成本':'资源归档'}}</h1><div class="grow"/><input type="search" placeholder="搜索名称" v-model.trim="query"></div>
  <template v-if="page==='costs'">
    <p>按上游及对外模型配置美元采购价，独立于销售价和渠道倍率。除按张收费外，均为每百万 tokens 单价。</p>
    <form class="form-section" v-if="editing" @submit.prevent="save()">
      <h3>{{editing.name}} / {{editing.model}}</h3>
      <div class="prices"><label v-for="(label,field) in fields" :key="field">{{label}}
        <input type="number" min="0" step="0.00000001" :required="field==='input'||field==='output'" v-model.number="editing[field]" :placeholder="field==='per_image'?'按 tokens 计费':field==='cached'||field==='image'?'沿用输入单价':'必填'">
      </label></div>
      <div class="row"><button class="primary" :disabled="busy">保存采购价</button><button type="button" :disabled="busy" @click="editing=undefined">取消</button><div class="grow"/><button v-if="editing.configured" type="button" :disabled="busy" @click="save(true)">清除采购价</button></div>
    </form>
  </template>
  <p v-else>渠道、上游恢复后仍为停用状态，请检查配置后手动启用。恢复销售定价会立即生效。</p>
  <Paged v-if="visible.length" :items="visible" :reset="query" v-slot="{items}"><div class="scroll"><table>
    <template v-if="page==='costs'">
      <thead><tr><th>上游 / 模型</th><th v-for="label in fields" :key="label">{{label}}</th><th></th></tr></thead>
      <tbody><tr v-for="row in items" :key="row.upstream_id+row.model"><td>{{row.name}}<small>{{row.model}}</small></td>
        <td v-for="(_,field) in fields" :key="field">{{row[field]==null?'—':money(row[field])}}</td>
        <td><button class="link" @click="editing={...row,configured:row.input!=null}">{{row.input==null?'设置成本':'编辑'}}</button></td></tr></tbody>
    </template>
    <template v-else><thead><tr><th>资源类型</th><th>名称</th><th>归档时间</th><th>操作</th></tr></thead>
      <tbody><tr v-for="row in items" :key="row.kind+row.target"><td>{{names[row.kind]}}</td><td>{{row.name}}</td><td>{{time(row.archived_at)}}</td>
        <td><div class="row"><button class="link" :disabled="busy" @click="change(row,'restore')">恢复</button><button class="link" :disabled="busy" @click="change(row,'delete')">永久删除</button></div></td></tr></tbody>
    </template>
  </table></div></Paged>
  <p v-else class="blank">暂无匹配的资源</p>
</template>
<style scoped>
.title input{width:min(100%,250px)}.prices{display:grid;grid-template-columns:repeat(auto-fit,minmax(140px,1fr));gap:14px}p{margin-bottom:22px}
</style>
