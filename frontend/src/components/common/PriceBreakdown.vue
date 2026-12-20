<script setup lang="ts">
import {computed} from 'vue'
import {Tag} from 'lucide-vue-next'
import type {Row} from '../../types/workspace'
import {money} from '../../utils/format'

type Condition = {field:string, op:string, value:number}
type Tier = {name:string, conditions:Condition[], rates:Record<string,number>}
const props = defineProps<{item:Row, compact?:boolean}>()
const labels:Record<string,string> = {
  p:'输入', c:'输出', cr:'缓存读取', cc:'缓存写入', cc1h:'缓存写入（1 小时）', cc12h:'缓存写入（12 小时）',
  img:'图片输入', img_cr:'图片缓存读取', img_o:'图片输出', ai:'音频输入', ao:'音频输出',
  len:'完整输入长度', request:'请求', image_count:'图片数量',
}
const operators:Record<string,string> = {'<=':'≤','>=':'≥','==':'=','!=':'≠'}
const tiers = computed<Tier[]>(()=>{
  const item = props.item
  if(item.expression) return item.price_breakdown ?? []
  const rates:Record<string,number> = {
    p:item.input_price, c:item.output_price, cr:item.cached_price??item.input_price,
    img:item.image_input_price??item.input_price,
  }
  if(item.per_image!=null) rates.image_count=item.per_image
  if(item.extras?.write!=null || item.extras?.write_1h!=null){
    rates.cc=item.extras.write??item.input_price
    rates.cc1h=item.extras.write_1h??rates.cc
  }
  return [{name:'base', conditions:[], rates}]
})
const current = computed(()=>tiers.value.find(tier=>tier.name===props.item.matched_tier) ?? tiers.value[0])
const columns = computed(()=>Object.keys(labels).filter(key=>tiers.value.some(tier=>tier.rates[key]!=null)))
const keys = computed(()=>columns.value.filter(key=>current.value.rates[key]!=null))
const main = computed(()=>keys.value.filter(key=>['p','c','request','image_count'].includes(key)))
const extra = computed(()=>keys.value.filter(key=>!main.value.includes(key)))
const unit = (key:string)=>key==='request'?'次':key==='image_count'?'张':'1M tokens'
function price(rate:number){
  const amount = rate * Number(props.item.multiplier ?? 1)
  return amount>0 && amount<1e-10 ? '$'+amount.toExponential() : money(amount)
}
function condition(tier:Tier){
  return tier.conditions.map(({field,op,value})=>{
    const count = value>=1000 && value%1000===0 ? `${value/1000}K` : value
    return `${labels[field]} ${operators[op]??op} ${count}`
  }).join(' 且 ')
}
</script>

<template>
  <div v-if="!current" class="dynamic"><Tag :size="16"/>动态计费 · 按请求条件与实际用量计算</div>
  <div v-else-if="compact" class="summary">
    <small v-if="tiers.length>1">{{tiers.length}} 档 · {{condition(current)}}</small>
    <span v-for="key in keys" :key="key">{{labels[key]}} {{price(current.rates[key])}} / {{unit(key)}}</span>
  </div>
  <section v-else class="prices">
    <div>{{item.matched_tier?'命中价格':'基础价格'}}<template v-if="tiers.length>1"> · {{current.name}} · {{condition(current)}}</template></div>
    <div v-if="main.length" class="cards">
      <div v-for="key in main" :key="key" class="box">
        {{labels[key]}}
        <div><strong>{{price(current.rates[key])}}</strong> / {{unit(key)}}</div>
      </div>
    </div>
    <div v-if="extra.length" class="box">
      <div v-for="key in extra" :key="key" class="rate">
        {{labels[key]}} <span><b>{{price(current.rates[key])}}</b> / {{unit(key)}}</span>
      </div>
    </div>
    <template v-if="tiers.length>1">
      <div class="dynamic"><Tag :size="26"/><div><b>动态计费</b><br>按请求命中的档位计算整次用量</div></div>
      <div class="scroll">
        <table>
          <caption>分档价格表</caption>
          <thead><tr><th>档位</th><th v-for="key in columns" :key="key">{{labels[key]}}<br>/ {{unit(key)}}</th></tr></thead>
          <tbody><tr v-for="(tier,index) in tiers" :key="index">
            <td><span class="tier">{{tier.name}}</span><div>{{condition(tier)}}</div></td>
            <td v-for="key in columns" :key="key">{{tier.rates[key]==null?'—':price(tier.rates[key])}}</td>
          </tr></tbody>
        </table>
      </div>
    </template>
  </section>
</template>

<style scoped>
.prices{display:grid;grid-template-columns:minmax(0,1fr);gap:10px;font-size:13px;color:var(--sub);overflow-wrap:anywhere}
.summary,.cards,.dynamic,.rate{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
.summary{max-width:46ch;gap:3px 14px;font-size:12px;white-space:normal}
.summary small{width:100%}
.cards .box{flex:1 1 135px}
.box{border:1px solid var(--line);border-radius:10px;padding:10px 13px;line-height:1.8}
strong,b,caption{color:var(--ink);font-weight:600}
strong,b,td:not(:first-child){font-variant-numeric:tabular-nums}
strong{font-size:18px}
.rate{justify-content:space-between;gap:0 8px}
.dynamic{margin-top:14px;font-size:12px;line-height:1.6}
.dynamic b{font-size:15px}
.dynamic svg{background:#fff1c5;color:#ad5500;border-radius:50%;padding:5px}
.scroll{overflow-x:auto}
caption{text-align:left;padding:6px 0}
th,td{white-space:nowrap;padding:9px 8px;border-bottom:1px solid var(--line);text-align:right}
th:first-child,td:first-child{text-align:left}
td:first-child{color:var(--sub);line-height:1.9}
td:not(:first-child){color:var(--ink);font-family:var(--mono)}
.tier{background:#deebff;color:#1747ad;border-radius:20px;padding:2px 9px;font-weight:600}
</style>
