<script setup lang="ts">
import {computed,ref,watch} from 'vue'
import {Activity,X} from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
import type { Row } from '../../types/workspace'
import {ms,presets,probeProtocols} from '../../utils/monitor'
const props=defineProps<{upstream:Row}>()
const emit=defineEmits(['close'])
const store=useWorkspaceStore()
const model=ref<string>(props.upstream.models[0])
const modes=computed(()=>probeProtocols(props.upstream,model.value))
const protocol=ref(modes.value[0])
const body=ref('')
const busy=ref(false)
const result=ref<Row>()
watch(model,()=>protocol.value=modes.value[0])
watch([model,protocol],()=>body.value=JSON.stringify(presets[protocol.value]||{},null,2),{immediate:true})
watch([model,protocol,body],()=>result.value=undefined)
async function probe(){
  if(busy.value)return
  result.value=undefined
  busy.value=true
  try{
    const input=JSON.parse(body.value)
    if(protocol.value==='images/edits' && input?.images?.[0]?.image_url==='')return store.notify('请填写图片编辑的参考图地址')
    const {data}=await api.post('/upstreams/probe',{upstream_id:props.upstream.id,channel_id:props.upstream.channel_id,model:model.value,protocol:protocol.value,body:input})
    result.value=data
  }catch(error){if(error instanceof SyntaxError)store.notify('请求 JSON 格式不正确');else store.fail(error)}
  finally{busy.value=false}
}
</script>
<template>
  <div class="overlay" @click.self="!busy && emit('close')">
    <section class="modal" role="dialog" aria-modal="true" aria-label="模型测活">
      <div class="row"><h2>模型测活 · {{upstream.name}}</h2><div class="grow"/><button class="icon" aria-label="关闭" :disabled="busy" @click="emit('close')"><X/></button></div>
      <form @submit.prevent="probe">
        <label>对外模型<select v-model="model" :disabled="busy" required><option v-for="name in upstream.models" :key="name">{{name}}</option></select></label>
        <label>协议<select v-model="protocol" :disabled="busy" required><option v-for="mode in modes" :key="mode">{{mode}}</option></select></label>
        <label>请求 JSON<textarea v-model="body" :disabled="busy" required rows="6" spellcheck="false"/></label>
        <small>直连此上游，使用已保存的映射和密钥。可能产生上游费用，不扣项目余额，不计入监控统计。超时 30 秒。</small>
        <div role="status" v-if="result"><span class="badge" :class="result.success?'good':'warn'">{{result.result}}</span> {{result.routed}} · {{ms(result.elapsed)}}
          <small>首字 {{ms(result.first_ms)}} · 输出 {{result.tokens??'—'}} tokens</small>
        </div>
        <button class="primary" :disabled="busy"><Activity/>{{busy?'测活中…':'开始测活'}}</button>
      </form>
    </section>
  </div>
</template>
