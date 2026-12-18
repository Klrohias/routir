<script lang="ts">
import MarkdownIt from 'markdown-it'

const renderer = new MarkdownIt({ html: false, breaks: true }).disable('image')
renderer.validateLink = url => /^https?:\/\//i.test(url)
renderer.renderer.rules.link_open = (tokens, index, options, env, self) => {
  tokens[index].attrSet('rel', 'noopener noreferrer')
  tokens[index].attrSet('target', '_blank')
  return self.renderToken(tokens, index, options)
}
</script>

<script setup lang="ts">
import { computed } from 'vue'
const props = defineProps<{text:string}>()
const rendered = computed(() => renderer.render(props.text))
</script>

<template><div class="markdown" v-html="rendered" /></template>

<style scoped>
.markdown{overflow-wrap:anywhere;line-height:1.8;overflow-x:auto}
.markdown :deep(p){color:inherit;margin:.65em 0;line-height:inherit}
.markdown :deep(:is(h1,h2,h3,h4,h5,h6)){font-size:1.15em;line-height:1.5;margin:1em 0 .4em}
.markdown :deep(:is(ul,ol)){padding-left:1.6em}
.markdown :deep(blockquote){margin:1em 0;padding-left:1em;border-left:3px solid var(--line);color:var(--sub)}
.markdown :deep(a){color:var(--accent);text-decoration:underline}
.markdown :deep(pre){padding:14px;overflow:auto;background:var(--wash);border-radius:6px;white-space:pre}
.markdown :deep(:not(pre)>code){background:var(--wash);padding:2px 4px;border-radius:4px}
.markdown :deep(table){width:auto;min-width:0;border-collapse:collapse}
.markdown :deep(:is(td,th)){border:1px solid var(--line);padding:6px 12px;white-space:normal}
</style>
