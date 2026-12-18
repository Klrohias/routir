import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import router from './router'
import { useWorkspaceStore } from './stores/workspace'
import './assets/styles/main.css'

const app = createApp(App).use(createPinia()).use(router)
const store = useWorkspaceStore()
store.loadSite().catch(store.fail).finally(() => app.mount('#app'))
