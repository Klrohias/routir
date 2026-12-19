<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { agreementTitles, type AgreementKey } from '../types/workspace'
import { useRouter } from 'vue-router'
import { ArrowRight, Eye, EyeOff, LockKeyhole, UserRound, Mail, ArrowUpRight } from 'lucide-vue-next'
import { api } from '../api/client'
import { useWorkspaceStore } from '../stores/workspace'
import Brand from '../components/common/Brand.vue'
import RoutingDiagram from '../components/common/RoutingDiagram.vue'
import Turnstile from '../components/common/Turnstile.vue'

const store = useWorkspaceStore()
const router = useRouter()
const reset = ref(false)
const signup = ref(false)
const agreed = ref(false)
const documents = computed(() => (Object.keys(agreementTitles) as AgreementKey[]).flatMap(key => {
  const doc = store.site.agreements[key]
  return doc?.enabled ? [{title:agreementTitles[key], href:doc.mode==='url' ? doc.content : `/legal/${key}`}] : []
}))
watch(() => store.site.agreement_version, () => agreed.value=false)
const busy = ref(false)
const visible = ref(false)
const sending = ref(false)
const form = reactive({identifier:'',username:'',password:'',email:'',code:''})
const turnstileToken=ref('')
const captchaEnabled=computed(()=>store.site.turnstile?.enabled && (signup.value ? store.site.turnstile.register : !reset.value && store.site.turnstile.login))
function mode(next:string) {
  agreed.value=false
  reset.value = next==='reset'
  signup.value = next==='signup'
  form.password = form.code = ''
  visible.value = false
  turnstileToken.value=''
}
async function submit() {
  busy.value = true
  try {
    if(reset.value){
      await api.post('/auth/reset',form)
      form.identifier=form.email
      mode('login')
      return store.notify('密码已重置，请重新登录')
    }
    const {data} = signup.value
      ? await api.post('/auth/register', {...form, accepted_version: agreed.value ? store.site.agreement_version : null,turnstile_token:turnstileToken.value})
      : await api.post('/auth/login', {...form,turnstile_token:turnstileToken.value})
    localStorage.routirToken = data.token
    await router.replace('/projects')
  } catch (error) {
    store.fail(error)
    if (signup.value) await store.loadSite().catch(store.fail)
  } finally { busy.value = false }
}
async function send() {
  sending.value = true
  try {
    await api.post(reset.value ? '/auth/reset-code' : '/auth/code', {email:form.email})
    store.notify(reset.value ? '若邮箱已注册，请查收重置验证码' : '验证码已发送，请检查邮箱')
    setTimeout(() => sending.value = false, 60000)
  } catch (error) { sending.value = false; store.fail(error) }
}
</script>

<template>
  <main class="login">
    <section class="signin">
      <form @submit.prevent="submit" class="auth-form">
        <Brand/>
        <h2>{{ reset ? '重置密码' : signup ? '创建账号' : '登录控制台' }}</h2>
        <p>{{ store.site.site_description }}</p>
        <label v-if="!signup && !reset">用户名或邮箱<div class="field"><UserRound/><input autocomplete="username" required v-model.trim="form.identifier" placeholder="输入用户名或邮箱"></div></label>
        <template v-else>
          <label v-if="signup">用户名<div class="field"><UserRound/><input autocomplete="username" required v-model.trim="form.username" placeholder="至少 3 个字符"></div></label>
          <label>邮箱<div class="field"><Mail/><input type="email" required autocomplete="email" v-model.trim="form.email" placeholder="name@example.com"></div></label>
          <label v-if="reset || store.site.verification_enabled">验证码<div class="row"><input required v-model="form.code" placeholder="6 位验证码"><button type="button" :disabled="sending" @click="send">发送验证码</button></div></label>
        </template>
        <label>{{ reset ? "新密码" : "密码" }}<div class="field"><LockKeyhole/><input :type="visible ? 'text' : 'password'" required :autocomplete="signup || reset ? 'new-password' : 'current-password'" v-model="form.password" :placeholder="signup || reset ? '至少 8 个字符' : '输入密码'"><button type="button" class="icon" aria-label="显示或隐藏密码" @click="visible = !visible"><EyeOff v-if="visible"/><Eye v-else/></button></div></label>
        <div v-if="signup && documents.length" class="consent">
          <input id="accept-docs" type="checkbox" required v-model="agreed" aria-describedby="agreement-links">
          <span id="agreement-links"><label for="accept-docs">我已阅读并同意</label><template v-for="(doc,index) in documents" :key="doc.title">{{index?'和':''}}<a :href="doc.href" target="_blank" rel="noopener noreferrer">《{{doc.title}}》</a></template></span>
        </div>
        <button class="primary" :disabled="busy || (signup && documents.length>0 && !agreed)">{{ busy ? '请稍候…' : reset ? '重置密码' : signup ? '注册并登录' : '登录' }}<ArrowRight/></button>
        <Turnstile :enabled="!!captchaEnabled" :site-key="store.site.turnstile?.site_key||''" @token="turnstileToken=$event"/>
        <div class="row">
          <button class="link" v-if="reset || signup" type="button" @click="mode('login')">返回登录</button>
          <template v-else>
            <button class="link" v-if="store.site.registration_enabled" type="button" @click="mode('signup')">创建账号<ArrowUpRight/></button>
            <div class="grow"></div>
            <button class="link" v-if="store.site.recovery_enabled" type="button" @click="mode('reset')">忘记密码？</button>
          </template>
        </div>
      </form>
    </section>
    <section class="intro" aria-hidden="true"><RoutingDiagram/></section>
  </main>
</template>

<style scoped>
.consent{display:flex;align-items:flex-start;gap:8px;font-size:13px;line-height:1.7}
.consent input{width:16px;height:16px;margin:3px 0;flex:none;cursor:pointer}
.consent label{display:inline;cursor:pointer;font:inherit}
.consent a{color:var(--accent);white-space:nowrap}
.consent a:hover{text-decoration:underline}
</style>
