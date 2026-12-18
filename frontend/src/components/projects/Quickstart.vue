<script setup lang="ts">
import { computed, ref } from 'vue'
import { ArrowRight, Check, Copy, KeyRound } from 'lucide-vue-next'
import { useWorkspaceStore } from '../../stores/workspace'
import { useConsolePage } from '../../composables/useConsolePage'
import RoutingDiagram from '../common/RoutingDiagram.vue'

defineProps<{overview:boolean}>()
defineEmits<{create:[]}>()
const store = useWorkspaceStore()
const { canCreateKey } = useConsolePage()
const language = ref<'cURL'|'Python'|'JavaScript'>('cURL')
const snippets = computed(() => ({
  cURL: `curl ${store.endpoint}/responses \\
  -H "Authorization: Bearer $PROJECT_API_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{
    "model": "YOUR_MODEL",
    "input": "Hello!"
  }'`,
  Python: `import os
from openai import OpenAI

client = OpenAI(base_url="${store.endpoint}", api_key=os.environ["PROJECT_API_KEY"])
response = client.responses.create(model="YOUR_MODEL", input="Hello!")
print(response.output_text)`,
  JavaScript: `import OpenAI from "openai";

const client = new OpenAI({
  baseURL: "${store.endpoint}", apiKey: process.env.PROJECT_API_KEY
});
const response = await client.responses.create({ model: "YOUR_MODEL", input: "Hello!" });
console.log(response.output_text);`,
}))
const copied = ref(false)
async function copy() {
  if (await store.copy(snippets.value[language.value])) {
    copied.value = true
    setTimeout(() => copied.value = false, 1500)
  }
}
</script>

<template>
  <section class="first-use">
    <div>
      <h2>{{ overview ? '发起第一次调用' : '这个项目还没有调用记录' }}</h2>
      <p v-if="!store.project?.enabled">项目已停用。请由所有者在项目设置中重新启用。</p>
      <p v-else-if="!store.project.channel_enabled">当前渠道已停用。请由所有者在项目设置中选择可用渠道。</p>
      <p v-else>{{ !store.project.key_count ? store.project.access==='viewer'?'请联系项目所有者或开发者创建密钥。':'先创建一把项目密钥，再用下方示例发送请求。' : '使用已有的项目密钥发送一次请求。' }}<br>请求完成后，这里会显示 Token 用量、耗时和费用。</p>
      <RouterLink v-if="!store.project?.enabled || !store.project.channel_enabled" class="primary button" :to="`/projects/${store.current}/team`">项目设置<ArrowRight/></RouterLink>
      <button v-else-if="!store.project.key_count && canCreateKey" class="primary" @click="$emit('create')"><KeyRound/>创建 API 密钥</button>
      <RouterLink v-else class="button" :to="`/projects/${store.current}/keys`">管理 API 密钥<ArrowRight/></RouterLink>
    </div>
    <RoutingDiagram/>
  </section>
  <section class="sample">
    <div class="section-heading row"><h2>调用示例</h2><span class="method">POST</span><code>/v1/responses</code></div>
    <div class="terminal">
      <div class="terminal-bar row">
        <button v-for="(_,name) in snippets" :key="name" :aria-pressed="language===name" @click="language=name;copied=false">{{ name }}</button>
        <div class="grow"></div><button title="复制代码" @click="copy"><Check v-if="copied"/><Copy v-else/><span>{{ copied ? '已复制' : '复制' }}</span></button>
      </div>
      <pre><code><span v-for="(line,index) in snippets[language].split('\n')" :key="index" :data-line="index+1"><template v-for="(part,position) in line.split(/(\$?PROJECT_API_KEY|YOUR_MODEL)/)" :key="position"><em v-if="position%2">{{ part }}</em><template v-else>{{ part }}</template></template></span></code></pre>
    </div>
    <p>将本项目的密钥存入环境变量 <code>PROJECT_API_KEY</code>，把 <code>YOUR_MODEL</code> 换成当前渠道支持的模型名。</p>
  </section>
</template>
