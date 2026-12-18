import { createRouter, createWebHistory } from 'vue-router'
import { account, platform, projectMenu, workspace } from './navigation'
import ConsoleView from '../views/ConsoleView.vue'
import Auth from '../views/Auth.vue'

const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/login', component: Auth },
    { path: '/legal/:document(terms|privacy)', component: () => import('../views/Agreement.vue'), meta: { public: true } },
    { path: `/:page(${[...workspace, ...account, ...platform].join('|')})`, component: ConsoleView },
    { path: '/projects/:project', redirect: to => `/projects/${to.params.project}/overview` },
    { path: '/projects/:project/keys/:key', component: ConsoleView, meta: { page: 'keys' } },
    { path: `/projects/:project/:page(${projectMenu.join('|')})`, component: ConsoleView },
    { path: '/upstreams/:upstream', component: ConsoleView, meta: { page: 'upstreams' } },
    { path: '/:pathMatch(.*)*', redirect: '/projects' },
  ],
  scrollBehavior: (_, __, position) => position || { top: 0 },
})
router.beforeEach(to => {
  if (to.meta.public) return true
  if (!localStorage.routirToken && to.path !== '/login') return '/login'
  if (localStorage.routirToken && to.path === '/login') return '/projects'
})

export default router
