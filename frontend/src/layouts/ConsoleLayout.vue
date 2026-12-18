<script setup lang="ts">
import { ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { ArrowLeft, Box, Check, ChevronRight, ChevronsUpDown, LogOut, Menu, PanelLeft, Wallet, X } from 'lucide-vue-next'
import Brand from '../components/common/Brand.vue'
import { useConsolePage } from '../composables/useConsolePage'
import { account, adminGroups, pages, platform, projectMenu, workspace } from '../router/navigation'
import { useWorkspaceStore } from '../stores/workspace'
import { money } from '../utils/format'

const store = useWorkspaceStore()
const route = useRoute()
const { page, title, upstreamId, owner, keyListPath, available } = useConsolePage()
const open = ref(false)
const compact = ref(false)
const switching = ref(false)

watch(() => route.path, () => {
  open.value = false
  switching.value = false
})
</script>

<template>
  <div class="workspace" :class="{compact}" @click="switching=false" @keydown.esc="switching=false;open=false">
    <header>
      <button class="icon mobile" aria-label="导航" @click="open = !open"><Menu/></button>
      <button class="icon desktop" title="展开或收起侧栏" @click="compact = !compact"><PanelLeft/></button>
      <div class="crumbs row">
        <RouterLink to="/projects">{{ store.current ? '项目' : account.includes(page) ? '我的账户' : platform.includes(page) ? '平台管理' : '工作空间' }}</RouterLink>
        <template v-if="store.project">
          <ChevronRight/>
          <div class="switcher" @click.stop @focusout="!($event.currentTarget as HTMLElement).contains($event.relatedTarget as Node) && (switching=false)">
            <button :aria-expanded="switching" title="切换项目" @click="switching=!switching"><Box/><span>{{ store.project.name }}</span><ChevronsUpDown/></button>
            <div v-if="switching" class="project-choices">
              <RouterLink v-for="entry in store.projects" :key="entry.id" :to="{path:`/projects/${entry.id}/${page}`,query:route.query}" @click="switching=false"><span>{{ entry.name }}</span><Check v-if="entry.id===store.current"/></RouterLink>
              <RouterLink to="/projects">查看全部项目</RouterLink>
            </div>
          </div>
        </template>
        <ChevronRight/><RouterLink v-if="upstreamId" to="/upstreams">{{ title }}</RouterLink><RouterLink v-else-if="route.params.key" :to="keyListPath">{{ title }}</RouterLink><b v-else>{{ title }}</b>
        <template v-if="route.params.key"><ChevronRight/><b>{{owner?'管理密钥':'密钥详情'}}</b></template>
        <template v-if="upstreamId"><ChevronRight/><b>{{ upstreamId === 'new' ? '添加上游' : '编辑上游' }}</b></template>
      </div>
      <div class="grow"></div>
      <RouterLink class="balance" to="/billing" title="余额与充值"><Wallet/>{{ money(available) }}</RouterLink>
    </header>
    <div class="scrim" v-if="open" @click="open = false"></div>
    <aside :class="{open}">
      <div class="rail-top row"><RouterLink to="/projects" :title="store.site.site_name"><Brand/></RouterLink><button class="icon mobile" aria-label="关闭导航" @click="open = false"><X/></button></div>
      <template v-if="store.current">
        <RouterLink class="back" to="/projects" title="返回项目列表"><ArrowLeft/><span>返回项目列表</span></RouterLink>
        <small>项目空间</small>
        <RouterLink v-for="key in projectMenu" :key="key" :class="{selected:key===page}" :to="`/projects/${store.current}/${key}`" :title="pages[key][0]" @click="open = false"><component :is="pages[key][1]"/><span>{{ pages[key][0] }}</span></RouterLink>
      </template>
      <template v-else-if="store.admin && platform.includes(page)">
        <RouterLink class="back" to="/projects" title="返回工作空间"><ArrowLeft/><span>返回工作空间</span></RouterLink>
        <template v-for="(group,label) in adminGroups" :key="label">
          <small>{{label}}</small>
          <RouterLink v-for="key in group" :key="key" :to="`/${key}`" :title="pages[key][0]" :class="{selected:key===page}" @click="open=false"><component :is="pages[key][1]"/><span>{{pages[key][0]}}</span></RouterLink>
        </template>
      </template>
      <template v-else>
        <small>工作空间</small>
        <RouterLink v-for="key in workspace" :key="key" :to="`/${key}`" :title="pages[key][0]" @click="open = false"><component :is="pages[key][1]"/><span>{{ pages[key][0] }}</span></RouterLink>
        <small>我的账户</small>
        <RouterLink v-for="key in account" :key="key" :to="`/${key}`" :title="pages[key][0]" @click="open = false"><component :is="pages[key][1]"/><span>{{ pages[key][0] }}</span><span v-if="key==='notices' && store.user?.unread" class="badge warn">{{store.user.unread}}</span></RouterLink>
        <template v-if="store.admin">
          <small>平台管理</small>
          <RouterLink to="/dashboard" title="进入管理控制台"><component :is="pages.dashboard[1]"/><span>管理控制台</span><ChevronRight/></RouterLink>
        </template>
      </template>
      <div class="grow"></div>
      <div class="identity row"><div class="avatar">{{ store.user?.username[0]?.toUpperCase() }}</div><div class="grow">{{ store.user?.username }}<small>{{ store.admin ? '管理员' : '用户' }}</small></div><button class="icon" title="退出登录" @click="store.logout"><LogOut/></button></div>
    </aside>
    <main class="content">
      <slot />
    </main>
    <slot name="dialogs" />
  </div>
</template>
