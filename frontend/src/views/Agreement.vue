<script setup lang="ts">
import { computed } from 'vue'
import { useRoute } from 'vue-router'
import Brand from '../components/common/Brand.vue'
import MarkdownAnswer from '../components/projects/MarkdownAnswer.vue'
import { useWorkspaceStore } from '../stores/workspace'
import { agreementTitles, type AgreementKey } from '../types/workspace'

const route = useRoute()
const store = useWorkspaceStore()
const key = computed(() => route.params.document as AgreementKey)
const doc = computed(() => store.site.agreements[key.value])
</script>

<template>
  <main class="legal">
    <article>
      <Brand/>
      <h1>{{agreementTitles[key]}}</h1>
      <MarkdownAnswer v-if="doc?.mode==='markdown'" :text="doc.content"/>
      <a v-else-if="doc?.mode==='url'" class="link" :href="doc.content" target="_blank" rel="noopener noreferrer">打开{{agreementTitles[key]}} ↗</a>
      <p v-else>此文件暂未公开。</p>
    </article>
  </main>
</template>

<style scoped>
.legal{height:100dvh;overflow:auto}
article{max-width:760px;margin:auto;padding:48px 24px 96px;font-size:16px}
h1{margin:40px 0 24px;padding-bottom:20px;border-bottom:1px solid var(--line)}
</style>
