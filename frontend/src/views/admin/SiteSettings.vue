<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { Check, Fingerprint, Palette, Mail, Terminal, Plug, LoaderCircle } from 'lucide-vue-next'
import Brand from '../../components/common/Brand.vue'
import { agreementTitles, type Agreement, type AgreementKey } from '../../types/workspace'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'

const store = useWorkspaceStore()
const locationOrigin = location.origin
const form = reactive({...store.site})
const agreements = ref<Record<AgreementKey, Agreement>>()
const turnstile = reactive({enabled:false,site_key:'',secret_key:'',login:false,register:false,redeem:false,has_secret_key:false})
const saving = ref(false)
const ready = ref(false)
const failed = ref(false)
const testing = ref(false)
const tested = ref(false)
const configured = ref(false)
const level = ref('info')
const mail = reactive({host:'',port:465,mode:'tls',username:'',password:'',from:''})
const original = ref('')
const connection = computed(()=>JSON.stringify([mail.host,mail.port,mail.mode,mail.username]))
const keepPassword = computed(()=>original.value===connection.value)
const local = computed(()=>mail.mode==='local')
const payload = computed(()=>local.value?{...mail,username:'',password:''}:{...mail})
watch(mail,()=>tested.value=false)
watch(configured,()=>tested.value=false)
async function load(){
  failed.value=false
  try{
    const {data}=await api.get('/settings/runtime')
    agreements.value=data.agreements
    Object.assign(turnstile,data.turnstile)
    configured.value=!!data.smtp
    level.value=data.log_level
    if(data.smtp){
      const {host,port,mode,username,from,has_password}=data.smtp
      Object.assign(mail,{host,port,mode,username,from,password:''})
      original.value=has_password?connection.value:''
    }
    ready.value=true
  }catch(error){failed.value=true;store.fail(error)}
}
onMounted(load)
function selectMode(){
  mail.port=local.value?1025:mail.mode==='tls'?465:587
  if(local.value)mail.host='127.0.0.1'
  else if(mail.host==='127.0.0.1')mail.host=''
  mail.password=''
}
async function test(){
  testing.value=true
  tested.value=false
  try{
    await api.post('/settings/smtp/test',payload.value)
    tested.value=true
    store.notify('SMTP 连接测试通过，尚未发送邮件')
  }catch(error){store.fail(error)}finally{testing.value=false}
}
async function save(){
  if(!configured.value && (form.verification_enabled||form.recovery_enabled))return store.notify('请先关闭注册邮箱验证和密码找回，或配置 SMTP')
  saving.value=true
  try{
    const settings={...form,runtime:{agreements:agreements.value,turnstile,log_level:level.value,smtp:configured.value?payload.value:null}}
    await store.loadSite(settings)
    Object.assign(form,store.site)
    original.value=configured.value&&!local.value?connection.value:''
    mail.password=''
    if(!configured.value)Object.assign(mail,{host:'',port:465,mode:'tls',username:'',from:''})
    store.notify('系统设置已保存并生效')
  }catch(error){store.fail(error)}finally{saving.value=false}
}
</script>

<template>
  <div v-if="!ready" class="empty"><button v-if="failed" @click="load">重新加载系统设置</button><LoaderCircle v-else class="spin"/></div>
  <form v-else @submit.prevent="save">
    <div class="title row save-row"><h1>系统设置</h1><div class="grow"></div><button class="primary" :disabled="saving||testing"><Check/>保存更改</button></div>
    <div class="form-grid">
      <div>
        <section class="panel form-section">
          <h3><Palette/>站点品牌</h3>
          <label>站点名称<input required maxlength="64" v-model.trim="form.site_name"></label>
          <label>站点 URL<input type="url" maxlength="2048" placeholder="https://console.example.com" v-model.trim="form.site_url"><small>用于生成 API Base URL，留空使用当前域名。不改变服务器的监听地址。</small></label>
          <label>Logo 图片 URL<input type="url" maxlength="2048" placeholder="https://example.com/logo.svg" v-model.trim="form.logo_url"><small>同时用作浏览器图标。建议使用正方形透明图片，留空恢复默认图标。</small></label>
          <label>登录页介绍<textarea maxlength="160" v-model.trim="form.site_description"></textarea></label>
        </section>
        <fieldset class="panel form-section mail" :disabled="testing||saving">
          <h3><Mail/>邮件服务 <span class="badge" :class="{good:store.site.smtp_ready}">{{store.site.smtp_ready?'已配置':'未配置'}}</span></h3>
          <label class="check"><input type="checkbox" v-model="configured">配置 SMTP 发信服务</label>
          <small v-if="!configured">{{store.site.smtp_ready?'保存后将清除现有 SMTP 设置和密码。':'注册验证、找回密码和更换邮箱共用此服务。'}}</small>
          <template v-else>
            <div class="row">
              <label>连接方式<select v-model="mail.mode" @change="selectMode"><option value="tls">TLS</option><option value="starttls">STARTTLS</option><option value="local">本机中继</option></select></label>
              <label>端口<input required type="number" min="1" max="65535" v-model.number="mail.port"></label>
            </div>
            <label>SMTP 主机<input required v-model.trim="mail.host" :readonly="local" placeholder="smtp.example.com" autocomplete="off"></label>
            <small v-if="local">仅连接本机 127.0.0.1，不启用 TLS，不发送账号密码。</small>
            <template v-else>
              <label>登录用户名<input required v-model.trim="mail.username" autocomplete="off" placeholder="mailer@example.com"></label>
              <label>密码或授权码<input type="password" v-model="mail.password" :required="!keepPassword" autocomplete="new-password" :placeholder="keepPassword?'留空保留已保存的密码':'输入 SMTP 密码或授权码'">
                <small>密码加密保存。更换主机、端口、连接方式或用户名后需要重新输入。</small>
              </label>
            </template>
            <label>发件人<input required v-model.trim="mail.from" placeholder="Routir &lt;no-reply@example.com&gt;"></label>
            <div class="row">
              <button type="button" @click="test" :disabled="!mail.host||!mail.port||!mail.from||(!local&&(!mail.username||(!keepPassword&&!mail.password)))"><Plug/>{{testing?'连接中…':'测试连接'}}</button>
              <small>{{tested?'测试通过':'测试使用当前表单，不保存、不发信。'}}</small>
            </div>
          </template>
        </fieldset>
        <section class="panel form-section">
          <h3><Fingerprint/>注册与账号安全</h3>
          <label class="check"><input type="checkbox" v-model="form.registration_enabled">允许新用户注册</label>
          <label class="check"><input type="checkbox" :disabled="!configured&&!form.verification_enabled" v-model="form.verification_enabled">注册时验证邮箱（需配置 SMTP）</label>
          <label class="check"><input type="checkbox" :disabled="!configured&&!form.recovery_enabled" v-model="form.recovery_enabled">允许通过邮箱找回密码</label>
          <small v-if="!configured">开启邮箱验证或密码找回前，请先配置上方的邮件服务。</small>
          <label>验证码有效期（分钟）<input required type="number" min="1" max="60" v-model.number="form.code_minutes"></label>
        </section>
        <section v-if="agreements" class="panel form-section">
          <h3>注册协议</h3>
          <small>注册时须同意所有已启用的文件。关闭后保留草稿，不对外公开。</small>
          <div v-for="(title, key) in agreementTitles" :key="key" class="form-section agreement">
            <label class="check"><input type="checkbox" v-model="agreements[key].enabled">{{title}}</label>
            <template v-if="agreements[key].enabled">
              <label>展示方式<select v-model="agreements[key].mode"><option value="url">URL · 外部链接</option><option value="markdown">Markdown · 站内页面</option></select></label>
              <label v-if="agreements[key].mode==='url'">{{title}} URL<input type="url" required maxlength="2048" placeholder="https://example.com/…" v-model.trim="agreements[key].content"></label>
              <label v-else>{{title}}正文<textarea required rows="10" placeholder="使用 Markdown 编写正文" v-model="agreements[key].content"/></label>
            </template>
          </div>
        </section>
        <section class="panel form-section">
          <h3>Cloudflare Turnstile</h3>
          <label class="check"><input type="checkbox" v-model="turnstile.enabled">启用 Turnstile</label>
          <template v-if="turnstile.enabled">
            <label>Site key<input required v-model.trim="turnstile.site_key" placeholder="0x…"></label>
            <label>Secret key<input required type="password" v-model="turnstile.secret_key" :placeholder="turnstile.has_secret_key?'已保存，留空保持不变':'0x…'"></label>
            <label class="check"><input type="checkbox" v-model="turnstile.login">登录时验证</label>
            <label class="check"><input type="checkbox" v-model="turnstile.register">注册时验证</label>
            <label class="check"><input type="checkbox" v-model="turnstile.redeem">兑换额度时验证</label>
          </template>
          <small>全局开关开启后，按场景开关执行验证。密钥仅保存在服务器。</small>
        </section>
        <section class="panel form-section">
          <h3><Terminal/>运行日志</h3>
          <label>服务日志级别<select v-model="level"><option value="error">Error · 错误</option><option value="warn">Warn · 警告</option><option value="info">Info · 常规</option><option value="debug">Debug · 调试</option><option value="trace">Trace · 详细追踪</option></select></label>
          <small>控制当前服务的日志输出，不影响费用流水和用量记录。</small>
        </section>
      </div>
      <div class="side-info">
        <div class="brand-preview"><Brand :preview="form"/><p>{{ form.site_description }}</p></div>
        <section class="panel form-section"><h3>API Base URL</h3><code>{{ form.site_url.replace(/\/+$/, '') || locationOrigin }}/v1</code></section>
      </div>
    </div>
  </form>
</template>

<style scoped>
.agreement{border-top:1px solid var(--line);padding-top:16px}
.agreement textarea{resize:vertical;min-height:180px;line-height:1.65}
.mail{min-width:0;border:0;border-top:1px solid var(--line);padding:25px 0 0;margin-inline:0}
.save-row{position:sticky;top:var(--top);background:white;z-index:2;padding:12px 0;margin-top:-12px}
.mail .badge{font-size:12px;font-weight:400}
</style>
