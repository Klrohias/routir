<script setup lang="ts">
import {computed,ref} from 'vue'
import Paged from './Paged.vue'
const props=defineProps<{prices:Record<string,number|''>,global?:boolean,disabled?:boolean}>()
const name=ref('')
const amount=ref<number|''>('')
const suggestions=['web_search','file_search','code_interpreter','image_generation','computer','web_fetch','google_search','google_search_grounded_prompt']
const keys=computed(()=>Object.keys(props.prices).filter(key=>props.prices[key]!==''))
const invalid=computed(()=>!name.value || name.value in Object.prototype || name.value==='prototype'||keys.value.includes(name.value))
function add(){
  if(invalid.value||amount.value===''||amount.value<0)return
  props.prices[name.value]=amount.value
  name.value=''
  amount.value=''
}
</script>
<template>
  <div>
    <div class="rate">
      <input placeholder="工具名，如 get_weather" aria-label="新增工具名" list="tool-suggestions" v-model.trim="name" :disabled="disabled" @keydown.enter.prevent="add">
      <datalist id="tool-suggestions"><option v-for="key in suggestions" :key="key" :value="key"/></datalist>
      <input type="number" min="0" step="any" aria-label="新增工具价格" placeholder="美元 / 千次" v-model.number="amount" :disabled="disabled" @keydown.enter.prevent="add">
      <button type="button" :disabled="disabled||invalid||amount===''" @click="add">添加</button>
    </div>
    <small v-if="name&&invalid">工具名已存在或不可用</small>
    <Paged :items="keys" follow-add v-slot="{items}">
      <div class="rate" v-for="key in items" :key="key">
        <code>{{key}}</code>
        <input type="number" min="0" step="any" :aria-label="key" :disabled="disabled" :value="prices[key]" @input="event=>{const input=event.target as HTMLInputElement; if(input.value!=='')prices[key]=input.valueAsNumber}" required>
        <button type="button" :disabled="disabled" @click="prices[key]=''">{{global?'移除':'继承'}}</button>
      </div>
    </Paged>
  </div>
</template>
<style scoped>
.rate{display:grid;grid-template-columns:minmax(0,2fr) minmax(88px,1fr) auto;align-items:center;gap:10px;margin:8px 0}
.rate code{overflow-wrap:anywhere}
.rate input{min-width:0}
</style>
