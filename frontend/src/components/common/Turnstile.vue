<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, watch } from 'vue'
const props=defineProps<{siteKey:string;enabled:boolean}>()
const emit=defineEmits<{token:[value:string]}>()
const host=ref<HTMLElement>(); let widget:any
function render(){
  if(!props.enabled||!props.siteKey||!host.value)return
  const api=(window as any).turnstile
  if(api){widget=api.render(host.value,{sitekey:props.siteKey,callback:(token:string)=>emit('token',token), 'expired-callback':()=>emit('token',''),'error-callback':()=>emit('token','')})}
}
onMounted(()=>{if(!(window as any).turnstile){const script=document.createElement('script');script.src='https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';script.async=true;script.onload=render;document.head.appendChild(script)}else render()})
onBeforeUnmount(()=>{if(widget!==undefined&&(window as any).turnstile?.remove)(window as any).turnstile.remove(widget)})
watch(()=>props.enabled,render)
</script>
<template><div v-if="enabled" ref="host" class="turnstile"></div></template>
