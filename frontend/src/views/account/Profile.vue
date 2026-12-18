<script setup lang="ts">
import {computed, reactive, ref} from 'vue'
import {Check, UserRound, LockKeyhole} from 'lucide-vue-next'
import { api } from '../../api/client'
import { useWorkspaceStore } from '../../stores/workspace'
const store=useWorkspaceStore()
const form=reactive({username:store.user!.username,email:store.user!.email,current_password:'',password:'',code:''})
const confirm=ref('')
const changing=ref(false)
const allowed=computed(()=>store.site.smtp_ready && store.site.verification_enabled)
function toggleEmail(){
  changing.value=!changing.value
  Object.assign(form,{email:changing.value?'':store.user!.email,current_password:'',code:''})
}
const busy=ref(false)
const sending=ref(false)
async function send(){
  sending.value=true
  try{
    await api.post('/me/code',{email:form.email})
    store.notify('验证码已发送至新邮箱')
    setTimeout(()=>sending.value=false,60000)
  }catch(error){sending.value=false;store.fail(error)}
}
async function save(){
  if(changing.value && (!allowed.value || form.email.toLowerCase()===store.user?.email)) return store.notify('请填写不同的新邮箱')
  if(!changing.value && form.password && confirm.value!==form.password) return store.notify('两次输入的新密码不一致')
  busy.value=true
  try{
    const {data}=await api.put('/me',changing.value?{...form,username:store.user!.username,password:''}:form)
    store.user=data
    changing.value=false
    Object.assign(form,{username:data.username,email:data.email,current_password:'',password:'',code:''})
    confirm.value=''
    store.notify('个人设置已更新')
  }catch(error){store.fail(error)}finally{busy.value=false}
}
</script>
<template>
  <form @submit.prevent="save">
    <div class="title row"><h1>{{changing?'修改邮箱':'个人设置'}}</h1><button v-if="changing" type="button" class="link" :disabled="busy" @click="toggleEmail">返回个人设置</button></div>
    <div v-if="changing" class="form-grid">
      <section class="panel form-section">
        <h3>当前邮箱 · {{store.user?.email}}</h3>
        <p v-if="!allowed" role="status">本站未同时启用邮件服务和注册邮箱验证，无法自助修改邮箱。请联系管理员。</p>
        <template v-else>
          <label>新邮箱<input type="email" required v-model.trim="form.email" autocomplete="email"></label>
          <label>新邮箱验证码<div class="row"><input required pattern="[0-9]{6}" v-model.trim="form.code" autocomplete="one-time-code"><button type="button" :disabled="sending||!form.email||form.email.toLowerCase()===store.user?.email" @click="send">发送验证码</button></div></label>
          <label>当前密码<input required type="password" v-model="form.current_password" autocomplete="current-password"></label>
          <div><button class="primary" :disabled="busy">确认修改邮箱</button></div>
        </template>
      </section>
    </div>
    <div v-else class="form-grid">
      <div>
        <section class="panel form-section">
          <h3><UserRound/>账号资料</h3>
          <label>用户名<input required v-model.trim="form.username" autocomplete="username"></label>
          <div><small>邮箱</small><div class="row">{{store.user?.email}}<button type="button" class="link" :disabled="busy" @click="toggleEmail">修改</button></div></div>
        </section>
        <section class="panel form-section">
          <h3><LockKeyhole/>账号安全</h3>
          <label>新密码<input type="password" v-model="form.password" placeholder="不修改请留空" autocomplete="new-password"></label>
          <label v-if="form.password">确认新密码<input required type="password" v-model="confirm" autocomplete="new-password"></label>
          <label>当前密码<input required type="password" v-model="form.current_password" placeholder="保存更改前请验证身份" autocomplete="current-password"></label>
          <div><button class="primary" :disabled="busy"><Check/>保存更改</button></div>
        </section>
      </div>
      <section class="side-info"><div class="panel form-section"><h3>{{store.user?.username}}</h3><small>{{store.admin?'管理员':'用户'}}</small><p>用户名和邮箱均可用于登录。修改邮箱或密码后，其他设备需要重新登录，项目密钥继续有效。</p></div></section>
    </div>
  </form>
</template>
