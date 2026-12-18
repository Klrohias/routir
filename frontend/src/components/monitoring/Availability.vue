<script setup lang="ts">
import {computed,ref} from 'vue'
import {summarize,ms} from '../../utils/monitor'
import { time } from '../../utils/format'
import type { Row } from '../../types/workspace'
const props=defineProps<{samples:Row[],updated:number}>()
const metrics={first:'平均首字',latency:'平均耗时',speed:'输出速度'}
const metric=ref<keyof typeof metrics>('latency')
const focus=ref(23)
const hours=computed(()=>Array.from({length:24},(_,i)=>{
  const end=props.updated-(23-i)*3600000
  const stamp=(t:number)=>new Date(t).toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit',hour12:false})
  const summary=summarize(props.samples.filter(r=>r.hour===23-i))
  return {...summary,label:stamp(end-3600000)+' – '+stamp(end),value:summary[metric.value]}
}))
const total=computed(()=>summarize(props.samples))
const peak=computed(()=>Math.max(1,...hours.value.map(h=>h.value??0)))
const current=computed(()=>hours.value[focus.value])
</script>
<template>
  <section class="availability">
    <div class="row headline"><h2>24 小时可用率</h2><strong>{{total.percent}}</strong><span class="health" :class="total.state">{{total.status}}</span><div class="grow"/><small>{{total.n-total.probes}} 次请求 · {{total.probes}} 次探测</small></div>
    <div class="hours">
      <button v-for="(hour,i) in hours" type="button" :key="i" :class="[hour.state,{selected:i===focus}]" :aria-label="hour.label+' '+hour.status+' '+hour.percent" @focus="focus=i" @mouseenter="focus=i" @click="focus=i"></button>
    </div>
    <div class="row"><small>24 小时前</small><div class="grow"/><small>现在</small></div>
    <div class="row headline"><div class="row metric"><button v-for="(name,key) in metrics" :key="key" :aria-pressed="metric===key" @click="metric=key">{{name}}</button></div><div class="grow"/><small>{{current.label}} · {{current.n?current.ok+' / '+current.n+' 成功':'暂无数据'}} · {{current.value==null?'—':current.value+(metric==='speed'?' t/s':' ms')}}</small></div>
    <div class="hours graph">
      <div v-for="(hour,i) in hours" :key="i" @mouseenter="focus=i" @click="focus=i" :class="{highlight:i===focus}">
        <i v-if="hour.value!=null" :style="{height:Math.max(2,100*hour.value/peak)+'%'}"/>
      </div>
      <small v-if="!hours.some(h=>h.value!=null)">暂无{{metrics[metric]}}数据</small>
    </div>
    <div class="row headline"><small>平均首字 {{ms(total.first)}}　平均耗时 {{ms(total.latency)}}　输出 {{total.speed==null?'—':total.speed+' t/s'}}</small><div class="grow"/><small v-if="total.last">最近样本 {{time(total.last)}}</small></div>
  </section>
</template>
<style scoped>
.availability{padding:20px 0;border-block:1px solid var(--line)}
.headline{flex-wrap:wrap;gap:9px}.headline strong{font:19px var(--mono)}
.hours{display:grid;grid-template-columns:repeat(24,minmax(0,1fr));gap:clamp(2px,.35vw,6px);margin:15px 0 6px}
.hours button{background:var(--signal);height:29px;padding:0;border:none;border-radius:3px}
.hours button.selected{outline:1px solid var(--ink);outline-offset:2px}
.metric{gap:0}.metric button{border-radius:0;border:0;border-bottom:2px solid transparent;color:var(--sub)}
.metric button[aria-pressed=true]{border-color:var(--accent);color:var(--ink)}
.graph{height:126px;position:relative;border-bottom:1px solid var(--line);background:repeating-linear-gradient(to top,transparent 0 30px,var(--wash) 30px 31px)}
.graph div{display:flex;align-items:flex-end;cursor:crosshair}.graph i{width:100%;background:#788f89;border-radius:3px 3px 0 0}
.graph .highlight{background:#aeb5aa1c}.graph .highlight i{background:#204d44}
.graph small{position:absolute;inset:45% 0 auto;text-align:center;pointer-events:none}
</style>
