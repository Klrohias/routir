<script setup lang="ts" generic="T">
import {computed,ref,watch} from 'vue'
const props=defineProps<{items:T[];reset?:string;disabled?:boolean;followAdd?:boolean}>()
const size=ref(20)
const page=ref(1)
const pages=computed(()=>Math.max(1,Math.ceil(props.items.length/size.value)))
const start=computed(()=>(page.value-1)*size.value)
watch([size,()=>props.reset],()=>page.value=1)
watch(pages,count=>page.value=Math.min(count,page.value))
watch(()=>props.items.length,(count,previous)=>{if(props.followAdd && count>previous)page.value=1})
</script>
<template>
  <slot :items="disabled?items:items.slice(start,start+size)" :start="start"/>
  <div class="row pagination" v-if="!disabled && items.length>10">
    <small aria-live="polite">{{start+1}}–{{Math.min(start+size,items.length)}} / {{items.length}}</small>
    <select v-model.number="size" aria-label="每页条数"><option v-for="count in [10,20,50,100]" :key="count" :value="count">{{count}} 条 / 页</option></select>
    <button type="button" :disabled="page===1" @click="page--">上一页</button>
    <span>{{page}} / {{pages}}</span>
    <button type="button" :disabled="page===pages" @click="page++">下一页</button>
  </div>
</template>
<style scoped>
.pagination{justify-content:flex-end;flex-wrap:wrap;padding:12px 14px;font-size:13px;font-variant-numeric:tabular-nums}
.pagination select{width:auto}.pagination small{margin-right:auto}
</style>
