<script setup lang="ts">
import { computed, ref } from 'vue'
import { money } from '../../utils/format'
import type { Row } from '../../types/workspace'

const props = defineProps<{usage:Row}>()
const metrics = {requests:'请求量',tokens:'Token 用量',cost:'费用',avg_ms:'平均耗时'}
type Metric = keyof typeof metrics
const metric = ref<Metric>('requests')
const active = ref<number>()
const days = computed(() => props.usage.period)
const buckets = computed(() => {
  const count = days.value === 1 ? 24 : days.value
  const hours = days.value === 1 ? 1 : 24
  const data = Array.from({length:count}, () => ({requests:0, input:0, output:0, cost:0, elapsed:0, finished:0}))
  for (const entry of props.usage.series) {
    const bucket = data[count-1-Math.floor(entry.hours_ago/hours)]
    if (!bucket) continue
    bucket.requests += entry.requests
    bucket.input += entry.input
    bucket.output += entry.output
    bucket.cost += entry.cost
    bucket.elapsed += Number(entry.elapsed)
    bucket.finished += entry.finished
  }
  return data.map(entry => ({...entry,tokens:entry.input+entry.output, avg_ms:entry.finished ? Math.round(entry.elapsed/entry.finished) : null}))
})
const values = computed(() => buckets.value.map(bucket => bucket[metric.value]))
const peak = computed(() => {
  const present = values.value.filter((value): value is number => value !== null)
  return present.length ? Math.max(...present) : null
})
function format(key:Metric,value:number|null) {
  if (value == null) return '—'
  if (key === 'cost') return money(Number(value.toFixed(10)))
  return value.toLocaleString() + (key === 'avg_ms' ? ' ms' : '')
}
function label(index:number) {
  const delta = days.value === 1 ? 3600000 : 86400000
  const date = new Date(Date.parse(props.usage.as_of)-(values.value.length-index)*delta)
  return date.toLocaleString('zh-CN', days.value === 1 ? {hour:'2-digit',minute:'2-digit',hour12:false} : {month:'numeric',day:'numeric'})
}
</script>

<template>
  <section class="trend">
    <div class="metrics">
      <button v-for="(name,key) in metrics" :key="key" :aria-pressed="metric===key" @click="metric=key">
        <span>{{ name }}</span><strong>{{ format(key,usage.summary[key]) }}</strong>
      </button>
    </div>
    <div class="plot-head row"><span>{{ metrics[metric] }} / {{ days===1 ? '小时' : '天' }}</span><div class="grow"></div><small>峰值 {{ format(metric,peak) }}</small></div>
    <div class="plot" @mouseleave="active=undefined">
      <button v-for="(value,index) in values" :key="index" class="bar" @focus="active=index" @blur="active=undefined" @mouseenter="active=index" @click="active=index" :aria-label="`${label(index)} ${format(metric,value)}`">
        <i :style="{height:`${peak ? (value ?? 0)/peak*100 : 0}%`}"></i>
        <span v-if="active===index" class="tooltip" :class="{right:index>=values.length/2}">
          {{ label(index) }} – {{ label(index+1) }}<br>{{ metrics[metric] }} · {{ format(metric,value) }}
          <template v-if="metric==='tokens'"><br>输入 {{ buckets[index].input }} / 输出 {{ buckets[index].output }}</template>
        </span>
      </button>
    </div>
    <div class="axis"><small v-for="ratio in [0,.25,.5,.75,1]" :key="ratio">{{ ratio===1 ? '现在' : label(Math.round(values.length*ratio)) }}</small></div>
  </section>
</template>
